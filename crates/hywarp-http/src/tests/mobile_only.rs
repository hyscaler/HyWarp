// SPDX-License-Identifier: AGPL-3.0-or-later

//! Mobile-only links: phones and tablets are redirected, everything else
//! gets the QR code of the short address
//! (docs/adr/0021-mobile-only-links.md).

use std::time::Duration;

use super::links::{assert_gone, assert_page_style, create, personal};
use crate::phone::{PHONE_CSP, PHONE_SCRIPT};
use super::*;

const TOKEN: &str = "a metrics token of thirty-two chars";
const TARGET: &str = "https://example.com/app?x=1";
const VARY: &str = "Sec-CH-UA-Mobile, User-Agent";

const IPHONE: &str = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1";
const ANDROID_PHONE: &str = "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36";
const ANDROID_TABLET: &str = "Mozilla/5.0 (Linux; Android 10; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const DESKTOP: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const PREVIEW_BOT: &str =
    "Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) facebookexternalhit/1.1";

type Headers = &'static [(&'static str, &'static str)];

/// Visitors that are redirected.
const MOBILE: [(&str, Headers); 5] = [
    ("iphone", &[("user-agent", IPHONE)]),
    (
        "android phone",
        &[("user-agent", ANDROID_PHONE), ("sec-ch-ua-mobile", "?1")],
    ),
    (
        "android tablet",
        &[("user-agent", ANDROID_TABLET), ("sec-ch-ua-mobile", "?0")],
    ),
    ("android tablet, no hint", &[("user-agent", ANDROID_TABLET)]),
    (
        "hint alone",
        &[("user-agent", DESKTOP), ("sec-ch-ua-mobile", "?1")],
    ),
];

/// Visitors that get the QR code.
const OTHERS: [(&str, Headers); 5] = [
    (
        "desktop with the hint",
        &[("user-agent", DESKTOP), ("sec-ch-ua-mobile", "?0")],
    ),
    ("desktop without the hint", &[("user-agent", DESKTOP)]),
    ("no user agent", &[]),
    ("no user agent, hint", &[("sec-ch-ua-mobile", "?1")]),
    (
        "preview bot",
        &[("user-agent", PREVIEW_BOT), ("sec-ch-ua-mobile", "?1")],
    ),
];

/// A mobile-only link to [`TARGET`], titled "Secret launch".
async fn mobile_only(client: &mut Client, workspace: i64, slug: &str) -> i64 {
    let made = create(
        client,
        workspace,
        json!({
            "slug": slug,
            "target_url": TARGET,
            "title": "Secret launch",
            "mobile_only": true,
        }),
    )
    .await;
    assert_eq!(made.status, StatusCode::CREATED, "{:?}", made.json());
    assert_eq!(made.json()["mobile_only"], true);
    made.json()["id"].as_i64().unwrap()
}

async fn visit(world: &World, method: Method, path: &str, headers: Headers) -> Answer {
    world.client().call_with(method, path, None, headers).await
}

/// The QR page of `address`: nothing of the link but its short address.
fn assert_phone_page(answer: &Answer, address: &str, what: &str) {
    assert_eq!(answer.status, StatusCode::OK, "{what}");
    assert!(answer.header(header::LOCATION).is_empty(), "{what}");
    assert_eq!(answer.header(header::CACHE_CONTROL), "no-store", "{what}");
    assert_eq!(answer.header(header::VARY), VARY, "{what}");
    assert_eq!(
        answer.header(header::REFERRER_POLICY),
        "no-referrer",
        "{what}"
    );
    assert_eq!(
        answer.header(header::CONTENT_TYPE),
        "text/html; charset=utf-8",
        "{what}"
    );
    assert_eq!(
        answer.header(header::CONTENT_SECURITY_POLICY),
        PHONE_CSP,
        "{what}"
    );
    let page = String::from_utf8_lossy(&answer.bytes);
    if page.is_empty() {
        return;
    }
    assert!(
        page.contains("<h1>Open this link on a phone or tablet</h1>"),
        "{what}"
    );
    assert!(
        page.contains(&format!(
            "<div class=\"qr\" role=\"img\" aria-label=\"QR code of {address}\"><svg "
        )),
        "{what}: {page}"
    );
    // The address as text to select, and a Copy button that only the
    // script shows; its message is announced.
    assert!(
        page.contains(&format!(
            "<p class=\"target\" id=\"address\">{address}</p>\n\
             <button type=\"button\" class=\"copy\" id=\"copy\" hidden>Copy</button>"
        )),
        "{what}: {page}"
    );
    assert!(
        page.contains("<p class=\"sr\" id=\"copied\" role=\"status\" aria-live=\"polite\"></p>"),
        "{what}"
    );
    assert!(page.contains(&format!("<script>{PHONE_SCRIPT}</script>")));
    assert_eq!(page.matches("<script").count(), 1, "{what}");
    // The mark, centred both ways.
    assert!(page.contains("<svg class=\"mark\" viewBox=\"0 0 32 32\" aria-hidden=\"true\">"));
    assert!(page.contains("align-items:center;justify-content:center"));
    assert!(
        page.contains("<meta name=\"robots\" content=\"noindex\">"),
        "{what}"
    );
    // Neither the destination nor the title, and no way on from here.
    for hidden in ["example.com", "Secret launch", "<a ", "<?xml", "Continue"] {
        assert!(!page.contains(hidden), "{what}: {hidden}");
    }
    assert_page_style(&page, what);
}

/// The hash in the policy is the hash of the script, so the browser runs
/// it and nothing else; the script holds no address of its own.
#[test]
fn the_qr_page_policy_allows_exactly_its_script() {
    let hex = hywarp_auth::token_hash(PHONE_SCRIPT);
    let digest = data_encoding::HEXLOWER.decode(hex.as_bytes()).unwrap();
    let hash = data_encoding::BASE64.encode(&digest);
    assert!(
        PHONE_CSP.contains(&format!("script-src 'sha256-{hash}';")),
        "sha256-{hash}"
    );
    assert!(PHONE_CSP.starts_with("default-src 'none';"));
    assert!(!PHONE_CSP.contains("connect-src"));
    assert!(PHONE_SCRIPT.contains("getElementById(\"address\").textContent"));
    assert!(PHONE_SCRIPT.contains("b.hidden=false"));
    assert!(!PHONE_SCRIPT.contains("http"));
}

/// Clicks are counted after the redirect is answered: waits until the link
/// has `expected`, then a little longer for any that should not come.
async fn counted(world: &World, id: i64, expected: i64) {
    for _ in 0..500 {
        if world.t.db.link(id).await.unwrap().unwrap().clicks == expected {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(world.t.db.link(id).await.unwrap().unwrap().clicks, expected);
}

async fn redirects(world: &World) -> String {
    let bearer = format!("Bearer {TOKEN}");
    let text = world
        .client()
        .call_with(Method::GET, "/metrics", None, &[("authorization", &bearer)])
        .await;
    String::from_utf8(text.bytes)
        .unwrap()
        .lines()
        .find(|line| line.starts_with("hywarp_redirects_total "))
        .unwrap()
        .to_string()
}

#[tokio::test]
async fn phones_and_tablets_are_redirected_and_the_rest_get_the_qr_code() {
    for world in World::every_engine(&[("METRICS_TOKEN", TOKEN)]).await {
        let which = world.engine();
        let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
        let mine = personal(&mut ada).await;
        let id = mobile_only(&mut ada, mine, "app").await;

        for (who, headers) in MOBILE {
            let what = format!("{which} {who}");
            for method in [Method::GET, Method::HEAD] {
                let answer = visit(&world, method, "/app", headers).await;
                assert_eq!(answer.status, StatusCode::FOUND, "{what}");
                assert_eq!(answer.header(header::LOCATION), TARGET, "{what}");
                assert_eq!(answer.header(header::CACHE_CONTROL), "no-store", "{what}");
                assert_eq!(answer.header(header::VARY), VARY, "{what}");
            }
        }
        // One click per `GET`, none for a `HEAD`.
        counted(&world, id, 5).await;
        assert_eq!(redirects(&world).await, "hywarp_redirects_total 10");

        for (who, headers) in OTHERS {
            let what = format!("{which} {who}");
            for method in [Method::GET, Method::HEAD] {
                let answer = visit(&world, method.clone(), "/app", headers).await;
                assert_phone_page(&answer, "http://127.0.0.1:8080/app", &what);
                assert_eq!(answer.bytes.is_empty(), method == Method::HEAD, "{what}");
            }
        }
        // Showing the code is neither a click nor a redirect.
        counted(&world, id, 5).await;
        assert_eq!(redirects(&world).await, "hywarp_redirects_total 10");
    }
}

#[tokio::test]
async fn the_preview_of_a_mobile_only_link_is_for_phones_too() {
    let world = World::with_env(&[("SHORT_URL", "https://s.example")]).await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let id = mobile_only(&mut ada, mine, "app").await;

    // A phone sees where it would be sent, as for any link.
    let answer = visit(&world, Method::GET, "/app+", &[("user-agent", IPHONE)]).await;
    assert_eq!(answer.status, StatusCode::OK);
    assert_eq!(answer.header(header::VARY), VARY);
    let page = String::from_utf8_lossy(&answer.bytes);
    assert!(page.contains("https://example.com/app?x=1"), "{page}");
    assert!(page.contains(">Continue to this address</a>"), "{page}");

    // Anything else gets the code, on either host, with the short address.
    let hosts: [(&str, Headers); 2] = [
        ("main host", &[("user-agent", DESKTOP)]),
        (
            "short host",
            &[("user-agent", DESKTOP), ("host", "s.example")],
        ),
    ];
    for (who, headers) in hosts {
        for path in ["/app+", "/app"] {
            let answer = world
                .client()
                .call_with(Method::GET, path, None, headers)
                .await;
            assert_phone_page(&answer, "https://s.example/app", &format!("{who} {path}"));
        }
    }
    counted(&world, id, 0).await;
}

#[tokio::test]
async fn other_links_answer_every_device_alike() {
    let world = World::new().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let mine = personal(&mut ada).await;
    let made = create(
        &mut ada,
        mine,
        json!({"slug": "all", "target_url": TARGET, "mobile_only": false}),
    )
    .await;
    assert_eq!(made.json()["mobile_only"], false);
    let made = create(
        &mut ada,
        mine,
        json!({"slug": "plain", "target_url": TARGET}),
    )
    .await;
    assert_eq!(made.json()["mobile_only"], false);

    for (who, headers) in MOBILE.into_iter().chain(OTHERS) {
        for path in ["/all", "/plain"] {
            let answer = visit(&world, Method::GET, path, headers).await;
            assert_eq!(answer.status, StatusCode::FOUND, "{who}");
            assert_eq!(answer.header(header::LOCATION), TARGET, "{who}");
            // The answer does not depend on the device, and says so.
            assert!(!answer.headers.contains_key(header::VARY), "{who}");
        }
        let answer = visit(&world, Method::GET, "/all+", headers).await;
        assert_eq!(answer.status, StatusCode::OK, "{who}");
        assert!(!answer.headers.contains_key(header::VARY), "{who}");
    }
}

#[tokio::test]
async fn a_link_that_is_off_answers_gone_before_any_device_check() {
    let world = World::new().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let (mut admin, _) = world.signed_in("root@example.com", Role::Admin).await;
    let mine = personal(&mut ada).await;
    let disabled = mobile_only(&mut ada, mine, "disabled").await;
    let off = ada
        .call(
            Method::PATCH,
            &format!("/api/v1/links/{disabled}"),
            Some(json!({"disabled": true})),
        )
        .await;
    assert_eq!(off.status, StatusCode::OK);
    // Still mobile-only: a field that is not sent stays as it is.
    assert_eq!(off.json()["mobile_only"], true);
    let expiring = create(
        &mut ada,
        mine,
        json!({
            "slug": "expired",
            "target_url": TARGET,
            "mobile_only": true,
            "expires_at": START + 10,
        }),
    )
    .await;
    assert_eq!(expiring.status, StatusCode::CREATED);
    world.clock.advance(11);
    mobile_only(&mut ada, mine, "down").await;
    let taken = admin
        .call(
            Method::POST,
            "/api/v1/admin/takedowns",
            Some(json!({"slug": "down", "reason": "phishing"})),
        )
        .await;
    assert_eq!(taken.status, StatusCode::CREATED, "{:?}", taken.json());
    let blocked = create(
        &mut ada,
        mine,
        json!({"slug": "blocked", "target_url": "https://bad.example/x", "mobile_only": true}),
    )
    .await;
    assert_eq!(blocked.status, StatusCode::CREATED);
    let host = admin
        .call(
            Method::POST,
            "/api/v1/admin/blocked-hosts",
            Some(json!({"pattern": "bad.example"})),
        )
        .await;
    assert_eq!(host.status, StatusCode::CREATED, "{:?}", host.json());

    for slug in ["disabled", "expired", "down", "blocked"] {
        for (who, headers) in MOBILE.into_iter().chain(OTHERS) {
            for suffix in ["", "+"] {
                let what = format!("{slug}{suffix} {who}");
                let answer = visit(&world, Method::GET, &format!("/{slug}{suffix}"), headers).await;
                assert_gone(&answer, &what);
                let page = String::from_utf8_lossy(&answer.bytes);
                assert!(!page.contains("<svg"), "{what}");
                assert!(!page.contains("bad.example"), "{what}");
            }
        }
    }
}

#[tokio::test]
async fn mobile_only_is_set_changed_and_kept_in_every_version() {
    for world in World::every_engine(&[]).await {
        let which = world.engine();
        let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
        let mine = personal(&mut ada).await;
        let id = mobile_only(&mut ada, mine, "app").await;
        let path = format!("/api/v1/links/{id}");

        let one = ada.call(Method::GET, &path, None).await;
        assert_eq!(one.json()["mobile_only"], true, "{which}");
        let list = ada
            .call(
                Method::GET,
                &format!("/api/v1/workspaces/{mine}/links"),
                None,
            )
            .await;
        assert_eq!(list.json()["items"][0]["mobile_only"], true, "{which}");

        // Left out, it stays; `false` turns it off; `true` on again.
        for (body, expected) in [
            (json!({"title": "Renamed"}), true),
            (json!({"mobile_only": false}), false),
            (json!({"title": "Again"}), false),
            (json!({"mobile_only": true}), true),
        ] {
            let answer = ada.call(Method::PATCH, &path, Some(body.clone())).await;
            assert_eq!(answer.status, StatusCode::OK, "{which} {body}");
            assert_eq!(answer.json()["mobile_only"], expected, "{which} {body}");
            let seen = visit(&world, Method::GET, "/app", &[("user-agent", DESKTOP)]).await;
            let status = if expected {
                StatusCode::OK
            } else {
                StatusCode::FOUND
            };
            assert_eq!(seen.status, status, "{which} {body}");
        }
        let wrong = ada
            .call(Method::PATCH, &path, Some(json!({"mobile_only": "yes"})))
            .await;
        problem(&wrong, StatusCode::UNPROCESSABLE_ENTITY);

        let history = ada
            .call(Method::GET, &format!("{path}/history"), None)
            .await;
        let versions: Vec<bool> = history.json()["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|version| version["mobile_only"].as_bool().unwrap())
            .collect();
        assert_eq!(versions, [true, true, false, false, true], "{which}");

        // Each change is an audit event of the link, like any other.
        let (mut admin, _) = world.signed_in("root@example.com", Role::Admin).await;
        let audit = admin
            .call(Method::GET, "/api/v1/audit?per_page=100", None)
            .await;
        let target = format!("link:{id}");
        let events = audit.json()["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|event| event["action"] == "link.updated" && event["target"] == *target)
            .count();
        assert_eq!(events, 4, "{which}");
    }
}

#[test]
fn an_address_too_long_for_a_code_is_an_error() {
    let answer = crate::phone::phone_page(&"a".repeat(4000));
    assert_eq!(answer.status(), StatusCode::INTERNAL_SERVER_ERROR);
}
