// SPDX-License-Identifier: AGPL-3.0-or-later

//! The optional CAPTCHA (ADR 0020) against a small provider run here,
//! which answers in each real provider's shape. No test calls a real one.

use std::collections::HashSet;
use std::sync::Mutex as StdMutex;
use std::time::Duration;

use axum::extract::{Path, State as AxState};
use axum::response::IntoResponse;
use axum::routing::post;
use hywarp_config::CaptchaProvider;

use super::email::{next_mail, smtp_server, token_in};
use super::*;
use crate::captcha::{FAILED, MAX_TOKEN, MISSING, Refused, UNAVAILABLE, USED, Verdict};

const SITE_KEY: &str = "site-key_1";
const SECRET_KEY: &str = "s3cret-k1";
const STRICT: &str = "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; \
    img-src 'self' data:; font-src 'self' data:; connect-src 'self'; frame-ancestors 'none'; \
    base-uri 'self'; form-action 'self'; object-src 'none'";

/// How the provider answers.
#[derive(Clone, PartialEq)]
enum Mode {
    /// Judges the token as the real one would.
    Verify,
    Status,
    Huge,
    Hang,
    Redirect,
    /// This body, whatever is asked.
    Body(&'static str),
}

struct Knobs {
    mode: Mode,
    /// Every form posted to it.
    forms: Vec<HashMap<String, String>>,
    /// The tokens it has passed: a token is good once.
    used: HashSet<String>,
}

type Shared = Arc<StdMutex<Knobs>>;

/// A verdict in the shape `provider` sends. A token starting with `good`
/// passes once, one starting with `expired` is too old, any other is
/// wrong.
fn judge(knobs: &Shared, provider: &str, form: &HashMap<String, String>) -> Value {
    let token = form.get("response").cloned().unwrap_or_default();
    let (duplicate, expired) = match provider {
        "hcaptcha" => ("already-seen-response", "expired-input-response"),
        _ => ("timeout-or-duplicate", "timeout-or-duplicate"),
    };
    let code = if form.get("secret").map(String::as_str) != Some(SECRET_KEY) {
        Some("invalid-input-secret")
    } else if token.starts_with("expired") {
        Some(expired)
    } else if !token.starts_with("good") {
        Some("invalid-input-response")
    } else if !knobs.lock().unwrap().used.insert(token) {
        Some(duplicate)
    } else {
        None
    };
    match (code, provider) {
        (None, "turnstile") => json!({
            "success": true,
            "error-codes": [],
            "challenge_ts": "2026-11-30T10:00:00.000Z",
            "hostname": "example.com",
            "action": "",
            "cdata": "",
            "metadata": {"interactive": false},
        }),
        (None, "hcaptcha") => json!({
            "success": true,
            "challenge_ts": "2026-11-30T10:00:00.000000Z",
            "hostname": "example.com",
            "credit": false,
        }),
        (None, _) => json!({
            "success": true,
            "challenge_ts": "2026-11-30T10:00:00Z",
            "hostname": "example.com",
        }),
        (Some(code), "turnstile") => {
            json!({"success": false, "error-codes": [code], "messages": []})
        }
        (Some(code), _) => json!({"success": false, "error-codes": [code]}),
    }
}

async fn siteverify(
    AxState(knobs): AxState<Shared>,
    Path(provider): Path<String>,
    body: String,
) -> axum::response::Response {
    let form: HashMap<String, String> = serde_urlencoded::from_str(&body).unwrap();
    let mode = {
        let mut knobs = knobs.lock().unwrap();
        knobs.forms.push(form.clone());
        knobs.mode.clone()
    };
    match mode {
        Mode::Verify => axum::Json(judge(&knobs, &provider, &form)).into_response(),
        Mode::Status => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        Mode::Huge => {
            axum::Json(json!({"success": true, "hostname": "x".repeat(32 * 1024)})).into_response()
        }
        Mode::Hang => {
            tokio::time::sleep(Duration::from_secs(30)).await;
            axum::Json(json!({"success": true})).into_response()
        }
        Mode::Redirect => (
            StatusCode::TEMPORARY_REDIRECT,
            [(header::LOCATION, "/verify/passes")],
        )
            .into_response(),
        Mode::Body(text) => ([(header::CONTENT_TYPE, "application/json")], text).into_response(),
    }
}

/// A provider on a free port: its address and its switches.
async fn provider() -> (String, Shared) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let knobs = Arc::new(StdMutex::new(Knobs {
        mode: Mode::Verify,
        forms: Vec::new(),
        used: HashSet::new(),
    }));
    let app = axum::Router::new()
        // Where a followed redirect would land, and pass.
        .route(
            "/verify/passes",
            post(|| async { axum::Json(json!({"success": true})) }),
        )
        .route("/verify/{provider}", post(siteverify))
        .with_state(knobs.clone());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (base, knobs)
}

fn settings(provider: CaptchaProvider) -> Vec<(&'static str, &'static str)> {
    vec![
        ("CAPTCHA_PROVIDER", provider.as_str()),
        ("CAPTCHA_SITE_KEY", SITE_KEY),
        ("CAPTCHA_SECRET_KEY", SECRET_KEY),
    ]
}

/// A world on `t` with `provider` on, checked at the provider run here.
async fn world_on(
    t: TestDb,
    provider: CaptchaProvider,
    extra: &[(&'static str, &str)],
) -> (World, Shared) {
    let (base, knobs) = self::provider().await;
    let mut env: Vec<(&str, &str)> = settings(provider);
    env.extend_from_slice(extra);
    let url = format!("{base}/verify/{}", provider.as_str());
    (World::with_captcha(t, &env, &url).await, knobs)
}

async fn world(provider: CaptchaProvider) -> (World, Shared) {
    world_on(testkit::sqlite().await, provider, &[]).await
}

fn forms(knobs: &Shared) -> Vec<HashMap<String, String>> {
    knobs.lock().unwrap().forms.clone()
}

fn set(knobs: &Shared, mode: Mode) {
    knobs.lock().unwrap().mode = mode;
}

fn sign_up_body(email: &str, token: Option<&str>) -> Option<Value> {
    let mut body = json!({"name": "Bob", "email": email, "password": PASSWORD});
    if let Some(token) = token {
        body["captcha_token"] = json!(token);
    }
    Some(body)
}

async fn sign_up(world: &World, email: &str, token: Option<&str>) -> Answer {
    sign_up_from(world, "10.0.0.1", email, token).await
}

/// A sign-up from `ip`: an address gets five in the window.
async fn sign_up_from(world: &World, ip: &'static str, email: &str, token: Option<&str>) -> Answer {
    let mut client = world.client();
    client.ip = ip;
    client
        .call(
            Method::POST,
            "/api/v1/auth/sign-up",
            sign_up_body(email, token),
        )
        .await
}

async fn login(client: &mut Client, password: &str, token: Option<&str>) -> Answer {
    let mut body = json!({"email": "ada@example.com", "password": password});
    if let Some(token) = token {
        body["captcha_token"] = json!(token);
    }
    client
        .call(Method::POST, "/api/v1/auth/login", Some(body))
        .await
}

/// The `422` on `captcha_token` with `message`, shaped like every other
/// field error.
fn refused(answer: &Answer, message: &str) {
    let json = problem(answer, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(json["detail"], "Some fields need attention.");
    assert_eq!(json["errors"], json!({ "captcha_token": message }));
}

fn unavailable(answer: &Answer) {
    let json = problem(answer, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(json["detail"], UNAVAILABLE);
}

async fn has_account(world: &World, email: &str) -> bool {
    world
        .t
        .db
        .credentials_by_email(email)
        .await
        .unwrap()
        .is_some()
}

async fn events(world: &World) -> Vec<String> {
    let (events, _) = world.t.db.list_events(100, 0).await.unwrap();
    events.into_iter().map(|event| event.action).collect()
}

#[tokio::test]
async fn off_by_default_and_the_policy_is_unchanged() {
    let world = World::new().await;
    let mut client = world.client();
    let status = client.call(Method::GET, "/api/v1/auth/captcha", None).await;
    assert_eq!(status.status, StatusCode::OK);
    assert_eq!(status.json(), json!({"enabled": false}));
    for path in ["/", "/sign-up", "/api/v1/auth/captcha", "/healthz"] {
        let answer = client.call(Method::GET, path, None).await;
        assert_eq!(
            answer.header(header::CONTENT_SECURITY_POLICY),
            STRICT,
            "{path}"
        );
    }
    // A token nobody asked for is ignored.
    let answer = sign_up(&world, "bob@example.com", Some("anything")).await;
    assert_eq!(answer.status, StatusCode::CREATED);

    // Before setup there is nothing to say, and the same policy.
    let dir = tempfile::tempdir().unwrap();
    let app = App::setup(
        dir.path().into(),
        HashMap::new(),
        "s".into(),
        Runtime::system(),
    );
    let mut client = Client::new(router(app));
    let status = client.call(Method::GET, "/api/v1/auth/captcha", None).await;
    problem(&status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(status.header(header::CONTENT_SECURITY_POLICY), STRICT);
}

#[tokio::test]
async fn the_browser_learns_the_provider_and_site_key_never_the_secret() {
    for provider in CaptchaProvider::ALL {
        let (world, _) = world(provider).await;
        let status = world
            .client()
            .call(Method::GET, "/api/v1/auth/captcha", None)
            .await;
        assert_eq!(
            status.json(),
            json!({"enabled": true, "provider": provider.as_str(), "site_key": SITE_KEY})
        );
        assert_eq!(status.header(header::CACHE_CONTROL), "no-store");
        assert!(!String::from_utf8_lossy(&status.bytes).contains(SECRET_KEY));
    }
}

#[tokio::test]
async fn the_policy_opens_for_the_one_provider_only() {
    let policies = [
        (
            CaptchaProvider::Turnstile,
            "default-src 'self'; script-src 'self' https://challenges.cloudflare.com; \
             style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:; \
             connect-src 'self'; frame-src 'self' https://challenges.cloudflare.com; \
             frame-ancestors 'none'; base-uri 'self'; form-action 'self'; object-src 'none'",
        ),
        (
            CaptchaProvider::Hcaptcha,
            "default-src 'self'; script-src 'self' https://hcaptcha.com https://*.hcaptcha.com; \
             style-src 'self' 'unsafe-inline' https://hcaptcha.com https://*.hcaptcha.com; \
             img-src 'self' data:; font-src 'self' data:; \
             connect-src 'self' https://hcaptcha.com https://*.hcaptcha.com; \
             frame-src 'self' https://hcaptcha.com https://*.hcaptcha.com; \
             frame-ancestors 'none'; base-uri 'self'; form-action 'self'; object-src 'none'",
        ),
        (
            CaptchaProvider::Recaptcha,
            "default-src 'self'; \
             script-src 'self' https://www.google.com/recaptcha/ https://www.gstatic.com/recaptcha/; \
             style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:; \
             connect-src 'self' https://www.google.com/recaptcha/; \
             frame-src 'self' https://www.google.com/recaptcha/ https://recaptcha.google.com/recaptcha/; \
             frame-ancestors 'none'; base-uri 'self'; form-action 'self'; object-src 'none'",
        ),
    ];
    for (provider, policy) in policies {
        let (world, _) = world(provider).await;
        let mut client = world.client();
        for path in ["/", "/sign-up", "/api/v1/auth/captcha", "/healthz"] {
            let answer = client.call(Method::GET, path, None).await;
            assert_eq!(
                answer.header(header::CONTENT_SECURITY_POLICY),
                policy,
                "{path}"
            );
            // Nobody may frame us, with or without a CAPTCHA.
            assert_eq!(answer.header(header::X_FRAME_OPTIONS), "DENY");
        }
        assert!(!policy.contains("'unsafe-eval'"));
        assert!(!policy.contains("script-src 'self' 'unsafe-inline'"));
    }
}

#[tokio::test]
async fn sign_ups_need_a_good_token_from_each_provider() {
    for provider in CaptchaProvider::ALL {
        for t in testkit::all().await {
            let (world, knobs) = world_on(t, provider, &[]).await;
            let which = format!("{} on {}", provider.as_str(), world.engine());

            // Without a token, or with an empty one, the provider is not
            // even asked.
            for token in [None, Some(""), Some("  ")] {
                let answer = sign_up_from(&world, "10.0.0.2", "bob@example.com", token).await;
                refused(&answer, MISSING);
            }
            let too_long = "good".repeat(MAX_TOKEN / 4 + 1);
            let answer = sign_up_from(&world, "10.0.0.2", "bob@example.com", Some(&too_long)).await;
            refused(&answer, FAILED);
            assert_eq!(forms(&knobs), [], "{which}");

            let answer = sign_up(&world, "bob@example.com", Some("wrong")).await;
            refused(&answer, FAILED);
            let answer = sign_up(&world, "bob@example.com", Some("expired-1")).await;
            refused(&answer, USED);
            assert!(!has_account(&world, "bob@example.com").await, "{which}");

            let answer = sign_up(&world, "bob@example.com", Some(" good-1 ")).await;
            assert_eq!(answer.status, StatusCode::CREATED, "{which}");
            assert_eq!(answer.json()["user"]["email"], "bob@example.com");
            // The provider got the secret and the token, and not the
            // visitor's address.
            let sent = forms(&knobs);
            assert_eq!(sent.len(), 3, "{which}");
            assert_eq!(
                sent[2],
                HashMap::from([
                    ("secret".to_string(), SECRET_KEY.to_string()),
                    ("response".to_string(), "good-1".to_string()),
                ]),
                "{which}"
            );

            // A token works once.
            let answer = sign_up(&world, "eve@example.com", Some("good-1")).await;
            refused(&answer, USED);
            assert!(!has_account(&world, "eve@example.com").await, "{which}");
        }
    }
}

#[tokio::test]
async fn the_longest_token_is_still_asked_about() {
    let (world, knobs) = world(CaptchaProvider::Turnstile).await;
    let longest = "good".repeat(MAX_TOKEN / 4);
    assert_eq!(longest.len(), MAX_TOKEN);
    let answer = sign_up(&world, "bob@example.com", Some(&longest)).await;
    assert_eq!(answer.status, StatusCode::CREATED);
    assert_eq!(forms(&knobs)[0]["response"], longest);
}

#[tokio::test]
async fn other_fields_are_checked_before_the_provider_is_asked() {
    let (world, knobs) = world(CaptchaProvider::Hcaptcha).await;
    let answer = world
        .client()
        .call(
            Method::POST,
            "/api/v1/auth/sign-up",
            Some(json!({"name": "", "email": "nope", "password": "short", "captcha_token": "good-1"})),
        )
        .await;
    let errors = &problem(&answer, StatusCode::UNPROCESSABLE_ENTITY)["errors"];
    assert!(errors["password"].is_string(), "{errors}");
    assert!(errors["captcha_token"].is_null(), "{errors}");
    // The token was not spent on a form that could not pass.
    assert_eq!(forms(&knobs), []);
    let answer = sign_up(&world, "bob@example.com", Some("good-1")).await;
    assert_eq!(answer.status, StatusCode::CREATED);
}

#[tokio::test]
async fn the_visitors_address_goes_to_the_provider_only_when_asked() {
    let (world, knobs) = world_on(
        testkit::sqlite().await,
        CaptchaProvider::Recaptcha,
        &[("CAPTCHA_SEND_CLIENT_IP", "true")],
    )
    .await;
    let answer = sign_up(&world, "bob@example.com", Some("good-1")).await;
    assert_eq!(answer.status, StatusCode::CREATED);
    assert_eq!(
        forms(&knobs)[0],
        HashMap::from([
            ("secret".to_string(), SECRET_KEY.to_string()),
            ("response".to_string(), "good-1".to_string()),
            ("remoteip".to_string(), "10.0.0.1".to_string()),
        ])
    );
}

#[tokio::test]
async fn a_provider_in_trouble_closes_the_form() {
    let (world, knobs) = world(CaptchaProvider::Turnstile).await;
    let captcha = world
        .app
        .ready_state()
        .await
        .unwrap()
        .config
        .captcha
        .clone();
    let captcha = captcha.unwrap();
    let token = "good-tok";
    let no_verdict = "the answer is not a verdict";
    let troubles = [
        (
            Mode::Status,
            "the provider answered 500 Internal Server Error",
        ),
        (Mode::Huge, "length limit exceeded"),
        (
            Mode::Redirect,
            "the provider answered 307 Temporary Redirect",
        ),
        (Mode::Hang, "deadline has elapsed"),
        (Mode::Body("<html>busy</html>"), no_verdict),
        (Mode::Body(""), no_verdict),
        (Mode::Body("{}"), no_verdict),
        (Mode::Body("[true]"), no_verdict),
        (Mode::Body(r#"{"success": "true"}"#), no_verdict),
        (Mode::Body(r#"{"success": 1}"#), no_verdict),
        (
            Mode::Body(r#"{"success": true, "success": true}"#),
            no_verdict,
        ),
        (Mode::Body(r#"{"success": true} trailing"#), no_verdict),
        (
            Mode::Body(r#"{"success": false, "error-codes": "invalid-input-response"}"#),
            no_verdict,
        ),
        (
            Mode::Body(r#"{"success": true, "error-codes": [1]}"#),
            no_verdict,
        ),
        // Our own fault, or theirs: not the visitor's to fix. What a
        // provider echoes back stays out of the reason.
        (
            Mode::Body(r#"{"success": false, "error-codes": ["invalid-input-secret"]}"#),
            "it refused our request: invalid-input-secret",
        ),
        (
            Mode::Body(r#"{"success": false, "error-codes": ["s3cret-k1", "internal-error"]}"#),
            "it refused our request: internal-error",
        ),
    ];
    let count = troubles.len();
    for (n, (mode, reason)) in troubles.into_iter().enumerate() {
        set(&knobs, mode);
        // What the log line gets: never the token or the secret key.
        let refused = crate::captcha::ask(&world.app, &captcha, token, "10.0.0.1")
            .await
            .unwrap_err();
        assert_eq!(refused, Refused::Provider(reason.into()), "{n}");
        assert!(!reason.contains(token) && !reason.contains(SECRET_KEY));
        // What the visitor gets. Four addresses: each may try five times
        // in the window.
        let ip = ["10.0.1.1", "10.0.1.2", "10.0.1.3", "10.0.1.4"][n / 5];
        let answer = sign_up_from(&world, ip, "bob@example.com", Some(token)).await;
        unavailable(&answer);
    }
    assert_eq!(forms(&knobs).len(), 2 * count);
    assert!(!has_account(&world, "bob@example.com").await);

    // Back in order, the same form passes.
    set(&knobs, Mode::Verify);
    let answer = sign_up_from(&world, "10.0.1.9", "bob@example.com", Some(token)).await;
    assert_eq!(answer.status, StatusCode::CREATED);
}

#[tokio::test]
async fn a_provider_that_cannot_be_reached_closes_the_form() {
    // A port nothing listens on, and an address that is none.
    let closed = {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        format!("http://{}/siteverify", listener.local_addr().unwrap())
    };
    for url in [closed.as_str(), "not an address"] {
        let env = settings(CaptchaProvider::Hcaptcha);
        let world = World::with_captcha(testkit::sqlite().await, &env, url).await;
        let answer = sign_up(&world, "bob@example.com", Some("good-1")).await;
        unavailable(&answer);
        assert!(!has_account(&world, "bob@example.com").await);
        let captcha = world
            .app
            .ready_state()
            .await
            .unwrap()
            .config
            .captcha
            .clone();
        let refused = crate::captcha::ask(&world.app, &captcha.unwrap(), "good-1", "10.0.0.1")
            .await
            .unwrap_err();
        let Refused::Provider(reason) = refused else {
            panic!("{refused:?}");
        };
        assert!(
            !reason.contains("good-1") && !reason.contains(SECRET_KEY),
            "{reason}"
        );
    }
}

#[test]
fn verdicts_are_read_strictly() {
    let verdict = |text: &str| crate::captcha::parse_verdict(text.as_bytes());
    assert_eq!(
        verdict(r#"{"success": true}"#),
        Some(Verdict {
            success: true,
            error_codes: vec![]
        })
    );
    assert_eq!(
        verdict(
            r#" {"hostname": "a", "error-codes": ["x", "y"], "success": false, "score": 0.9} "#
        ),
        Some(Verdict {
            success: false,
            error_codes: vec!["x".into(), "y".into()]
        })
    );
    for bad in [
        "",
        "true",
        "null",
        "{}",
        "[true]",
        r#" [true, ["x"]]"#,
        r#"{"success": true, "success": true}"#,
        r#"{"success": null}"#,
        r#"{"success": "true"}"#,
        r#"{"Success": true}"#,
        r#"{"success": true, "error-codes": null}"#,
        r#"{"success": true, "error-codes": {}}"#,
        r#"{"success": true}{"success": true}"#,
        r#"{"success": true"#,
    ] {
        assert_eq!(verdict(bad), None, "{bad}");
    }
    assert_eq!(crate::captcha::parse_verdict(&[0xff, 0xfe]), None);
}

#[test]
fn refusals_are_told_apart_by_their_codes() {
    let refusal = |codes: &[&str]| {
        let codes: Vec<String> = codes.iter().map(|code| code.to_string()).collect();
        crate::captcha::refusal(&codes)
    };
    // The visitor can try again.
    for code in [
        "invalid-input-response",
        "missing-input-response",
        "a-code-nobody-documents",
    ] {
        assert_eq!(refusal(&[code]), Some(FAILED), "{code}");
    }
    assert_eq!(refusal(&[]), Some(FAILED));
    for code in [
        "timeout-or-duplicate",
        "expired-input-response",
        "already-seen-response",
        "invalid-or-already-seen-response",
    ] {
        assert_eq!(refusal(&[code]), Some(USED), "{code}");
        assert_eq!(refusal(&["invalid-input-response", code]), Some(USED));
    }
    // The visitor cannot.
    for code in [
        "missing-input-secret",
        "invalid-input-secret",
        "invalid-parsed-secret",
        "sitekey-secret-mismatch",
        "bad-request",
        "internal-error",
    ] {
        assert_eq!(refusal(&[code]), None, "{code}");
        assert_eq!(refusal(&["timeout-or-duplicate", code]), None, "{code}");
    }
}

#[test]
fn only_codes_reach_the_log() {
    let shown = |codes: &[&str]| {
        let codes: Vec<String> = codes.iter().map(|code| code.to_string()).collect();
        crate::captcha::shown(&codes)
    };
    assert_eq!(shown(&[]), "");
    assert_eq!(
        shown(&["internal-error", "bad-request", "internal-error"]),
        "bad-request,internal-error"
    );
    // Nothing else, whatever it looks like: it could be an echo of what
    // we sent.
    assert_eq!(
        shown(&[
            "invalid-input-response",
            "s3cret-k1",
            "invalid-input-secret",
            "Invalid-Input-Secret",
            "",
        ]),
        "invalid-input-secret"
    );
}

#[tokio::test]
async fn sign_ins_are_challenged_only_after_failures() {
    let (world, knobs) = world(CaptchaProvider::Turnstile).await;
    world.user("ada@example.com", Role::Member).await;
    let mut client = world.client();

    // A sign-in is not slowed: no token, no call to the provider. Two
    // failures change nothing yet.
    assert_eq!(
        login(&mut client, PASSWORD, None).await.status,
        StatusCode::OK
    );
    for _ in 0..2 {
        problem(
            &login(&mut client, "wrong password", None).await,
            StatusCode::UNAUTHORIZED,
        );
    }
    assert_eq!(
        login(&mut client, PASSWORD, None).await.status,
        StatusCode::OK
    );
    assert_eq!(forms(&knobs), []);

    // The third failure of this address in the window: from now on it
    // needs a token, before the password is even looked at.
    problem(
        &login(&mut client, "wrong password", None).await,
        StatusCode::UNAUTHORIZED,
    );
    let before = events(&world).await;
    refused(&login(&mut client, PASSWORD, None).await, MISSING);
    assert_eq!(forms(&knobs), []);
    refused(&login(&mut client, PASSWORD, Some("wrong")).await, FAILED);
    refused(
        &login(&mut client, "wrong password", Some("expired-1")).await,
        USED,
    );
    assert_eq!(events(&world).await, before);
    assert_eq!(forms(&knobs).len(), 2);

    // A good token lets the password be checked, wrong or right.
    let answer = login(&mut client, "wrong password", Some("good-1")).await;
    assert_eq!(
        problem(&answer, StatusCode::UNAUTHORIZED)["detail"],
        "Wrong email or password."
    );
    refused(&login(&mut client, PASSWORD, Some("good-1")).await, USED);
    let answer = login(&mut client, PASSWORD, Some("good-2")).await;
    assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json());
    assert_eq!(answer.json()["user"]["email"], "ada@example.com");

    // The address stays challenged; the account, signed in since, is not
    // challenged from elsewhere.
    refused(&login(&mut client, PASSWORD, None).await, MISSING);
    let mut elsewhere = world.client();
    elsewhere.ip = "10.0.0.2";
    assert_eq!(
        login(&mut elsewhere, PASSWORD, None).await.status,
        StatusCode::OK
    );

    // Three failures on the account challenge it from every address.
    for _ in 0..3 {
        problem(
            &login(&mut elsewhere, "wrong password", None).await,
            StatusCode::UNAUTHORIZED,
        );
    }
    let mut third = world.client();
    third.ip = "10.0.0.3";
    refused(&login(&mut third, PASSWORD, None).await, MISSING);
    assert_eq!(
        login(&mut third, PASSWORD, Some("good-3")).await.status,
        StatusCode::OK
    );

    // The window passes, and with it the challenge.
    world.clock.advance(limiter::WINDOW);
    assert_eq!(
        login(&mut client, PASSWORD, None).await.status,
        StatusCode::OK
    );
}

#[tokio::test]
async fn failed_challenges_count_against_the_address() {
    let (world, knobs) = world(CaptchaProvider::Recaptcha).await;
    world.user("ada@example.com", Role::Member).await;
    let mut client = world.client();
    for _ in 0..3 {
        problem(
            &login(&mut client, "wrong password", None).await,
            StatusCode::UNAUTHORIZED,
        );
    }
    // Twenty failures per address in the window, challenges included:
    // then nothing is asked of the provider any more.
    for _ in 0..17 {
        refused(&login(&mut client, PASSWORD, Some("wrong")).await, FAILED);
    }
    let answer = login(&mut client, PASSWORD, Some("good-1")).await;
    problem(&answer, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(forms(&knobs).len(), 17);
}

#[tokio::test]
async fn sign_ins_without_a_captcha_are_never_challenged() {
    let world = World::new().await;
    world.user("ada@example.com", Role::Member).await;
    let mut client = world.client();
    for _ in 0..4 {
        problem(
            &login(&mut client, "wrong password", None).await,
            StatusCode::UNAUTHORIZED,
        );
    }
    let mut elsewhere = world.client();
    elsewhere.ip = "10.0.0.2";
    assert_eq!(
        login(&mut elsewhere, PASSWORD, None).await.status,
        StatusCode::OK
    );
}

async fn forgot(client: &mut Client, email: &str, token: Option<&str>) -> Answer {
    let mut body = json!({ "email": email });
    if let Some(token) = token {
        body["captcha_token"] = json!(token);
    }
    client
        .call(Method::POST, "/api/v1/auth/password/forgot", Some(body))
        .await
}

#[tokio::test]
async fn reset_requests_need_a_token_and_tell_nothing() {
    let (smtp, mut received) = smtp_server().await;
    let (world, knobs) = world_on(
        testkit::sqlite().await,
        CaptchaProvider::Hcaptcha,
        &[
            ("SMTP_URL", &smtp),
            ("SMTP_FROM", "App <no-reply@example.com>"),
        ],
    )
    .await;
    world.user("ada@example.com", Role::Member).await;
    let mut client = world.client();

    // The same refusal for an email with an account and one without, and
    // no email either way.
    for email in ["ada@example.com", "nobody@example.com"] {
        refused(&forgot(&mut client, email, None).await, MISSING);
        refused(&forgot(&mut client, email, Some("wrong")).await, FAILED);
    }
    set(&knobs, Mode::Status);
    unavailable(&forgot(&mut client, "ada@example.com", Some("good-0")).await);
    set(&knobs, Mode::Verify);

    // With a good token: the same `202` for both, and one email.
    let unknown = forgot(&mut client, "nobody@example.com", Some("good-1")).await;
    assert_eq!(unknown.status, StatusCode::ACCEPTED);
    assert!(unknown.bytes.is_empty());
    let known = forgot(&mut client, "ada@example.com", Some("good-2")).await;
    assert_eq!(known.status, StatusCode::ACCEPTED);
    assert!(known.bytes.is_empty());
    let mail = next_mail(&mut received).await;
    assert!(mail.contains("To: ada@example.com"), "{mail}");
    assert!(received.try_recv().is_err());

    // The refused requests did not use up the three an email gets in the
    // window: two more pass, the next is too many from any address.
    for token in ["good-3", "good-4"] {
        let answer = forgot(&mut client, "ada@example.com", Some(token)).await;
        assert_eq!(answer.status, StatusCode::ACCEPTED);
        next_mail(&mut received).await;
    }
    let mut elsewhere = world.client();
    elsewhere.ip = "10.0.0.2";
    let answer = forgot(&mut elsewhere, "ada@example.com", Some("good-5")).await;
    problem(&answer, StatusCode::TOO_MANY_REQUESTS);
    // They did count against the address, which gets ten in the window:
    // this is its tenth, the next is too many.
    let answer = forgot(&mut client, "cy@example.com", Some("good-6")).await;
    assert_eq!(answer.status, StatusCode::ACCEPTED);
    let answer = forgot(&mut client, "cy@example.com", Some("good-7")).await;
    problem(&answer, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn invited_sign_ups_are_challenged_and_signed_in_members_are_not() {
    let (smtp, mut received) = smtp_server().await;
    let (world, knobs) = world_on(
        testkit::sqlite().await,
        CaptchaProvider::Turnstile,
        &[
            ("SMTP_URL", &smtp),
            ("SMTP_FROM", "App <no-reply@example.com>"),
        ],
    )
    .await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let (mut cy, _) = world.signed_in("cy@example.com", Role::Member).await;
    let created = ada
        .call(
            Method::POST,
            "/api/v1/organizations",
            Some(json!({"name": "Acme"})),
        )
        .await;
    let org = created.json()["id"].as_i64().unwrap();
    let mut invite = async |email: &str| {
        let answer = ada
            .call(
                Method::POST,
                &format!("/api/v1/organizations/{org}/invitations"),
                Some(json!({"email": email, "role": "member"})),
            )
            .await;
        assert_eq!(answer.status, StatusCode::CREATED, "{:?}", answer.json());
        token_in(&next_mail(&mut received).await, "/invite")
    };

    // An invitation does not stand in for the challenge at sign-up.
    let invitation = invite("bob@example.com").await;
    let mut body = sign_up_body("bob@example.com", None).unwrap();
    body["invitation"] = json!(invitation);
    let answer = world
        .client()
        .call(Method::POST, "/api/v1/auth/sign-up", Some(body.clone()))
        .await;
    refused(&answer, MISSING);
    body["captcha_token"] = json!("good-1");
    let mut bob = world.client();
    let answer = bob
        .call(Method::POST, "/api/v1/auth/sign-up", Some(body))
        .await;
    assert_eq!(answer.status, StatusCode::CREATED, "{:?}", answer.json());
    let mine = bob
        .call(Method::GET, &format!("/api/v1/organizations/{org}"), None)
        .await;
    assert_eq!(mine.json()["role"], "member");
    assert_eq!(forms(&knobs).len(), 1);

    // A member who is signed in looks an invitation up and accepts it
    // with no challenge: the session and the emailed token are the proof.
    let invitation = invite("cy@example.com").await;
    for path in ["/api/v1/invitations/lookup", "/api/v1/invitations/accept"] {
        let answer = cy
            .call(Method::POST, path, Some(json!({ "token": invitation })))
            .await;
        assert_eq!(answer.status, StatusCode::OK, "{path}: {:?}", answer.json());
    }
    assert_eq!(forms(&knobs).len(), 1);
}

#[tokio::test]
async fn api_tokens_and_redirects_are_never_challenged() {
    let (world, knobs) = world(CaptchaProvider::Hcaptcha).await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    // An address with failed sign-ins behind it, to be sure.
    let mut stranger = world.client();
    for _ in 0..3 {
        problem(
            &login(&mut stranger, "wrong password", None).await,
            StatusCode::UNAUTHORIZED,
        );
    }
    let token = ada
        .call(
            Method::POST,
            "/api/v1/me/tokens",
            Some(json!({"name": "script"})),
        )
        .await;
    assert_eq!(token.status, StatusCode::CREATED, "{:?}", token.json());
    let bearer = format!("Bearer {}", token.json()["token"].as_str().unwrap());
    let workspaces = stranger
        .call_with(
            Method::GET,
            "/api/v1/workspaces",
            None,
            &[("authorization", &bearer)],
        )
        .await;
    assert_eq!(workspaces.status, StatusCode::OK);
    let workspace = workspaces.json()["items"][0]["id"].as_i64().unwrap();
    let link = stranger
        .call_with(
            Method::POST,
            &format!("/api/v1/workspaces/{workspace}/links"),
            Some(json!({"target_url": "https://example.com/a", "slug": "launch"})),
            &[("authorization", &bearer)],
        )
        .await;
    assert_eq!(link.status, StatusCode::CREATED, "{:?}", link.json());
    let redirect = stranger.call(Method::GET, "/launch", None).await;
    assert!(redirect.status.is_redirection(), "{}", redirect.status);
    assert_eq!(redirect.header(header::LOCATION), "https://example.com/a");
    assert_eq!(forms(&knobs), []);
}
