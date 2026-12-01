// SPDX-License-Identifier: AGPL-3.0-or-later

//! Single sign-on against a small OpenID Connect provider run here.

use std::sync::Mutex as StdMutex;
use std::time::Duration;

use axum::extract::State as AxState;
use axum::response::IntoResponse;
use axum::routing::{get, post};

use super::*;

/// How the provider's token endpoint answers.
#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Ok,
    Status,
    BadJson,
    Huge,
    Hang,
    NoToken,
}

struct Knobs {
    base: String,
    discovery: Option<Value>,
    mode: Mode,
    claims: Value,
    nonce: String,
    challenge: String,
}

type Shared = Arc<StdMutex<Knobs>>;

async fn discovery(AxState(knobs): AxState<Shared>) -> axum::response::Response {
    let knobs = knobs.lock().unwrap();
    match &knobs.discovery {
        Some(document) => axum::Json(document.clone()).into_response(),
        None => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
    }
}

async fn token(AxState(knobs): AxState<Shared>, body: String) -> axum::response::Response {
    let form: HashMap<String, String> = serde_urlencoded::from_str(&body).unwrap();
    let (mode, claims) = {
        let knobs = knobs.lock().unwrap();
        // PKCE: the verifier must match the challenge sent at the start.
        let verifier = form.get("code_verifier").cloned().unwrap_or_default();
        if hywarp_auth::pkce_challenge(&verifier) != knobs.challenge
            || form.get("client_secret").map(String::as_str) != Some("s3cret")
        {
            return StatusCode::BAD_REQUEST.into_response();
        }
        let mut claims = json!({
            "iss": knobs.base,
            "aud": "app",
            "exp": START + 600,
            "nonce": knobs.nonce,
            "email": "Ada@Example.com",
            "email_verified": true,
            "name": "Ada Lovelace",
        });
        for (key, value) in knobs.claims.as_object().unwrap() {
            claims[key] = value.clone();
        }
        (knobs.mode, claims)
    };
    let payload = data_encoding::BASE64URL_NOPAD.encode(claims.to_string().as_bytes());
    match mode {
        Mode::Ok => axum::Json(json!({"id_token": format!("h.{payload}.s")})).into_response(),
        Mode::Status => StatusCode::INTERNAL_SERVER_ERROR.into_response(),
        Mode::BadJson => "not json".into_response(),
        Mode::Huge => "x".repeat(2 << 20).into_response(),
        Mode::NoToken => axum::Json(json!({"access_token": "a"})).into_response(),
        Mode::Hang => {
            tokio::time::sleep(Duration::from_secs(30)).await;
            StatusCode::OK.into_response()
        }
    }
}

/// A provider on a free port, and its switches.
async fn provider() -> (String, Shared) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let knobs = Arc::new(StdMutex::new(Knobs {
        base: base.clone(),
        discovery: Some(json!({
            "issuer": base,
            "authorization_endpoint": format!("{base}/authorize"),
            "token_endpoint": format!("{base}/token"),
        })),
        mode: Mode::Ok,
        claims: json!({}),
        nonce: String::new(),
        challenge: String::new(),
    }));
    let app = axum::Router::new()
        .route("/.well-known/openid-configuration", get(discovery))
        .route("/token", post(token))
        .with_state(knobs.clone());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (base, knobs)
}

async fn sso_world(base: &str, create: &str) -> World {
    World::with_env(&[
        ("OIDC_ISSUER", base),
        ("OIDC_CLIENT_ID", "app"),
        ("OIDC_CLIENT_SECRET", "s3cret"),
        ("OIDC_NAME", "Company login"),
        ("OIDC_CREATE_USERS", create),
    ])
    .await
}

/// Starts a sign-in; answers the state, and tells the provider the nonce
/// and challenge it must expect.
async fn start(client: &mut Client, knobs: &Shared) -> String {
    start_to(client, knobs, "/users").await
}

/// [`start`], to land on `redirect` afterwards.
async fn start_to(client: &mut Client, knobs: &Shared, redirect: &str) -> String {
    let path = format!("/api/v1/auth/sso/start?redirect={redirect}");
    let answer = client.call(Method::GET, &path, None).await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{:?}", answer.json());
    let location = answer.header(header::LOCATION).to_string();
    let (_, query) = location.split_once('?').unwrap();
    let params: HashMap<String, String> = serde_urlencoded::from_str(query).unwrap();
    assert_eq!(params["client_id"], "app");
    assert_eq!(params["code_challenge_method"], "S256");
    assert!(params["redirect_uri"].ends_with("/api/v1/auth/sso/callback"));
    let mut knobs = knobs.lock().unwrap();
    knobs.nonce = params["nonce"].clone();
    knobs.challenge = params["code_challenge"].clone();
    params["state"].clone()
}

async fn back(client: &mut Client, query: &str) -> String {
    let answer = client
        .call(
            Method::GET,
            &format!("/api/v1/auth/sso/callback?{query}"),
            None,
        )
        .await;
    assert_eq!(answer.status, StatusCode::SEE_OTHER, "{:?}", answer.json());
    answer.header(header::LOCATION).to_string()
}

/// A whole sign-in with the provider set as `setup` leaves it.
async fn sign_in(
    world: &World,
    knobs: &Shared,
    setup: impl FnOnce(&mut Knobs),
) -> (Client, String) {
    let mut client = world.client();
    let state = start(&mut client, knobs).await;
    setup(&mut knobs.lock().unwrap());
    let location = back(&mut client, &format!("code=c&state={state}")).await;
    (client, location)
}

#[tokio::test]
async fn existing_accounts_sign_in() {
    let (base, knobs) = provider().await;
    let world = sso_world(&base, "false").await;
    let status = world
        .client()
        .call(Method::GET, "/api/v1/auth/sso", None)
        .await;
    assert_eq!(
        status.json(),
        json!({"enabled": true, "name": "Company login"})
    );
    let ada = world.user("ada@example.com", Role::Member).await;
    let (mut client, location) = sign_in(&world, &knobs, |_| ()).await;
    assert_eq!(location, "/users");
    let session = client.call(Method::GET, "/api/v1/auth/session", None).await;
    assert_eq!(session.json()["user"]["id"], ada.id);
    // A state is used once.
    let state = start(&mut world.client(), &knobs).await;
    let mut other = world.client();
    back(&mut other, &format!("code=c&state={state}")).await;
    assert_eq!(
        back(&mut other, &format!("code=c&state={state}")).await,
        "/sign-in?sso_error=expired"
    );
}

#[tokio::test]
async fn accounts_are_found_or_made() {
    let (base, knobs) = provider().await;
    let world = sso_world(&base, "false").await;
    let (_, location) = sign_in(&world, &knobs, |_| ()).await;
    assert_eq!(location, "/sign-in?sso_error=no_account");
    let disabled = world.user("ada@example.com", Role::Member).await;
    let patch = hywarp_db::UserPatch {
        disabled: Some(true),
        ..hywarp_db::UserPatch::default()
    };
    let change = hywarp_db::Change {
        at: START,
        by: None,
    };
    world
        .t
        .db
        .update_user(disabled.id, &patch, &change)
        .await
        .unwrap();
    let (_, location) = sign_in(&world, &knobs, |_| ()).await;
    assert_eq!(location, "/sign-in?sso_error=disabled");

    // With OIDC_CREATE_USERS, a first sign-in makes a member.
    let (base, knobs) = provider().await;
    let world = sso_world(&base, "true").await;
    let (mut client, location) = sign_in(&world, &knobs, |_| ()).await;
    assert_eq!(location, "/users");
    let me = client.call(Method::GET, "/api/v1/auth/session", None).await;
    assert_eq!(me.json()["user"]["name"], "Ada Lovelace");
    assert_eq!(me.json()["user"]["role"], "member");
    // No name: the email stands in.
    let (_, location) = sign_in(&world, &knobs, |k| {
        k.claims = json!({"email": "bob@example.com", "name": " "});
    })
    .await;
    assert_eq!(location, "/users");
}

#[tokio::test]
async fn two_factor_users_still_enter_a_code() {
    let (base, knobs) = provider().await;
    let world = sso_world(&base, "false").await;
    let ada = world.user("ada@example.com", Role::Member).await;
    let change = hywarp_db::Change {
        at: START,
        by: None,
    };
    world
        .t
        .db
        .set_totp(ada.id, Some("JBSWY3DPEHPK3PXP"), true, &change)
        .await
        .unwrap();
    let (mut client, location) = sign_in(&world, &knobs, |_| ()).await;
    assert_eq!(location, "/otp?redirect=%2Fusers");
    let session = client.call(Method::GET, "/api/v1/auth/session", None).await;
    problem(&session, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn tokens_that_are_not_for_this_sign_in() {
    let (base, knobs) = provider().await;
    let world = sso_world(&base, "true").await;
    let other_nonce = |k: &mut Knobs| k.nonce = "other".into();
    for setup in [
        Box::new(|k: &mut Knobs| k.claims = json!({"iss": "https://elsewhere"}))
            as Box<dyn FnOnce(&mut Knobs)>,
        Box::new(|k: &mut Knobs| k.claims = json!({"aud": ["someone-else"]})),
        Box::new(|k: &mut Knobs| k.claims = json!({"exp": START})),
        Box::new(other_nonce),
        Box::new(|k: &mut Knobs| k.mode = Mode::Status),
        Box::new(|k: &mut Knobs| k.mode = Mode::BadJson),
        Box::new(|k: &mut Knobs| k.mode = Mode::Huge),
        Box::new(|k: &mut Knobs| k.mode = Mode::NoToken),
        Box::new(|k: &mut Knobs| k.challenge = "wrong".into()),
    ] {
        let (_, location) = sign_in(&world, &knobs, |k| {
            setup(k);
        })
        .await;
        assert_eq!(location, "/sign-in?sso_error=failed");
        let mut k = knobs.lock().unwrap();
        k.mode = Mode::Ok;
        k.claims = json!({});
    }
    // An audience list naming us, and a verified email given as a string.
    let (_, location) = sign_in(&world, &knobs, |k| {
        k.claims = json!({"aud": ["x", "app"], "email_verified": "true"});
    })
    .await;
    assert_eq!(location, "/users");
    let (_, location) = sign_in(&world, &knobs, |k| {
        k.claims = json!({"email_verified": false})
    })
    .await;
    assert_eq!(location, "/sign-in?sso_error=unverified");
    let (_, location) = sign_in(&world, &knobs, |k| {
        k.claims = json!({"email": null});
    })
    .await;
    assert_eq!(location, "/sign-in?sso_error=unverified");
}

#[tokio::test]
async fn coming_back_wrong() {
    let (base, knobs) = provider().await;
    let world = sso_world(&base, "true").await;
    let mut client = world.client();
    // Sign-ins started and never finished are swept as new ones start.
    start(&mut client, &knobs).await;
    start(&mut client, &knobs).await;
    assert_eq!(
        back(&mut client, "error=access_denied").await,
        "/sign-in?sso_error=cancelled"
    );
    assert_eq!(
        back(&mut client, "code=c").await,
        "/sign-in?sso_error=expired"
    );
    assert_eq!(
        back(&mut client, "code=c&state=unknown").await,
        "/sign-in?sso_error=expired"
    );
    let state = start(&mut client, &knobs).await;
    assert_eq!(
        back(&mut client, &format!("state={state}")).await,
        "/sign-in?sso_error=failed"
    );
    // Too long at the provider.
    let state = start(&mut client, &knobs).await;
    world.clock.advance(601);
    assert_eq!(
        back(&mut client, &format!("code=c&state={state}")).await,
        "/sign-in?sso_error=expired"
    );
}

#[tokio::test]
async fn a_target_off_the_site_is_replaced_by_home() {
    let (base, knobs) = provider().await;
    let world = sso_world(&base, "true").await;
    for (redirect, lands_on) in [
        ("//evil.example", "/dashboard"),
        ("https://evil.example/", "/dashboard"),
        ("%2F%5Cevil.example", "/dashboard"),
        ("evil.example", "/dashboard"),
        ("", "/dashboard"),
        ("/links%3Fpage%3D2", "/links?page=2"),
    ] {
        let mut client = world.client();
        let state = start_to(&mut client, &knobs, redirect).await;
        let location = back(&mut client, &format!("code=c&state={state}")).await;
        assert_eq!(location, lands_on, "{redirect}");
    }
}

#[tokio::test]
async fn unfinished_sign_ins_are_swept_when_their_time_is_up() {
    let (base, knobs) = provider().await;
    let world = sso_world(&base, "true").await;
    let mut client = world.client();
    let first = start(&mut client, &knobs).await;
    world.clock.advance(1);
    start(&mut client, &knobs).await;
    let waiting = async || {
        world
            .t
            .db
            .text_for_tests("SELECT CAST(COUNT(*) AS TEXT) FROM sso_pending")
            .await
    };
    assert_eq!(waiting().await.as_deref(), Some("2"));
    // The database keeps the state's hash, never the state.
    let oldest = world
        .t
        .db
        .text_for_tests("SELECT state_hash FROM sso_pending ORDER BY expires_at LIMIT 1")
        .await;
    assert_eq!(oldest, Some(hywarp_auth::token_hash(&first)));
    // Ten minutes after the first began, the sweep removes it; the second
    // has a second left.
    world.clock.advance(599);
    let third = start(&mut client, &knobs).await;
    assert_eq!(world.app.sweep().await.unwrap(), 1);
    assert_eq!(waiting().await.as_deref(), Some("2"));
    // In its last second a sign-in still goes through; at ten minutes it
    // is refused, swept or not.
    world.clock.advance(599);
    knobs.lock().unwrap().claims = json!({"exp": START + 3600});
    assert_eq!(
        back(&mut client, &format!("code=c&state={third}")).await,
        "/users"
    );
    let fourth = start(&mut client, &knobs).await;
    world.clock.advance(600);
    assert_eq!(
        back(&mut client, &format!("code=c&state={fourth}")).await,
        "/sign-in?sso_error=expired"
    );
}

#[tokio::test]
async fn a_failed_sign_in_is_logged_with_its_reason() {
    let (base, knobs) = provider().await;
    let world = sso_world(&base, "true").await;
    capture_logs();
    let (_, location) = sign_in(&world, &knobs, |k| k.mode = Mode::BadJson).await;
    assert_eq!(location, "/sign-in?sso_error=failed");
    let lines = logged();
    let reason = "message=single sign-on failed;err=expected ";
    assert!(lines.iter().any(|l| l.starts_with(reason)), "{lines:?}");
}

#[tokio::test]
async fn providers_that_misbehave() {
    let (base, knobs) = provider().await;
    let world = sso_world(&base, "true").await;
    let mut client = world.client();
    for document in [
        None,
        Some(
            json!({"issuer": "https://elsewhere", "authorization_endpoint": "x", "token_endpoint": "y"}),
        ),
        Some(
            json!({"issuer": base, "authorization_endpoint": "https://a", "token_endpoint": "https://t"}),
        ),
        // Each part alone is enough to refuse the document: the issuer,
        // and the scheme of either endpoint.
        Some(json!({
            "issuer": "https://elsewhere",
            "authorization_endpoint": format!("{base}/authorize"),
            "token_endpoint": format!("{base}/token"),
        })),
        Some(json!({
            "issuer": base,
            "authorization_endpoint": "https://a",
            "token_endpoint": format!("{base}/token"),
        })),
        Some(json!({
            "issuer": base,
            "authorization_endpoint": format!("{base}/authorize"),
            "token_endpoint": "https://t",
        })),
    ] {
        knobs.lock().unwrap().discovery = document;
        let answer = client
            .call(Method::GET, "/api/v1/auth/sso/start", None)
            .await;
        problem(&answer, StatusCode::BAD_GATEWAY);
    }
    // A token endpoint nobody listens on, then one that is not a URI.
    let dead = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let dead_url = format!("http://{}/token", dead.local_addr().unwrap());
    drop(dead);
    for token_endpoint in [dead_url, "http://a b/token".to_string()] {
        knobs.lock().unwrap().discovery = Some(json!({
            "issuer": base,
            "authorization_endpoint": format!("{base}/authorize"),
            "token_endpoint": token_endpoint,
        }));
        let (_, location) = sign_in(&world, &knobs, |_| ()).await;
        assert_eq!(location, "/sign-in?sso_error=failed");
    }
}

#[tokio::test]
async fn a_provider_that_never_answers() {
    let (base, knobs) = provider().await;
    let world = sso_world(&base, "true").await;
    let (_, location) = sign_in(&world, &knobs, |k| k.mode = Mode::Hang).await;
    assert_eq!(location, "/sign-in?sso_error=failed");
}

#[tokio::test]
async fn off_and_before_setup() {
    let world = World::new().await;
    let mut client = world.client();
    let status = client.call(Method::GET, "/api/v1/auth/sso", None).await;
    assert_eq!(status.json(), json!({"enabled": false}));
    for path in ["/api/v1/auth/sso/start", "/api/v1/auth/sso/callback"] {
        problem(
            &client.call(Method::GET, path, None).await,
            StatusCode::NOT_FOUND,
        );
    }
    let dir = tempfile::tempdir().unwrap();
    let app = App::setup(
        dir.path().into(),
        HashMap::new(),
        "s".into(),
        Runtime::system(),
    );
    let mut setup = Client::new(router(app));
    for path in [
        "/api/v1/auth/sso",
        "/api/v1/auth/sso/start",
        "/api/v1/auth/sso/callback",
    ] {
        problem(
            &setup.call(Method::GET, path, None).await,
            StatusCode::SERVICE_UNAVAILABLE,
        );
    }
    // An issuer that is not a URI.
    let world = World::with_env(&[
        ("OIDC_ISSUER", "http://127.0.0.1:1/ bad"),
        ("OIDC_CLIENT_ID", "app"),
        ("OIDC_CLIENT_SECRET", "s3cret"),
    ])
    .await;
    let answer = world
        .client()
        .call(Method::GET, "/api/v1/auth/sso/start", None)
        .await;
    problem(&answer, StatusCode::BAD_GATEWAY);
}

#[tokio::test]
async fn database_failures_during_sign_in() {
    let trigger = |event: &str| -> &'static str {
        format!("CREATE TRIGGER f {event} BEGIN SELECT RAISE(ABORT, 'fault'); END").leak()
    };
    for (create, fault) in [
        ("false", "UPDATE users SET created_at = 'poison'"),
        ("true", trigger("BEFORE INSERT ON users")),
        ("false", trigger("BEFORE INSERT ON sessions")),
        ("false", trigger("BEFORE UPDATE OF last_login_at ON users")),
        (
            "false",
            trigger("BEFORE UPDATE OF email_verified_at ON users"),
        ),
    ] {
        let (base, knobs) = provider().await;
        let world = sso_world(&base, create).await;
        if create == "false" {
            let ada = world.user("ada@example.com", Role::Member).await;
            // Unconfirmed, so confirming it has work to do.
            let sql: &'static str = format!(
                "UPDATE users SET email_verified_at = NULL WHERE id = {}",
                ada.id
            )
            .leak();
            world.t.db.execute_raw_for_tests(sql).await;
        }
        world.t.db.execute_raw_for_tests(fault).await;
        let (_, location) = sign_in(&world, &knobs, |_| ()).await;
        assert_eq!(location, "/sign-in?sso_error=failed", "{fault}");
    }
}

/// A sign-in started on one server finishes on another, once
/// (docs/adr/0024-several-instances.md).
#[tokio::test]
async fn a_sign_in_started_on_one_server_finishes_on_another() {
    let (base, knobs) = provider().await;
    let env = [
        ("OIDC_ISSUER", base.as_str()),
        ("OIDC_CLIENT_ID", "app"),
        ("OIDC_CLIENT_SECRET", "s3cret"),
        ("OIDC_CREATE_USERS", "false"),
    ];
    for world in World::every_engine(&env).await {
        world.user("ada@example.com", Role::Member).await;
        knobs.lock().unwrap().claims = json!({
            "email": "ada@example.com", "email_verified": true, "exp": START + 3600
        });
        let mut client = world.client();
        let state = start(&mut client, &knobs).await;
        client.router = router(world.twin().await);
        let query = format!("code=c&state={state}");
        assert_eq!(
            back(&mut client, &query).await,
            "/users",
            "{}",
            world.engine()
        );
        let session = client.call(Method::GET, "/api/v1/auth/session", None).await;
        assert_eq!(session.status, StatusCode::OK);
        // Neither server takes the state again.
        assert_eq!(
            back(&mut client, &query).await,
            "/sign-in?sso_error=expired"
        );
        client.router = router(world.app.clone());
        assert_eq!(
            back(&mut client, &query).await,
            "/sign-in?sso_error=expired"
        );
    }
}

/// A sign-in that cannot be kept, or looked up, is a `500`.
#[tokio::test]
async fn a_database_that_cannot_keep_sign_ins() {
    let (base, knobs) = provider().await;
    let world = sso_world(&base, "true").await;
    let mut client = world.client();
    let state = start(&mut client, &knobs).await;
    world
        .t
        .db
        .execute_raw_for_tests("ALTER TABLE sso_pending RENAME TO gone")
        .await;
    let answer = client
        .call(Method::GET, "/api/v1/auth/sso/start", None)
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
    let answer = client
        .call(
            Method::GET,
            &format!("/api/v1/auth/sso/callback?code=c&state={state}"),
            None,
        )
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn no_randomness_no_sign_in() {
    let (base, _knobs) = provider().await;
    let world = sso_world(&base, "true").await;
    world.clock.break_randomness();
    let answer = world
        .client()
        .call(Method::GET, "/api/v1/auth/sso/start", None)
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
}
