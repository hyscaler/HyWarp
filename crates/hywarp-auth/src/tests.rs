// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;

#[test]
fn password_policy() {
    assert_eq!(
        check_password_policy("short"),
        Err("Use at least 12 characters.".into())
    );
    assert_eq!(check_password_policy("twelve chars"), Ok(()));
    // Characters, not bytes.
    assert_eq!(
        check_password_policy("ééééééééééé"),
        Err("Use at least 12 characters.".into())
    );
    assert_eq!(check_password_policy(&"x".repeat(256)), Ok(()));
    assert_eq!(
        check_password_policy(&"x".repeat(257)),
        Err("Use at most 256 characters.".into())
    );
}

#[test]
fn passwords() {
    let hash = hash_password("correct horse battery").unwrap();
    assert!(
        hash.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"),
        "{hash}"
    );
    assert!(verify_password(&hash, "correct horse battery"));
    assert!(!verify_password(&hash, "wrong horse battery"));
    assert!(!verify_password("not a hash", "correct horse battery"));
    // Salted: the same password hashes differently.
    assert_ne!(hash, hash_password("correct horse battery").unwrap());
    let salted = hash_password_with_salt("pw", &[7; 16]).unwrap();
    assert_eq!(salted, hash_password_with_salt("pw", &[7; 16]).unwrap());
    assert!(verify_password(&salted, "pw"));
}

#[test]
fn the_dummy_hash_costs_as_much_as_a_real_one() {
    // It parses, so verifying against it runs the full Argon2 computation.
    assert!(argon2::password_hash::phc::PasswordHash::new(DUMMY_HASH).is_ok());
    assert!(!verify_password(DUMMY_HASH, ""));
    assert!(DUMMY_HASH.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"));
}

#[test]
fn errors() {
    assert_eq!(
        CryptoError::Randomness.to_string(),
        "the system has no randomness to give"
    );
    assert_eq!(
        CryptoError::Hashing.to_string(),
        "the password could not be hashed"
    );
}

#[test]
fn tokens() {
    let token = new_token().unwrap();
    assert_eq!(token.len(), 43);
    assert_eq!(encode_token(&[0xff, 0xfe]), "__4");
    assert_ne!(token, new_token().unwrap());
    assert_eq!(
        token_hash("abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(digest_hex(b"abc"), token_hash("abc"));
    assert_eq!(
        digest_hex(&[]),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert!(secrets_match("abc", "abc"));
    assert!(!secrets_match("abc", "abd"));
    assert!(!secrets_match("abc", "ab"));
}

mod totp_tests {
    use super::super::totp::*;

    /// The RFC 6238 appendix B secret for SHA-1.
    const RFC: &[u8] = b"12345678901234567890";

    #[test]
    fn rfc_6238_vectors() {
        // The RFC's 8-digit codes, cut to the last 6 digits.
        let vectors = [
            (59, "287082"),
            (1_111_111_109, "081804"),
            (1_111_111_111, "050471"),
            (1_234_567_890, "005924"),
            (2_000_000_000, "279037"),
            (20_000_000_000, "353130"),
        ];
        for (time, expected) in vectors {
            assert_eq!(code(RFC, time / STEP), expected, "{time}");
        }
    }

    #[test]
    fn verification() {
        let now = 1_111_111_111;
        let step = now / STEP;
        assert_eq!(verify(RFC, "050471", now, None), Some(step));
        assert_eq!(verify(RFC, " 050471 ", now, None), Some(step));
        // One step of drift either way.
        assert_eq!(verify(RFC, &code(RFC, step - 1), now, None), Some(step - 1));
        assert_eq!(verify(RFC, &code(RFC, step + 1), now, None), Some(step + 1));
        assert_eq!(verify(RFC, &code(RFC, step + 2), now, None), None);
        // Never twice.
        assert_eq!(verify(RFC, "050471", now, Some(step)), None);
        assert_eq!(verify(RFC, "050471", now, Some(step - 1)), Some(step));
        for bad in ["", "12345", "1234567", "12345a"] {
            assert_eq!(verify(RFC, bad, now, None), None, "{bad}");
        }
        // The first steps after the epoch.
        assert_eq!(verify(RFC, &code(RFC, 0), 0, None), Some(0));
    }

    #[test]
    fn secrets_and_urls() {
        let secret = new_secret().unwrap();
        assert_eq!(secret.len(), 20);
        let text = encode_secret(&secret);
        assert_eq!(text.len(), 32);
        assert_eq!(decode_secret(&text), Some(secret));
        assert_eq!(decode_secret("not base32!"), None);
        assert_eq!(
            url("Nt App", "a+b@example.com", b"12345678901234567890"),
            "otpauth://totp/Nt%20App:a%2Bb@example.com?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ&issuer=Nt%20App&algorithm=SHA1&digits=6&period=30"
        );
    }
}

#[test]
fn pkce_and_jwt_claims() {
    // RFC 7636, appendix B.
    assert_eq!(
        pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
    let payload = data_encoding::BASE64URL_NOPAD.encode(br#"{"sub":"1","email":"a@example.com"}"#);
    let claims = jwt_claims(&format!("h.{payload}.s")).unwrap();
    assert_eq!(claims["email"], "a@example.com");
    assert_eq!(jwt_claims("no-dots"), None);
    assert_eq!(jwt_claims("h.!!!.s"), None);
    let not_json = data_encoding::BASE64URL_NOPAD.encode(b"not json");
    assert_eq!(jwt_claims(&format!("h.{not_json}.s")), None);
}
