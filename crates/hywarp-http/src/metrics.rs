// SPDX-License-Identifier: AGPL-3.0-or-later

//! Prometheus metrics at `/metrics` (docs/API.md), for the bearer token in
//! `METRICS_TOKEN`. Requests are counted by method, matched route (the
//! pattern, never the path itself, so the number of series stays small)
//! and status, with a duration histogram.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Instant;

use axum::extract::{MatchedPath, Request, State};
use axum::http::{HeaderMap, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use crate::{ApiError, App};

/// Histogram bucket bounds, in seconds.
const BUCKETS: [f64; 11] = [
    0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1.0, 2.5, 5.0, 10.0,
];

/// Counters kept in memory since the server started.
#[derive(Debug, Default)]
pub(crate) struct Metrics {
    requests: BTreeMap<(String, String, u16), u64>,
    durations: BTreeMap<(String, String), Histogram>,
    redirects: u64,
    clicks_lost: u64,
}

#[derive(Debug, Default)]
struct Histogram {
    buckets: [u64; BUCKETS.len()],
    count: u64,
    sum: f64,
}

impl Metrics {
    pub(crate) fn record(&mut self, method: String, route: String, status: u16, seconds: f64) {
        *self
            .requests
            .entry((method.clone(), route.clone(), status))
            .or_default() += 1;
        let histogram = self.durations.entry((method, route)).or_default();
        for (count, bound) in histogram.buckets.iter_mut().zip(BUCKETS) {
            if seconds <= bound {
                *count += 1;
            }
        }
        histogram.count += 1;
        histogram.sum += seconds;
    }

    /// Counts a short link's redirect (it is not a routed request, so
    /// [`track`] does not see it).
    pub(crate) fn redirected(&mut self) {
        self.redirects += 1;
    }

    /// Counts a click that could not be recorded; answers how many there
    /// are now.
    pub(crate) fn click_lost(&mut self) -> u64 {
        self.clicks_lost += 1;
        self.clicks_lost
    }

    /// The Prometheus text format.
    pub(crate) fn render(&self, started_at: i64) -> String {
        let mut out = String::new();
        let version = env!("CARGO_PKG_VERSION");
        // Writing to a String cannot fail.
        let _ = write!(
            out,
            "# HELP hywarp_build_info The running version.\n\
             # TYPE hywarp_build_info gauge\n\
             hywarp_build_info{{version=\"{version}\"}} 1\n\
             # HELP hywarp_start_time_seconds When the server started, in Unix seconds.\n\
             # TYPE hywarp_start_time_seconds gauge\n\
             hywarp_start_time_seconds {started_at}\n\
             # HELP hywarp_http_requests_total Requests answered, by method, route and status.\n\
             # TYPE hywarp_http_requests_total counter\n"
        );
        for ((method, route, status), count) in &self.requests {
            let _ = writeln!(
                out,
                "hywarp_http_requests_total{{method=\"{method}\",route=\"{route}\",status=\"{status}\"}} {count}"
            );
        }
        let _ = write!(
            out,
            "# HELP hywarp_redirects_total Short link redirects answered.\n\
             # TYPE hywarp_redirects_total counter\n\
             hywarp_redirects_total {}\n\
             # HELP hywarp_clicks_lost_total Clicks that could not be recorded.\n\
             # TYPE hywarp_clicks_lost_total counter\n\
             hywarp_clicks_lost_total {}\n",
            self.redirects, self.clicks_lost
        );
        out.push_str(
            "# HELP hywarp_http_request_duration_seconds Time to answer, by method and route.\n\
             # TYPE hywarp_http_request_duration_seconds histogram\n",
        );
        for ((method, route), histogram) in &self.durations {
            let labels = format!("method=\"{method}\",route=\"{route}\"");
            for (count, bound) in histogram.buckets.iter().zip(BUCKETS) {
                let _ = writeln!(
                    out,
                    "hywarp_http_request_duration_seconds_bucket{{{labels},le=\"{bound}\"}} {count}"
                );
            }
            let _ = writeln!(
                out,
                "hywarp_http_request_duration_seconds_bucket{{{labels},le=\"+Inf\"}} {count}\n\
                 hywarp_http_request_duration_seconds_sum{{{labels}}} {sum}\n\
                 hywarp_http_request_duration_seconds_count{{{labels}}} {count}",
                count = histogram.count,
                sum = histogram.sum,
            );
        }
        out
    }
}

/// Counts a routed request and how long it took.
pub(crate) async fn track(State(app): State<App>, req: Request, next: Next) -> Response {
    let method = req.method().to_string();
    let route = req
        .extensions()
        .get::<MatchedPath>()
        .map_or("unmatched", MatchedPath::as_str)
        .to_string();
    let started = Instant::now();
    let response = next.run(req).await;
    let seconds = started.elapsed().as_secs_f64();
    let status = response.status().as_u16();
    app.inner
        .metrics
        .lock()
        .await
        .record(method, route, status, seconds);
    response
}

/// `GET /metrics`: `404` without `METRICS_TOKEN`, `401` for another token.
pub(crate) async fn serve(
    State(app): State<App>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    let ready = app.ready_state().await?;
    let expected = ready
        .config
        .metrics_token
        .as_ref()
        .ok_or_else(ApiError::not_found)?;
    let sent = headers
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("Bearer "))
        .unwrap_or_default();
    if !hywarp_auth::secrets_match(sent, expected.expose()) {
        return Err(ApiError::unauthorized());
    }
    let text = app.inner.metrics.lock().await.render(app.inner.started_at);
    Ok((
        [(
            header::CONTENT_TYPE,
            "text/plain; version=0.0.4; charset=utf-8",
        )],
        text,
    )
        .into_response())
}
