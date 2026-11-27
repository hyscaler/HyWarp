// SPDX-License-Identifier: AGPL-3.0-or-later

//! The queue between the redirect and the database writes of click
//! statistics (docs/adr/0013-click-statistics.md).
//!
//! A redirect offers its click to a bounded channel and goes on. One
//! background worker drains the channel and records the clicks one by one,
//! so a flood of redirects can hold at most [`CAPACITY`] clicks in memory
//! and at most one database connection, however slow the database is. A
//! click offered to a full queue is dropped and counted as lost.

use std::sync::{Arc, OnceLock};

use hywarp_db::Click;
use tokio::sync::{Mutex, mpsc};

use crate::Ready;
use crate::metrics::Metrics;

/// Clicks that can wait for the worker. A queued click is about a hundred
/// bytes, so the queue costs a hundred kilobytes at most. One worker
/// records a few hundred clicks a second, so this absorbs a burst of a few
/// seconds; a longer flood loses the surplus, which statistics can bear and
/// a redirect must not wait for.
pub(crate) const CAPACITY: usize = 1024;

/// A click waiting to be recorded.
pub(crate) struct Pending {
    pub(crate) ready: Ready,
    pub(crate) link_id: i64,
    pub(crate) at: i64,
    pub(crate) host: String,
    pub(crate) bot: bool,
}

/// The queue, with its worker started on first use (inside the runtime).
pub(crate) struct Clicks {
    pub(crate) sender: OnceLock<mpsc::Sender<Pending>>,
    pub(crate) metrics: Arc<Mutex<Metrics>>,
}

impl Clicks {
    pub(crate) fn new(metrics: Arc<Mutex<Metrics>>) -> Clicks {
        Clicks {
            sender: OnceLock::new(),
            metrics,
        }
    }

    /// Queues a click; a full queue drops it and counts it as lost. Never
    /// waits for the database.
    pub(crate) async fn count(&self, pending: Pending) {
        let sender = self.sender.get_or_init(|| {
            let (sender, receiver) = mpsc::channel(CAPACITY);
            tokio::spawn(work(receiver, self.metrics.clone()));
            sender
        });
        if sender.try_send(pending).is_err() {
            lost(&self.metrics, None).await;
        }
    }
}

/// Records queued clicks until every sender is gone. A failure loses that
/// click only; the worker goes on.
pub(crate) async fn work(mut receiver: mpsc::Receiver<Pending>, metrics: Arc<Mutex<Metrics>>) {
    while let Some(pending) = receiver.recv().await {
        let click = Click {
            link_id: pending.link_id,
            at: pending.at,
            referrer_host: &pending.host,
            bot: pending.bot,
        };
        if let Err(err) = pending.ready.db.record_click(&click).await {
            lost(&metrics, Some(&err.to_string())).await;
        }
    }
}

/// Counts a lost click and logs it only now and then, so a flood or a
/// database outage cannot flood the log. `reason` is `None` for a click
/// dropped by a full queue.
async fn lost(metrics: &Mutex<Metrics>, reason: Option<&str>) {
    let total = metrics.lock().await.click_lost();
    if should_log(total) {
        match reason {
            Some(reason) => tracing::warn!(reason, total, "click not recorded"),
            None => tracing::warn!(total, "click queue full, clicks dropped"),
        }
    }
}

/// Whether the `total`th lost click is logged: the 1st, 2nd, 4th, 8th and
/// so on, so a million losses write about twenty lines.
pub(crate) fn should_log(total: u64) -> bool {
    total.is_power_of_two()
}
