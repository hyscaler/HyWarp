// SPDX-License-Identifier: AGPL-3.0-or-later

//! Failure counting for logins, TOTP codes and the setup secret, and the
//! per-hour budget of link creation: after `max` events within the window,
//! a key is refused until the oldest event leaves the window. Kept in
//! memory; a restart forgets it, which the single process deployment
//! (ADR 0002) makes acceptable.

use std::collections::HashMap;

/// The window failures are counted in, in seconds.
pub const WINDOW: i64 = 15 * 60;
/// Entries kept before old ones are swept.
const SWEEP_AT: usize = 10_000;

/// Events per key, counted within a window.
#[derive(Debug)]
pub struct Limiter {
    window: i64,
    failures: HashMap<String, Vec<i64>>,
}

impl Default for Limiter {
    fn default() -> Limiter {
        Limiter::new(WINDOW)
    }
}

impl Limiter {
    /// A limiter counting events within `window` seconds.
    pub fn new(window: i64) -> Limiter {
        Limiter {
            window,
            failures: HashMap::new(),
        }
    }

    /// The times of `key`'s failures still in the window at `now`.
    fn recent(&self, key: &str, now: i64) -> Vec<i64> {
        self.failures
            .get(key)
            .map(|times| {
                times
                    .iter()
                    .copied()
                    .filter(|t| now - t < self.window)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// How many failures `key` has in the window at `now`.
    pub fn count(&self, key: &str, now: i64) -> usize {
        self.recent(key, now).len()
    }

    /// `Err(seconds to wait)` when `key` reached `max` failures by `now`.
    pub fn check(&self, key: &str, max: usize, now: i64) -> Result<(), u64> {
        let recent = self.recent(key, now);
        if recent.len() < max {
            return Ok(());
        }
        let oldest = recent.iter().min().copied().unwrap_or(now);
        Err(u64::try_from(oldest + self.window - now)
            .unwrap_or(1)
            .max(1))
    }

    /// Records a failure.
    pub fn fail(&mut self, key: &str, now: i64) {
        if self.failures.len() >= SWEEP_AT {
            self.failures
                .retain(|_, times| times.iter().any(|t| now - t < self.window));
        }
        let times = self.failures.entry(key.to_string()).or_default();
        times.retain(|t| now - t < self.window);
        times.push(now);
    }

    /// Forgets a key's failures, after a success.
    pub fn clear(&mut self, key: &str) {
        self.failures.remove(key);
    }
}

#[cfg(test)]
mod tests;
