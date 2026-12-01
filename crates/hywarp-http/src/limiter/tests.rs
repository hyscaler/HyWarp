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
fn a_cleared_key_starts_again() {
    let mut limiter = Limiter::new(100);
    limiter.fail("k", 1000);
    limiter.fail("other", 1000);
    limiter.clear("k");
    assert_eq!(stored(&limiter, "k"), 0);
    assert_eq!(limiter.check("k", 1, 1000), Ok(()));
    assert_eq!(limiter.check("other", 1, 1000), Err(100));
}

/// The shared limits of every engine see only the window, and say how
/// long to wait: as long as the oldest attempt in it has left.
#[tokio::test]
async fn shared_attempts_count_within_the_window() {
    for t in hywarp_db::testkit::all().await {
        let at = |now| Shared::new(&t.db, now);
        let counts = async |now, keys: &[&str]| -> Vec<usize> {
            let all = at(now).attempts(keys).await.unwrap();
            all.into_iter().map(Attempts::count).collect()
        };
        assert_eq!(counts(1000, &["k"]).await, [0]);
        at(1000).fail(&["k"]).await;
        at(1050).fail(&["k", "other"]).await;
        assert_eq!(counts(1050, &["k", "other", "none"]).await, [2, 1, 0]);
        // One second before the first attempt leaves the window, then as
        // it leaves.
        assert_eq!(counts(1000 + WINDOW - 1, &["k"]).await, [2]);
        assert_eq!(counts(1000 + WINDOW, &["k"]).await, [1]);

        assert!(at(1060).check(&[("k", 3), ("other", 2)]).await.is_ok());
        let refused = at(1060).check(&[("k", 3), ("other", 1)]).await;
        assert_eq!(
            refused.unwrap_err().retry_after,
            Some(u64::try_from(1050 + WINDOW - 1060).unwrap())
        );
        let refused = at(1060).check(&[("k", 2), ("other", 5)]).await;
        assert_eq!(
            refused.unwrap_err().retry_after,
            Some(u64::try_from(1000 + WINDOW - 1060).unwrap())
        );

        at(1060).clear("k").await;
        assert_eq!(counts(1060, &["k", "other"]).await, [0, 1]);
    }
}

#[test]
fn a_full_window_waits_at_least_a_second() {
    let attempts = |oldest| Attempts {
        count: 1,
        oldest,
        now: 1000,
    };
    assert_eq!(attempts(Some(1000)).check(2), Ok(()));
    let wait = |oldest| attempts(oldest).check(1).unwrap_err().retry_after;
    assert_eq!(wait(Some(1000 - WINDOW)), Some(1));
    assert_eq!(wait(Some(1000 - WINDOW - 50)), Some(1));
    assert_eq!(wait(None), Some(u64::try_from(WINDOW).unwrap()));
    assert_eq!(attempts(None).count(), 1);
}

/// A database that cannot count refuses the request; one that cannot
/// write an attempt or clear them is logged.
#[tokio::test]
async fn shared_limits_fail_closed() {
    let t = hywarp_db::testkit::sqlite().await;
    t.db.close().await;
    let limits = Shared::new(&t.db, 1000);
    assert!(limits.attempts(&["k"]).await.is_err());
    assert!(limits.check(&[("k", 5)]).await.is_err());
    crate::tests::capture_logs();
    limits.fail(&["k"]).await;
    limits.clear("k").await;
    let lines = crate::tests::logged();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].contains("cannot count an attempt"), "{lines:?}");
    assert!(lines[1].contains("cannot clear attempts"), "{lines:?}");
}
