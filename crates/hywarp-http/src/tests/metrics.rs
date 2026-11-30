// SPDX-License-Identifier: AGPL-3.0-or-later

//! `/metrics`.

use super::*;

const TOKEN: &str = "a metrics token of thirty-two chars";

async fn scrape(client: &mut Client, token: &str) -> Answer {
    let bearer = format!("Bearer {token}");
    client
        .call_with(Method::GET, "/metrics", None, &[("authorization", &bearer)])
        .await
}

#[tokio::test]
async fn requests_are_counted_by_route() {
    let world = World::with_env(&[("METRICS_TOKEN", TOKEN)]).await;
    let (mut client, user) = world.signed_in("ada@example.com", Role::Admin).await;
    client.call(Method::GET, "/healthz", None).await;
    for id in [user.id, 999] {
        client
            .call(
                Method::PATCH,
                &format!("/api/v1/users/{id}"),
                Some(json!({"name": "A"})),
            )
            .await;
    }
    let answer = scrape(&mut client, TOKEN).await;
    assert_eq!(answer.status, StatusCode::OK);
    assert!(
        answer
            .header(header::CONTENT_TYPE)
            .starts_with("text/plain; version=0.0.4")
    );
    let text = String::from_utf8(answer.bytes).unwrap();
    for line in [
        "hywarp_build_info{version=\"",
        &format!("hywarp_start_time_seconds {START}"),
        "hywarp_http_requests_total{method=\"GET\",route=\"/healthz\",status=\"200\"} 1",
        "hywarp_http_requests_total{method=\"POST\",route=\"/api/v1/auth/login\",status=\"200\"} 1",
        // The route pattern, not the path: one series for every user.
        "hywarp_http_requests_total{method=\"PATCH\",route=\"/api/v1/users/{id}\",status=\"200\"} 1",
        "hywarp_http_requests_total{method=\"PATCH\",route=\"/api/v1/users/{id}\",status=\"404\"} 1",
        "hywarp_http_request_duration_seconds_count{method=\"GET\",route=\"/healthz\"} 1",
        "hywarp_http_request_duration_seconds_bucket{method=\"GET\",route=\"/healthz\",le=\"+Inf\"} 1",
    ] {
        assert!(text.contains(line), "{line} in\n{text}");
    }
}

#[tokio::test]
async fn metrics_need_their_token() {
    let world = World::with_env(&[("METRICS_TOKEN", TOKEN)]).await;
    let mut client = world.client();
    problem(
        &scrape(&mut client, "wrong").await,
        StatusCode::UNAUTHORIZED,
    );
    let answer = client.call(Method::GET, "/metrics", None).await;
    problem(&answer, StatusCode::UNAUTHORIZED);
    // Without METRICS_TOKEN, there are none.
    let world = World::new().await;
    problem(
        &scrape(&mut world.client(), TOKEN).await,
        StatusCode::NOT_FOUND,
    );
    // Nor before setup.
    let dir = tempfile::tempdir().unwrap();
    let app = App::setup(
        dir.path().into(),
        HashMap::new(),
        "s".into(),
        Runtime::system(),
    );
    let answer = scrape(&mut Client::new(router(app)), TOKEN).await;
    problem(&answer, StatusCode::SERVICE_UNAVAILABLE);
}

#[test]
fn slow_requests_fall_in_the_higher_buckets() {
    let mut metrics = crate::metrics::Metrics::default();
    metrics.record("GET".into(), "/x".into(), 200, 20.0);
    metrics.record("GET".into(), "/x".into(), 200, 0.001);
    // On a bound: inside it.
    metrics.record("GET".into(), "/x".into(), 200, 0.5);
    let text = metrics.render(0);
    for (bound, count) in [
        ("0.005", 1),
        ("0.25", 1),
        ("0.5", 2),
        ("10", 2),
        ("+Inf", 3),
    ] {
        let line = format!("route=\"/x\",le=\"{bound}\"}} {count}\n");
        assert!(text.contains(&line), "{line} in\n{text}");
    }
    assert!(
        text.contains("_sum{method=\"GET\",route=\"/x\"} 20.501"),
        "{text}"
    );
}
