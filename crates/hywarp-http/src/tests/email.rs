// SPDX-License-Identifier: AGPL-3.0-or-later

//! Email: password resets and sign-up confirmation, through a small SMTP
//! server that keeps what it receives.

use std::time::Duration;

use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

use super::*;

/// A plain SMTP server on a free port: its `smtp://` URL and the messages
/// it receives (the DATA, headers and body).
pub(crate) async fn smtp_server() -> (String, mpsc::UnboundedReceiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("smtp://{}", listener.local_addr().unwrap());
    let (sent, received) = mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Ok((socket, _)) = listener.accept().await {
            let sent = sent.clone();
            tokio::spawn(async move {
                let (read, mut write) = socket.into_split();
                let mut lines = BufReader::new(read).lines();
                write.write_all(b"220 test\r\n").await.unwrap();
                while let Ok(Some(line)) = lines.next_line().await {
                    let verb = line.split(' ').next().unwrap_or_default().to_uppercase();
                    let answer: &[u8] = match verb.as_str() {
                        "EHLO" | "HELO" => b"250 test\r\n",
                        "DATA" => {
                            write.write_all(b"354 go on\r\n").await.unwrap();
                            let mut data = String::new();
                            while let Ok(Some(line)) = lines.next_line().await {
                                if line == "." {
                                    break;
                                }
                                data.push_str(&line);
                                data.push('\n');
                            }
                            sent.send(data).unwrap();
                            b"250 queued\r\n"
                        }
                        "QUIT" => {
                            write.write_all(b"221 bye\r\n").await.unwrap();
                            break;
                        }
                        _ => b"250 ok\r\n",
                    };
                    write.write_all(answer).await.unwrap();
                }
            });
        }
    });
    (url, received)
}

pub(crate) async fn next_mail(received: &mut mpsc::UnboundedReceiver<String>) -> String {
    tokio::time::timeout(Duration::from_secs(10), received.recv())
        .await
        .unwrap()
        .unwrap()
}

/// The token in a link of `mail`.
pub(crate) fn token_in(mail: &str, path: &str) -> String {
    // Quoted-printable may wrap the line; join it first.
    let joined = mail.replace("=\n", "").replace("=3D", "=");
    let (_, rest) = joined.split_once(&format!("{path}?token=")).unwrap();
    rest.chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect()
}

async fn world_with_mail() -> (World, mpsc::UnboundedReceiver<String>) {
    let (url, received) = smtp_server().await;
    let world = World::with_env(&[
        ("SMTP_URL", &url),
        ("SMTP_FROM", "App <no-reply@example.com>"),
    ])
    .await;
    (world, received)
}

#[tokio::test]
async fn passwords_are_reset_by_email() {
    let (world, mut received) = world_with_mail().await;
    let (mut signed_in, ada) = world.signed_in("ada@example.com", Role::Member).await;
    let mut client = world.client();
    let asked = client
        .call(
            Method::POST,
            "/api/v1/auth/password/forgot",
            Some(json!({"email": " ADA@example.com "})),
        )
        .await;
    assert_eq!(asked.status, StatusCode::ACCEPTED);
    let mail = next_mail(&mut received).await;
    assert!(mail.contains("Subject: Reset your password"), "{mail}");
    assert!(mail.contains("To: ada@example.com"), "{mail}");
    let token = token_in(&mail, "/reset-password");

    // An unknown email gets the same answer, and no email.
    let unknown = client
        .call(
            Method::POST,
            "/api/v1/auth/password/forgot",
            Some(json!({"email": "nobody@example.com"})),
        )
        .await;
    assert_eq!(unknown.status, StatusCode::ACCEPTED);

    let weak = client
        .call(
            Method::POST,
            "/api/v1/auth/password/reset",
            Some(json!({"token": token, "password": "short"})),
        )
        .await;
    problem(&weak, StatusCode::UNPROCESSABLE_ENTITY);
    let done = client
        .call(
            Method::POST,
            "/api/v1/auth/password/reset",
            Some(json!({"token": token, "password": "a brand new password"})),
        )
        .await;
    assert_eq!(done.status, StatusCode::NO_CONTENT);
    // Used once; every session ended; the new password works.
    let again = client
        .call(
            Method::POST,
            "/api/v1/auth/password/reset",
            Some(json!({"token": token, "password": "a brand new password"})),
        )
        .await;
    problem(&again, StatusCode::BAD_REQUEST);
    let old = signed_in
        .call(Method::GET, "/api/v1/auth/session", None)
        .await;
    problem(&old, StatusCode::UNAUTHORIZED);
    let login = client
        .call(
            Method::POST,
            "/api/v1/auth/login",
            Some(json!({"email": "ada@example.com", "password": "a brand new password"})),
        )
        .await;
    assert_eq!(login.status, StatusCode::OK);
    assert!(ada.id > 0);

    // Three requests per email in the window.
    for _ in 0..2 {
        client
            .call(
                Method::POST,
                "/api/v1/auth/password/forgot",
                Some(json!({"email": "ada@example.com"})),
            )
            .await;
    }
    let limited = client
        .call(
            Method::POST,
            "/api/v1/auth/password/forgot",
            Some(json!({"email": "ada@example.com"})),
        )
        .await;
    problem(&limited, StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn sign_ups_confirm_their_email() {
    let (world, mut received) = world_with_mail().await;
    let mut client = world.client();
    let body = json!({"name": "Bob", "email": "bob@example.com", "password": PASSWORD});
    let answer = client
        .call(Method::POST, "/api/v1/auth/sign-up", Some(body.clone()))
        .await;
    assert_eq!(answer.status, StatusCode::ACCEPTED);
    assert_eq!(answer.json(), json!({"verification_required": true}));
    let mail = next_mail(&mut received).await;
    assert!(mail.contains("Subject: Confirm your email"), "{mail}");
    let token = token_in(&mail, "/verify-email");

    // Not before confirming.
    let login = json!({"email": "bob@example.com", "password": PASSWORD});
    let early = client
        .call(Method::POST, "/api/v1/auth/login", Some(login.clone()))
        .await;
    assert_eq!(
        problem(&early, StatusCode::FORBIDDEN)["detail"],
        "Confirm your email first: follow the link we sent you."
    );

    // The same email again: the same answer, and a note instead of a link.
    let again = client
        .call(Method::POST, "/api/v1/auth/sign-up", Some(body))
        .await;
    assert_eq!(again.status, StatusCode::ACCEPTED);
    let note = next_mail(&mut received).await;
    assert!(
        note.contains("Subject: You already have an account"),
        "{note}"
    );

    let confirmed = client
        .call(
            Method::POST,
            "/api/v1/auth/verify",
            Some(json!({"token": token})),
        )
        .await;
    assert_eq!(confirmed.status, StatusCode::NO_CONTENT);
    let bad = client
        .call(
            Method::POST,
            "/api/v1/auth/verify",
            Some(json!({"token": token})),
        )
        .await;
    problem(&bad, StatusCode::BAD_REQUEST);
    let login = client
        .call(Method::POST, "/api/v1/auth/login", Some(login))
        .await;
    assert_eq!(login.status, StatusCode::OK);
    assert!(login.json()["user"]["email_verified_at"].is_i64());
}

#[tokio::test]
async fn without_smtp_there_is_no_email() {
    let world = World::new().await;
    let answer = world
        .client()
        .call(
            Method::POST,
            "/api/v1/auth/password/forgot",
            Some(json!({"email": "a@example.com"})),
        )
        .await;
    problem(&answer, StatusCode::NOT_FOUND);
    let dir = tempfile::tempdir().unwrap();
    let app = App::setup(
        dir.path().into(),
        HashMap::new(),
        "s".into(),
        Runtime::system(),
    );
    let mut setup = Client::new(router(app));
    for path in [
        "/api/v1/auth/password/forgot",
        "/api/v1/auth/password/reset",
        "/api/v1/auth/verify",
    ] {
        let answer = setup
            .call(
                Method::POST,
                path,
                Some(json!({"email": "a@example.com", "token": "t", "password": PASSWORD})),
            )
            .await;
        problem(&answer, StatusCode::SERVICE_UNAVAILABLE);
    }
}

#[tokio::test]
async fn sending_failures_are_logged_not_shown() {
    // Nothing listens there.
    let free = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("smtp://{}", free.local_addr().unwrap());
    drop(free);
    let world = World::with_env(&[
        ("SMTP_URL", &url),
        ("SMTP_FROM", "App <no-reply@example.com>"),
    ])
    .await;
    world.user("ada@example.com", Role::Member).await;
    let answer = world
        .client()
        .call(
            Method::POST,
            "/api/v1/auth/password/forgot",
            Some(json!({"email": "ada@example.com"})),
        )
        .await;
    assert_eq!(answer.status, StatusCode::ACCEPTED);

    let mail = hywarp_config::Mail {
        url: hywarp_config::Secret::new(url.as_str()),
        from: "@".into(),
    };
    // Each failure says what went wrong, for the log.
    let err = crate::email::send(&mail, "a@example.com", "s", "b".into()).await;
    assert_eq!(err, Err("Invalid input".into()));
    let mail = hywarp_config::Mail {
        url: hywarp_config::Secret::new("smtp://"),
        from: "a@example.com".into(),
    };
    let err = crate::email::send(&mail, "a@example.com", "s", "b".into()).await;
    assert!(err.is_err_and(|err| err.contains("smtp host")));
    let mail = hywarp_config::Mail {
        url: hywarp_config::Secret::new(url.as_str()),
        from: "a@example.com".into(),
    };
    let err = crate::email::send(&mail, "nobody", "s", "b".into()).await;
    assert_eq!(err, Err("Invalid input".into()));
    let err = crate::email::send(&mail, "a@example.com", "s", "b".into()).await;
    assert!(err.is_err_and(|err| err.starts_with("Connection error: ")));
    // Give the background send its moment to fail and log.
    tokio::time::sleep(Duration::from_millis(200)).await;
}

#[tokio::test]
async fn email_links_failing() {
    let (world, _received) = world_with_mail().await;
    world.user("ada@example.com", Role::Member).await;
    let mut client = world.client();
    // No randomness for the link.
    world.clock.break_randomness();
    let answer = client
        .call(
            Method::POST,
            "/api/v1/auth/password/forgot",
            Some(json!({"email": "ada@example.com"})),
        )
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
    let signed_up = client
        .call(
            Method::POST,
            "/api/v1/auth/sign-up",
            Some(json!({"name": "B", "email": "b@example.com", "password": PASSWORD})),
        )
        .await;
    problem(&signed_up, StatusCode::INTERNAL_SERVER_ERROR);
}

#[tokio::test]
async fn links_stop_working_when_their_time_is_up() {
    // A reset link works for an hour.
    for (after, status) in [
        (3599, StatusCode::NO_CONTENT),
        (3600, StatusCode::BAD_REQUEST),
    ] {
        let (world, token, _) = with_reset_link().await;
        world.clock.advance(after);
        let answer = reset_with(&world, &token).await;
        assert_eq!(answer.status, status, "after {after} s");
    }
    // A confirmation link for two days.
    for (after, status) in [
        (2 * 86_400 - 1, StatusCode::NO_CONTENT),
        (2 * 86_400, StatusCode::BAD_REQUEST),
    ] {
        let (world, mut received) = world_with_mail().await;
        let mut client = world.client();
        let body = json!({"name": "Bob", "email": "bob@example.com", "password": PASSWORD});
        client
            .call(Method::POST, "/api/v1/auth/sign-up", Some(body))
            .await;
        let token = token_in(&next_mail(&mut received).await, "/verify-email");
        world.clock.advance(after);
        let answer = client
            .call(
                Method::POST,
                "/api/v1/auth/verify",
                Some(json!({"token": token})),
            )
            .await;
        assert_eq!(answer.status, status, "after {after} s");
    }
}

fn trigger(event: &str) -> &'static str {
    format!("CREATE TRIGGER f {event} BEGIN SELECT RAISE(ABORT, 'fault'); END").leak()
}

/// A world with Ada, a reset link for her, and a client.
async fn with_reset_link() -> (World, String, hywarp_db::User) {
    let (world, mut received) = world_with_mail().await;
    let ada = world.user("ada@example.com", Role::Member).await;
    world
        .client()
        .call(
            Method::POST,
            "/api/v1/auth/password/forgot",
            Some(json!({"email": "ada@example.com"})),
        )
        .await;
    let token = token_in(&next_mail(&mut received).await, "/reset-password");
    (world, token, ada)
}

async fn reset_with(world: &World, token: &str) -> Answer {
    world
        .client()
        .call(
            Method::POST,
            "/api/v1/auth/password/reset",
            Some(json!({"token": token, "password": "a brand new password"})),
        )
        .await
}

#[tokio::test]
async fn resets_failing_mid_way() {
    for fault in [
        "DROP TABLE email_tokens",
        trigger("BEFORE UPDATE OF password_hash ON users"),
        trigger("BEFORE UPDATE OF email_verified_at ON users"),
        trigger("BEFORE DELETE ON sessions"),
        "randomness",
    ] {
        let (world, token, ada) = with_reset_link().await;
        // Unconfirmed, and signed in somewhere, so every step has work.
        let sql: &'static str = format!(
            "UPDATE users SET email_verified_at = NULL WHERE id = {}",
            ada.id
        )
        .leak();
        world.t.db.execute_raw_for_tests(sql).await;
        world
            .t
            .db
            .create_session(&hywarp_db::NewSession {
                token_hash: "s",
                user_id: ada.id,
                csrf_token: "c",
                mfa_pending: false,
                now: START,
                expires_at: START + 100,
                ip: "i",
                user_agent: "u",
            })
            .await
            .unwrap();
        if fault == "randomness" {
            world.clock.break_randomness();
        } else {
            world.t.db.execute_raw_for_tests(fault).await;
        }
        problem(
            &reset_with(&world, &token).await,
            StatusCode::INTERNAL_SERVER_ERROR,
        );
    }
}

#[tokio::test]
async fn other_email_steps_failing() {
    // Storing the link.
    let (world, _received) = world_with_mail().await;
    world.user("ada@example.com", Role::Member).await;
    world
        .t
        .db
        .execute_raw_for_tests(trigger("BEFORE INSERT ON email_tokens"))
        .await;
    let mut client = world.client();
    let forgot = json!({"email": "ada@example.com"});
    let answer = client
        .call(
            Method::POST,
            "/api/v1/auth/password/forgot",
            Some(forgot.clone()),
        )
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
    let sign_up = json!({"name": "B", "email": "b@example.com", "password": PASSWORD});
    let answer = client
        .call(Method::POST, "/api/v1/auth/sign-up", Some(sign_up.clone()))
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);

    // Finding the account, and creating one.
    let (world, _received) = world_with_mail().await;
    world.user("ada@example.com", Role::Member).await;
    world
        .t
        .db
        .execute_raw_for_tests("UPDATE users SET created_at = 'poison'")
        .await;
    world
        .t
        .db
        .execute_raw_for_tests(trigger("BEFORE INSERT ON users"))
        .await;
    let mut client = world.client();
    let answer = client
        .call(Method::POST, "/api/v1/auth/password/forgot", Some(forgot))
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
    let answer = client
        .call(Method::POST, "/api/v1/auth/sign-up", Some(sign_up))
        .await;
    problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);

    // Confirming.
    for fault in [
        "DROP TABLE email_tokens",
        trigger("BEFORE UPDATE OF email_verified_at ON users"),
    ] {
        let (world, mut received) = world_with_mail().await;
        let mut client = world.client();
        client
            .call(
                Method::POST,
                "/api/v1/auth/sign-up",
                Some(json!({"name": "B", "email": "b@example.com", "password": PASSWORD})),
            )
            .await;
        let token = token_in(&next_mail(&mut received).await, "/verify-email");
        world.t.db.execute_raw_for_tests(fault).await;
        let answer = client
            .call(
                Method::POST,
                "/api/v1/auth/verify",
                Some(json!({"token": token})),
            )
            .await;
        problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
    }
}
