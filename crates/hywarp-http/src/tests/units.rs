// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::limiter::{Limiter, WINDOW};

#[test]
fn limiter() {
    let mut limiter = Limiter::default();
    assert_eq!(limiter.check("k", 2, 100), Ok(()));
    limiter.fail("k", 100);
    limiter.fail("k", 110);
    assert_eq!(
        limiter.check("k", 2, 120),
        Err(u64::try_from(WINDOW - 20).unwrap())
    );
    assert_eq!(limiter.check("other", 2, 120), Ok(()));
    // The oldest failure leaves the window.
    assert_eq!(limiter.check("k", 2, 100 + WINDOW), Ok(()));
    limiter.fail("k", 100 + WINDOW);
    assert_eq!(limiter.check("k", 2, 100 + WINDOW), Err(10));
    limiter.clear("k");
    assert_eq!(limiter.check("k", 1, 100 + WINDOW), Ok(()));
    // Old keys are swept once there are many.
    for n in 0..10_001 {
        limiter.fail(&n.to_string(), 0);
    }
    limiter.fail("late", WINDOW + 1);
    assert_eq!(limiter.check("0", 1, 1), Ok(()));
    assert_eq!(
        limiter.check("late", 1, WINDOW + 1),
        Err(u64::try_from(WINDOW).unwrap())
    );
}

#[test]
fn cookie_parsing() {
    let mut headers = HeaderMap::new();
    assert_eq!(cookies::get(&headers, "a"), None);
    headers.append(header::COOKIE, "a=1; b=2".parse().unwrap());
    headers.append(header::COOKIE, "c=3;bad".parse().unwrap());
    assert_eq!(cookies::get(&headers, "b"), Some("2"));
    assert_eq!(cookies::get(&headers, "c"), Some("3"));
    assert_eq!(cookies::get(&headers, "bad"), None);
    assert_eq!(
        cookies::set("n", "v", "/", "Lax", 5, true),
        "n=v; Path=/; HttpOnly; SameSite=Lax; Max-Age=5; Secure"
    );
    assert_eq!(cookies::set("n", "bad\nvalue", "/", "Lax", 5, false), "");
}

#[test]
fn errors() {
    let err = ApiError::too_many(7).into_response();
    assert_eq!(err.headers().get(header::RETRY_AFTER).unwrap(), "7");
    let err = ApiError::new(StatusCode::from_u16(599).unwrap(), "x").into_response();
    assert_eq!(err.status().as_u16(), 599);
    assert_eq!(
        ApiError::from(hywarp_db::DbError::Conflict).status,
        StatusCode::INTERNAL_SERVER_ERROR
    );
}

#[test]
fn client_addresses() {
    let parts = |forwarded: Option<&str>| {
        let mut builder = Request::builder();
        if let Some(value) = forwarded {
            builder = builder.header("x-forwarded-for", value);
        }
        builder.body(()).unwrap().into_parts().0
    };
    assert_eq!(ClientIp::from_parts(&parts(None), true).0, "unknown");
    assert_eq!(ClientIp::from_parts(&parts(Some("a, b ")), true).0, "b");
    assert_eq!(ClientIp::from_parts(&parts(Some("a, ")), true).0, "unknown");
    assert_eq!(ClientIp::from_parts(&parts(Some("a")), false).0, "unknown");
}

#[test]
fn clocks_and_debug() {
    assert!(system_clock()() > START);
    let mut buf = [0u8; 8];
    assert!((Runtime::system().random)(&mut buf).is_ok());
    let (_, clock) = TestClock::new();
    let app = App::setup("/x".into(), HashMap::new(), "s".into(), clock);
    assert_eq!(format!("{app:?}"), "App");
    assert!(is_unsafe(&Method::POST));
    assert!(!is_unsafe(&Method::HEAD));
}

#[tokio::test]
async fn serves_over_tcp_until_shutdown() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let world = World::new().await;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let server = tokio::spawn(serve(listener, world.app.clone(), async move {
        let _ = stopped.await;
    }));
    let mut stream = tokio::net::TcpStream::connect(addr).await.unwrap();
    stream
        .write_all(b"GET /healthz HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n")
        .await
        .unwrap();
    let mut text = String::new();
    stream.read_to_string(&mut text).await.unwrap();
    assert!(text.starts_with("HTTP/1.1 200 OK"), "{text}");
    stop.send(()).unwrap();
    server.await.unwrap().unwrap();
}
