// SPDX-License-Identifier: AGPL-3.0-or-later

//! Link defaults per organization, each role against each action, on
//! every engine (docs/adr/0025-link-defaults.md).

use super::organizations::{accept, create};
use super::*;

pub(super) fn at(org: i64, rest: &str) -> String {
    format!("/api/v1/organizations/{org}{rest}")
}

/// A signed-in member of `org` in `role`, through an invitation whose
/// link the owner was given (no SMTP).
pub(super) async fn join(
    world: &World,
    owner: &mut Client,
    org: i64,
    email: &str,
    role: &str,
) -> (Client, hywarp_db::User) {
    let (mut client, user) = world.signed_in(email, Role::Member).await;
    let invited = owner
        .call(
            Method::POST,
            &at(org, "/invitations"),
            Some(json!({"email": email, "role": role})),
        )
        .await;
    assert_eq!(invited.status, StatusCode::CREATED, "{:?}", invited.json());
    let link = invited.json()["link"].as_str().unwrap().to_string();
    let (_, token) = link.split_once("token=").unwrap();
    let answer = accept(&mut client, token).await;
    assert_eq!(answer.status, StatusCode::OK, "{:?}", answer.json());
    (client, user)
}

/// An organization with an owner, admin, member and viewer, and an
/// outsider and a site admin who are not members.
pub(super) struct Team {
    pub org: i64,
    pub owner: Client,
    pub admin: Client,
    pub member: Client,
    pub viewer: Client,
    pub outsider: Client,
    pub site_admin: Client,
}

impl Team {
    pub(super) async fn new(world: &World) -> Team {
        let (mut owner, _) = world.signed_in("owner@example.com", Role::Member).await;
        let org = create(&mut owner, "Acme").await;
        let (admin, _) = join(world, &mut owner, org, "admin@example.com", "admin").await;
        let (member, _) = join(world, &mut owner, org, "member@example.com", "member").await;
        let (viewer, _) = join(world, &mut owner, org, "viewer@example.com", "viewer").await;
        let (outsider, _) = world.signed_in("outsider@example.com", Role::Member).await;
        let (site_admin, _) = world.signed_in("site@example.com", Role::Admin).await;
        Team {
            org,
            owner,
            admin,
            member,
            viewer,
            outsider,
            site_admin,
        }
    }

    pub(super) fn clients(&mut self) -> [(&'static str, &mut Client); 6] {
        [
            ("owner", &mut self.owner),
            ("admin", &mut self.admin),
            ("member", &mut self.member),
            ("viewer", &mut self.viewer),
            ("outsider", &mut self.outsider),
            ("site admin", &mut self.site_admin),
        ]
    }
}

fn links(org: i64) -> String {
    format!("/api/v1/workspaces/{org}/links")
}

async fn set(client: &mut Client, org: i64, body: Value) -> Answer {
    client
        .call(Method::PUT, &at(org, "/link-defaults"), Some(body))
        .await
}

const STRICT: fn() -> Value =
    || json!({"expiry_days": 30, "mobile_only": true, "members_custom_slugs": false});

#[tokio::test]
async fn each_role_against_the_defaults() {
    for world in World::every_engine(&[]).await {
        let which = world.engine();
        let mut team = Team::new(&world).await;
        let org = team.org;
        let expected = [
            StatusCode::OK,
            StatusCode::OK,
            StatusCode::FORBIDDEN,
            StatusCode::FORBIDDEN,
            StatusCode::NOT_FOUND,
            StatusCode::NOT_FOUND,
        ];
        for ((who, client), status) in team.clients().into_iter().zip(expected) {
            let answer = set(client, org, STRICT()).await;
            assert_eq!(answer.status, status, "{which} {who}: {:?}", answer.json());
        }
        // Every member reads them with the workspace; a personal workspace
        // has none.
        let listed = team
            .viewer
            .call(Method::GET, "/api/v1/workspaces", None)
            .await;
        let items = listed.json()["items"].as_array().unwrap().clone();
        assert_eq!(items[0]["link_defaults"], Value::Null, "{which}");
        assert_eq!(items[1]["link_defaults"], STRICT(), "{which}");
        let personal = items[0]["id"].as_i64().unwrap();
        let answer = set(&mut team.viewer, personal, STRICT()).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{which}");
        // Out of range.
        for days in [0, 3651] {
            let body =
                json!({"expiry_days": days, "mobile_only": false, "members_custom_slugs": true});
            let answer = set(&mut team.owner, org, body).await;
            let json = problem(&answer, StatusCode::UNPROCESSABLE_ENTITY);
            assert!(json["errors"]["expiry_days"].is_string(), "{which}");
        }
        // Back to none, and kept in the history and the activity.
        let body = json!({"expiry_days": null, "mobile_only": false, "members_custom_slugs": true});
        let answer = set(&mut team.admin, org, body.clone()).await;
        assert_eq!(answer.json()["link_defaults"], body, "{which}");
        let history = team
            .owner
            .call(Method::GET, &at(org, "/history"), None)
            .await;
        let versions = history.json()["items"].as_array().unwrap().clone();
        let defaults: Vec<Value> = versions
            .iter()
            .map(|v| v["link_defaults"].clone())
            .collect();
        assert_eq!(defaults[defaults.len() - 2], STRICT(), "{which}");
        assert_eq!(defaults[defaults.len() - 1], body, "{which}");
        let activity = team
            .owner
            .call(Method::GET, &at(org, "/activity"), None)
            .await;
        let details: Vec<(String, String)> = activity.json()["items"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["action"] == "organization.link_defaults_changed")
            .map(|e| {
                (
                    e["created_by_email"].as_str().unwrap().to_string(),
                    e["detail"].as_str().unwrap().to_string(),
                )
            })
            .collect();
        assert_eq!(
            details,
            [
                (
                    "admin@example.com".to_string(),
                    "no expiry, every device, members choose slugs".to_string()
                ),
                (
                    "admin@example.com".to_string(),
                    "expire after 30 days, mobile only, generated slugs for members".to_string()
                ),
                (
                    "owner@example.com".to_string(),
                    "expire after 30 days, mobile only, generated slugs for members".to_string()
                ),
            ],
            "{which}"
        );
        // A deleted organization has none to set.
        let gone = team.owner.call(Method::DELETE, &at(org, ""), None).await;
        assert_eq!(gone.status, StatusCode::NO_CONTENT, "{which}");
        let answer = set(&mut team.owner, org, STRICT()).await;
        assert_eq!(answer.status, StatusCode::NOT_FOUND, "{which}");
    }
}

#[tokio::test]
async fn new_links_start_from_the_defaults() {
    for world in World::every_engine(&[]).await {
        let which = world.engine();
        let mut team = Team::new(&world).await;
        let org = team.org;
        assert_eq!(
            set(&mut team.owner, org, STRICT()).await.status,
            StatusCode::OK
        );
        let day = 86_400;
        // Left out: the defaults.
        let made = team
            .member
            .call(
                Method::POST,
                &links(org),
                Some(json!({"target_url": "https://e.com"})),
            )
            .await;
        assert_eq!(
            made.status,
            StatusCode::CREATED,
            "{which}: {:?}",
            made.json()
        );
        let json = made.json();
        assert_eq!(json["expires_at"], START + 30 * day, "{which}");
        assert_eq!(json["mobile_only"], true, "{which}");
        assert_eq!(json["slug"].as_str().unwrap().len(), 7, "{which}");
        // Sent: kept, `null` for never expiring.
        let body = json!({
            "target_url": "https://e.com",
            "expires_at": null,
            "mobile_only": false,
            "slug": "",
        });
        let made = team
            .member
            .call(Method::POST, &links(org), Some(body))
            .await;
        assert_eq!(made.status, StatusCode::CREATED, "{which}");
        assert_eq!(made.json()["expires_at"], Value::Null, "{which}");
        assert_eq!(made.json()["mobile_only"], false, "{which}");
        let mine = made.json()["id"].as_i64().unwrap();
        let mine_slug = made.json()["slug"].as_str().unwrap().to_string();
        let soon = START + day;
        let body = json!({"target_url": "https://e.com", "expires_at": soon});
        let made = team
            .member
            .call(Method::POST, &links(org), Some(body))
            .await;
        assert_eq!(made.json()["expires_at"], soon, "{which}");
        // A Member's slug is refused; Admins and Owners choose.
        let chosen = |slug: &str| json!({"target_url": "https://e.com", "slug": slug});
        let refused = team
            .member
            .call(Method::POST, &links(org), Some(chosen("mine")))
            .await;
        let json = problem(&refused, StatusCode::FORBIDDEN);
        assert!(
            json["detail"].as_str().unwrap().contains("choose slugs"),
            "{which}"
        );
        for (who, client, slug) in [
            ("admin", &mut team.admin, "admins"),
            ("owner", &mut team.owner, "owners"),
        ] {
            let made = client
                .call(Method::POST, &links(org), Some(chosen(slug)))
                .await;
            assert_eq!(made.status, StatusCode::CREATED, "{which} {who}");
        }
        // On a change too, unless the slug stays as it is.
        let path = format!("/api/v1/links/{mine}");
        let refused = team
            .member
            .call(Method::PATCH, &path, Some(json!({"slug": "renamed"})))
            .await;
        problem(&refused, StatusCode::FORBIDDEN);
        let same = json!({"slug": mine_slug, "title": "Same slug"});
        let kept = team.member.call(Method::PATCH, &path, Some(same)).await;
        assert_eq!(kept.status, StatusCode::OK, "{which}: {:?}", kept.json());
        let renamed = team
            .admin
            .call(Method::PATCH, &path, Some(json!({"slug": "renamed"})))
            .await;
        assert_eq!(renamed.json()["slug"], "renamed", "{which}");
        // Allowed again, the Member chooses.
        let open = json!({"expiry_days": null, "mobile_only": false, "members_custom_slugs": true});
        set(&mut team.owner, org, open).await;
        let made = team
            .member
            .call(Method::POST, &links(org), Some(chosen("mine")))
            .await;
        assert_eq!(made.status, StatusCode::CREATED, "{which}");
        assert_eq!(made.json()["expires_at"], Value::Null, "{which}");
        assert_eq!(made.json()["mobile_only"], false, "{which}");
    }
}

#[tokio::test]
async fn personal_workspaces_have_no_defaults() {
    let world = World::new().await;
    let (mut ada, _) = world.signed_in("ada@example.com", Role::Member).await;
    let listed = ada.call(Method::GET, "/api/v1/workspaces", None).await;
    let personal = listed.json()["items"][0]["id"].as_i64().unwrap();
    let made = ada
        .call(
            Method::POST,
            &links(personal),
            Some(json!({"target_url": "https://e.com", "slug": "mine"})),
        )
        .await;
    assert_eq!(made.status, StatusCode::CREATED);
    assert_eq!(made.json()["expires_at"], Value::Null);
    assert_eq!(made.json()["mobile_only"], false);
}

async fn import(client: &mut Client, org: i64, text: &str) -> Answer {
    let path = format!("/api/v1/workspaces/{org}/links.csv");
    let body = Some(("text/csv", text.as_bytes().to_vec()));
    client.send(Method::POST, &path, body, &[]).await
}

#[tokio::test]
async fn imports_start_from_the_defaults() {
    let world = World::new().await;
    let mut team = Team::new(&world).await;
    let org = team.org;
    set(&mut team.owner, org, STRICT()).await;
    // A Member's slugs are refused, each on its row.
    let refused = import(
        &mut team.member,
        org,
        "target_url,slug\nhttps://e.com,\nhttps://e.com,one\nhttps://e.com,two\n",
    )
    .await;
    let json = problem(&refused, StatusCode::UNPROCESSABLE_ENTITY);
    let rows: Vec<(i64, String)> = json["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            (
                r["row"].as_i64().unwrap(),
                r["column"].as_str().unwrap().into(),
            )
        })
        .collect();
    assert_eq!(rows, [(3, "slug".to_string()), (4, "slug".to_string())]);
    // Empty cells and missing columns take the defaults; values are kept.
    let text = "target_url,expires_at,mobile_only\n\
                https://a.com,,\n\
                https://b.com,2030-01-01,false\n";
    let imported = import(&mut team.member, org, text).await;
    assert_eq!(
        imported.status,
        StatusCode::CREATED,
        "{:?}",
        imported.json()
    );
    let made = import(
        &mut team.admin,
        org,
        "target_url,slug\nhttps://c.com,chosen\n",
    )
    .await;
    assert_eq!(made.status, StatusCode::CREATED, "{:?}", made.json());
    let listed = team.owner.call(Method::GET, &links(org), None).await;
    let mut found: Vec<(String, Value, Value)> = listed.json()["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            (
                l["target_url"].as_str().unwrap().to_string(),
                l["expires_at"].clone(),
                l["mobile_only"].clone(),
            )
        })
        .collect();
    found.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        found,
        [
            (
                "https://a.com".to_string(),
                json!(START + 30 * 86_400),
                json!(true)
            ),
            (
                "https://b.com".to_string(),
                json!(1_893_456_000),
                json!(false)
            ),
            (
                "https://c.com".to_string(),
                json!(START + 30 * 86_400),
                json!(true)
            ),
        ]
    );
}
