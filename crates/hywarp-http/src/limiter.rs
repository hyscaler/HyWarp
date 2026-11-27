// SPDX-License-Identifier: AGPL-3.0-or-later

//! Failure counting for logins, TOTP codes and the setup secret: after
//! `max` failures within the window, a key is refused until the oldest
//! failure leaves the window. Kept in memory; a restart forgets it, which
//! the single process deployment (ADR 0002) makes acceptable.

use std::collections::HashMap;

/// The window failures are counted in, in seconds.
pub const WINDOW: i64 = 15 * 60;
/// Entries kept before old ones are swept.
const SWEEP_AT: usize = 10_000;

/// Failures per key.
#[derive(Debug, Default)]
pub struct Limiter {
    failures: HashMap<String, Vec<i64>>,
}

impl Limiter {
    /// `Err(seconds to wait)` when `key` reached `max` failures by `now`.
    pub fn check(&self, key: &str, max: usize, now: i64) -> Result<(), u64> {
        let recent: Vec<i64> = self
            .failures
            .get(key)
            .map(|times| times.iter().copied().filter(|t| now - t < WINDOW).collect())
            .unwrap_or_default();
        if recent.len() < max {
            return Ok(());
        }
        let oldest = recent.iter().min().copied().unwrap_or(now);
        Err(u64::try_from(oldest + WINDOW - now).unwrap_or(1).max(1))
    }

    /// Records a failure.
    pub fn fail(&mut self, key: &str, now: i64) {
        if self.failures.len() >= SWEEP_AT {
            self.failures
                .retain(|_, times| times.iter().any(|t| now - t < WINDOW));
        }
        let times = self.failures.entry(key.to_string()).or_default();
        times.retain(|t| now - t < WINDOW);
        times.push(now);
    }

    /// Forgets a key's failures, after a success.
    pub fn clear(&mut self, key: &str) {
        self.failures.remove(key);
    }
}
