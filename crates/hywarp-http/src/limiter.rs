// SPDX-License-Identifier: AGPL-3.0-or-later

//! Rate limits: after `max` events within the window, a key is refused
//! until the oldest event leaves the window.
//!
//! Two kinds (docs/adr/0024-several-instances.md). [`Shared`] counts in
//! the database, so every server on it sees the same count: the limits a
//! bypass would weaken (failed logins and the CAPTCHA they trigger, TOTP
//! codes, sign-ups, password resets, invitations). [`Limiter`] counts in
//! this server's memory, which a restart forgets: the setup secret (setup
//! mode has no database, and each server prints its own secret), the
//! budget of link creation and the screen size reports.

use std::collections::HashMap;

use hywarp_db::Db;

use crate::ApiError;

/// Attempts counted in the database within [`WINDOW`], keyed by the
/// SHA-256 of the key (which names an address, an email or a user).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shared<'a> {
    db: &'a Db,
    now: i64,
}

/// A key's attempts in the window, as the database counted them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Attempts {
    count: usize,
    oldest: Option<i64>,
    now: i64,
}

impl Attempts {
    /// How many there are.
    pub(crate) fn count(self) -> usize {
        self.count
    }

    /// `429` with the seconds to wait when there are `max` or more.
    pub(crate) fn check(self, max: usize) -> Result<(), ApiError> {
        if self.count < max {
            return Ok(());
        }
        let oldest = self.oldest.unwrap_or(self.now);
        let wait = u64::try_from(oldest + WINDOW - self.now).unwrap_or(1);
        Err(ApiError::too_many(wait.max(1)))
    }
}

impl<'a> Shared<'a> {
    /// The shared limits of `db`, at `now`.
    pub(crate) fn new(db: &'a Db, now: i64) -> Shared<'a> {
        Shared { db, now }
    }

    /// The attempts of each key, in order. A database that cannot count
    /// them refuses the request: the limit fails closed.
    pub(crate) async fn attempts(&self, keys: &[&str]) -> Result<Vec<Attempts>, ApiError> {
        let mut all = Vec::with_capacity(keys.len());
        for key in keys {
            let (count, oldest) = self
                .db
                .rate_attempts(&hywarp_auth::token_hash(key), self.now - WINDOW)
                .await?;
            all.push(Attempts {
                count: usize::try_from(count).unwrap_or(usize::MAX),
                oldest,
                now: self.now,
            });
        }
        Ok(all)
    }

    /// `429` when any key reached its maximum.
    pub(crate) async fn check(&self, limits: &[(&str, usize)]) -> Result<(), ApiError> {
        let keys: Vec<&str> = limits.iter().map(|(key, _)| *key).collect();
        let all = self.attempts(&keys).await?;
        all.into_iter()
            .zip(limits)
            .try_for_each(|(attempts, (_, max))| attempts.check(*max))
    }

    /// Counts an attempt of each key. The request's answer is decided by
    /// now, so a failed write is logged, not answered; a database that
    /// fails here fails the next check too.
    pub(crate) async fn fail(&self, keys: &[&str]) {
        for key in keys {
            let written = self
                .db
                .record_rate_attempt(&hywarp_auth::token_hash(key), self.now)
                .await;
            log_failure(written, "cannot count an attempt");
        }
    }

    /// Forgets `key`'s attempts, after a success; a failure is logged.
    pub(crate) async fn clear(&self, key: &str) {
        let cleared = self
            .db
            .clear_rate_attempts(&hywarp_auth::token_hash(key))
            .await;
        log_failure(cleared, "cannot clear attempts");
    }
}

/// Logs a rate limit write that failed.
fn log_failure(result: Result<(), hywarp_db::DbError>, message: &'static str) {
    if let Err(err) = result {
        let error = err.to_string();
        tracing::error!(error, message);
    }
}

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
