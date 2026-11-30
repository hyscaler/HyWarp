// SPDX-License-Identifier: AGPL-3.0-or-later

//! Password hashing, session tokens and TOTP (docs/SECURITY_MODEL.md).
//!
//! Pure functions with no storage: `hywarp-db` keeps what these produce, and
//! `hywarp-http` decides when to call them.

use argon2::password_hash::{PasswordHasher, PasswordVerifier};
use argon2::{Algorithm, Argon2, Params, Version};
use hmac::{KeyInit, Mac};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

/// Shortest accepted password.
pub const MIN_PASSWORD_CHARS: usize = 12;
/// Longest accepted password, which bounds the hashing work per request.
pub const MAX_PASSWORD_CHARS: usize = 256;

/// Why a password is not accepted, as shown to the user.
pub fn check_password_policy(password: &str) -> Result<(), String> {
    let chars = password.chars().count();
    if chars < MIN_PASSWORD_CHARS {
        Err(format!("Use at least {MIN_PASSWORD_CHARS} characters."))
    } else if chars > MAX_PASSWORD_CHARS {
        Err(format!("Use at most {MAX_PASSWORD_CHARS} characters."))
    } else {
        Ok(())
    }
}

/// The Argon2id cost: OWASP's 19 MiB, 2 passes, 1 lane.
fn argon2() -> Argon2<'static> {
    let params = Params::new(19 * 1024, 2, 1, None).unwrap_or_default();
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
}

/// Why randomness or hashing failed. Rare enough that callers answer 500.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CryptoError {
    /// The operating system gave no random bytes.
    Randomness,
    /// The password could not be hashed.
    Hashing,
}

impl std::fmt::Display for CryptoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            CryptoError::Randomness => "the system has no randomness to give",
            CryptoError::Hashing => "the password could not be hashed",
        })
    }
}

impl std::error::Error for CryptoError {}

/// Fills `buf` from the operating system's random source.
pub fn fill_random(buf: &mut [u8]) -> Result<(), CryptoError> {
    getrandom::fill(buf).ok().ok_or(CryptoError::Randomness)
}

/// `N` bytes from the operating system's random source.
pub fn random_bytes<const N: usize>() -> Result<[u8; N], CryptoError> {
    let mut bytes = [0u8; N];
    fill_random(&mut bytes).map(|()| bytes)
}

/// Hashes a password into a PHC string (`$argon2id$v=19$...`) with a fresh
/// random salt.
pub fn hash_password(password: &str) -> Result<String, CryptoError> {
    random_bytes::<16>().and_then(|salt| hash_password_with_salt(password, &salt))
}

/// Hashes a password with the given 16-byte salt, for callers that bring
/// their own randomness.
pub fn hash_password_with_salt(password: &str, salt: &[u8; 16]) -> Result<String, CryptoError> {
    argon2()
        .hash_password_with_salt(password.as_bytes(), salt)
        .ok()
        .map(|hash| hash.to_string())
        .ok_or(CryptoError::Hashing)
}

/// Whether `password` matches the PHC string `hash`. A malformed hash
/// never matches.
pub fn verify_password(hash: &str, password: &str) -> bool {
    argon2().verify_password(password.as_bytes(), hash).is_ok()
}

/// A hash no password matches, verified against when a login names an
/// unknown user, so the answer takes as long as for a known one.
pub const DUMMY_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$c29tZXNhbHRzb21lc2FsdA$5n3aB1x1bVY0aWFm9VmiKqJZ8m6Fv9eU5kWvYH6E5Yk";

/// A new random token for a cookie or header: 32 bytes, base64url.
pub fn new_token() -> Result<String, CryptoError> {
    random_bytes::<32>().map(|bytes| encode_token(&bytes))
}

/// Random bytes as a token: base64url without padding.
pub fn encode_token(bytes: &[u8]) -> String {
    data_encoding::BASE64URL_NOPAD.encode(bytes)
}

/// The SHA-256 of a token, in hex: what the database keeps, so a leaked
/// table holds no usable session.
pub fn token_hash(token: &str) -> String {
    digest_hex(token.as_bytes())
}

/// The SHA-256 of `bytes`, in hex.
pub fn digest_hex(bytes: &[u8]) -> String {
    data_encoding::HEXLOWER.encode(&Sha256::digest(bytes))
}

/// The PKCE `S256` challenge for a verifier (RFC 7636).
pub fn pkce_challenge(verifier: &str) -> String {
    data_encoding::BASE64URL_NOPAD.encode(&Sha256::digest(verifier.as_bytes()))
}

/// The claims of a JWT, unverified: for an ID token received directly
/// from the provider's token endpoint over TLS (OIDC Core 3.1.3.7).
pub fn jwt_claims(token: &str) -> Option<serde_json::Value> {
    let payload = token.split('.').nth(1)?;
    let bytes = data_encoding::BASE64URL_NOPAD
        .decode(payload.trim_end_matches('=').as_bytes())
        .ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Compares two secrets in constant time.
pub fn secrets_match(a: &str, b: &str) -> bool {
    a.as_bytes().ct_eq(b.as_bytes()).into()
}

/// RFC 6238 time-based one-time passwords: SHA-1, 6 digits, 30 seconds,
/// the parameters every authenticator app supports.
pub mod totp {
    use super::{CryptoError, KeyInit, Mac, random_bytes};

    /// Seconds per code.
    pub const STEP: u64 = 30;
    /// Codes one step either side of now are accepted, for clock drift.
    pub const SKEW: u64 = 1;

    /// A new 160-bit secret, as RFC 4226 recommends.
    pub fn new_secret() -> Result<Vec<u8>, CryptoError> {
        random_bytes::<20>().map(|bytes| bytes.to_vec())
    }

    /// The secret as authenticator apps take it: base32 without padding.
    pub fn encode_secret(secret: &[u8]) -> String {
        data_encoding::BASE32_NOPAD.encode(secret)
    }

    /// The secret from its base32 form.
    pub fn decode_secret(text: &str) -> Option<Vec<u8>> {
        data_encoding::BASE32_NOPAD.decode(text.as_bytes()).ok()
    }

    /// The `otpauth://` URL a QR code carries.
    pub fn url(issuer: &str, account: &str, secret: &[u8]) -> String {
        let issuer = percent_encode(issuer);
        format!(
            "otpauth://totp/{issuer}:{account}?secret={secret}&issuer={issuer}&algorithm=SHA1&digits=6&period={STEP}",
            account = percent_encode(account),
            secret = encode_secret(secret),
        )
    }

    fn percent_encode(text: &str) -> String {
        let mut out = String::new();
        for byte in text.bytes() {
            if byte.is_ascii_alphanumeric() || b"-._~@".contains(&byte) {
                out.push(char::from(byte));
            } else {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
        out
    }

    /// The 6-digit code for time step `step`.
    pub fn code(secret: &[u8], step: u64) -> String {
        // HMAC accepts keys of any length, so the default is never used.
        let digest = hmac::Hmac::<sha1::Sha1>::new_from_slice(secret)
            .map(|mut mac| {
                mac.update(&step.to_be_bytes());
                mac.finalize().into_bytes().to_vec()
            })
            .unwrap_or_default();
        let offset = usize::from(digest.last().copied().unwrap_or(0) & 0x0f);
        let mut word = [0u8; 4];
        for (i, byte) in word.iter_mut().enumerate() {
            *byte = digest.get(offset + i).copied().unwrap_or(0);
        }
        let value = u32::from_be_bytes(word) & 0x7fff_ffff;
        format!("{:06}", value % 1_000_000)
    }

    /// Checks `code` at `unix_time`. Returns the matching step, which the
    /// caller stores so the same code is never accepted twice; a step at or
    /// before `last_used` is refused.
    pub fn verify(
        secret: &[u8],
        code: &str,
        unix_time: u64,
        last_used: Option<u64>,
    ) -> Option<u64> {
        let code = code.trim();
        if code.len() != 6 || !code.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let now = unix_time / STEP;
        (now.saturating_sub(SKEW)..=now + SKEW)
            .filter(|step| last_used.is_none_or(|last| *step > last))
            .find(|step| super::secrets_match(&self::code(secret, *step), code))
    }
}

#[cfg(test)]
mod tests;
