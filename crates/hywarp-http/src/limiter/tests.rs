// SPDX-License-Identifier: AGPL-3.0-or-later

//! What the limiter keeps, not only what it answers: old events must not
//! pile up in memory.

use super::*;

fn stored(limiter: &Limiter, key: &str) -> usize {
    limiter.failures.get(key).map_or(0, Vec::len)
}

#[test]
fn a_keys_old_events_are_dropped_when_it_records() {
    let mut limiter = Limiter::new(100);
    limiter.fail("k", 1000);
    limiter.fail("k", 1050);
    limiter.fail("k", 1099);
    assert_eq!(stored(&limiter, "k"), 3);
    // Exactly one window old is out; 1 second less is still in.
    limiter.fail("k", 1100);
    assert_eq!(stored(&limiter, "k"), 3);
    limiter.fail("k", 1200);
    assert_eq!(stored(&limiter, "k"), 1);
    // Before the epoch, to tell a difference from a sum.
    let mut limiter = Limiter::new(100);
    limiter.fail("k", -5);
    limiter.fail("k", 100);
    assert_eq!(stored(&limiter, "k"), 1);
    // A far later time, to tell a difference from a quotient.
    let mut limiter = Limiter::new(100);
    limiter.fail("k", 100);
    limiter.fail("k", 100_000);
    assert_eq!(stored(&limiter, "k"), 1);
}

#[test]
fn a_sweep_drops_keys_with_no_event_in_the_window() {
    let mut limiter = Limiter::new(WINDOW);
    for n in 0..SWEEP_AT - 1 {
        limiter.fail(&n.to_string(), 0);
    }
    limiter.fail("recent", WINDOW - 10);
    assert_eq!(limiter.failures.len(), SWEEP_AT);
    limiter.fail("late", WINDOW);
    assert_eq!(limiter.failures.len(), 2);
    assert_eq!(stored(&limiter, "recent"), 1);
    assert_eq!(stored(&limiter, "late"), 1);
}

#[test]
fn counting_sees_only_the_window() {
    let mut limiter = Limiter::new(100);
    assert_eq!(limiter.count("k", 1000), 0);
    limiter.fail("k", 1000);
    limiter.fail("k", 1050);
    assert_eq!(limiter.count("k", 1050), 2);
    assert_eq!(limiter.count("other", 1050), 0);
    // One second before the first failure leaves the window, then as it
    // leaves.
    assert_eq!(limiter.count("k", 1099), 2);
    assert_eq!(limiter.count("k", 1100), 1);
    assert_eq!(limiter.count("k", 1150), 0);
    // Counting changes nothing.
    assert_eq!(stored(&limiter, "k"), 2);
    limiter.clear("k");
    assert_eq!(limiter.count("k", 1050), 0);
}
