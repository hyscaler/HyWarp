// SPDX-License-Identifier: AGPL-3.0-or-later

//! Deleting an organization's last Owner, and the site admins' repair of
//! an organization left without one (docs/adr/0012-organization-details.md).

use hywarp_db::{Change, NewInvitation, NewOrganization, User, WorkspaceRole};

use super::*;

/// A new organization of `owner`'s, named and slugged `name`.
async fn organization(world: &World, name: &str, owner: &User) -> i64 {
    let change = Change {
        at: START,
        by: Some(owner.id),
    };
    let new = NewOrganization { name, slug: name };
    world
        .t
        .db
        .create_organization(&new, owner.id, &change)
        .await
        .unwrap()
        .id
}

/// `user` joins `workspace_id` in `role`, invited by `inviter`.
async fn join(world: &World, workspace_id: i64, user: &User, role: WorkspaceRole, inviter: &User) {
    let db = &world.t.db;
    let hash = format!("hash-{workspace_id}-{}", user.id);
    let invitation = db
        .create_invitation(&NewInvitation {
            workspace_id,
            email: &user.email,
            role,
            token_hash: &hash,
            expires_at: START + 86_400,
            send_status: hywarp_db::SEND_PENDING,
            change: Change {
                at: START,
                by: Some(inviter.id),
            },
        })
        .await
        .unwrap();
    let change = Change {
        at: START,
        by: Some(user.id),
    };
    assert!(
        db.accept_invitation(&invitation, user.id, &change)
            .await
            .unwrap()
    );
}

/// The newest `n` audit actions, oldest first.
async fn audit(world: &World, n: i64) -> Vec<String> {
    let (events, _) = world.t.db.list_events(n, 0).await.unwrap();
    let mut actions: Vec<String> = events
        .into_iter()
        .map(|e| format!("{} {}", e.action, e.target.unwrap_or_default()))
        .collect();
    actions.reverse();
    actions
}

async fn appoint(client: &mut Client, org: i64, user_id: i64) -> Answer {
    client
        .call(
            Method::POST,
            &format!("/api/v1/admin/organizations/{org}/owner"),
            Some(json!({ "user_id": user_id })),
        )
        .await
}

const OWNERLESS: &str = "/api/v1/admin/organizations/ownerless";

#[tokio::test]
async fn deleting_the_last_owner_hands_on_and_admins_repair() {
    for world in World::every_engine(&[]).await {
        let which = world.engine();
        let (mut root, _) = world.signed_in("root@example.com", Role::Admin).await;
        let (mut bob, bob_user) = world.signed_in("bob@example.com", Role::Member).await;
        let ada = world.user("ada@example.com", Role::Member).await;
        let cy = world.user("cy@example.com", Role::Member).await;
        let eve = world.user("eve@example.com", Role::Member).await;
        let admins = organization(&world, "admins", &ada).await;
        join(&world, admins, &bob_user, WorkspaceRole::Admin, &ada).await;
        join(&world, admins, &cy, WorkspaceRole::Member, &ada).await;
        let viewers = organization(&world, "viewers", &ada).await;
        join(&world, viewers, &eve, WorkspaceRole::Viewer, &ada).await;
        let alone = organization(&world, "alone", &ada).await;

        let answer = root.call(Method::GET, OWNERLESS, None).await;
        assert_eq!(answer.json(), json!({ "items": [] }), "{which}");
        let answer = root
            .call(Method::DELETE, &format!("/api/v1/users/{}", ada.id), None)
            .await;
        assert_eq!(answer.status, StatusCode::NO_CONTENT, "{which}");
        assert_eq!(
            audit(&world, 4).await,
            [
                format!("user.deleted user:{}", ada.id),
                format!("member.promoted organization:{admins}:user:{}", bob_user.id),
                format!("organization.deleted organization:{alone}"),
                format!("organization.ownerless organization:{viewers}"),
            ],
            "{which}"
        );
        let answer = bob
            .call(
                Method::GET,
                &format!("/api/v1/organizations/{admins}"),
                None,
            )
            .await;
        assert_eq!(answer.json()["role"], "owner", "{which}");

        // The site admin sees the organization left with a Viewer, and its
        // members, but not its links.
        let answer = root.call(Method::GET, OWNERLESS, None).await;
        assert_eq!(answer.status, StatusCode::OK, "{which}");
        let items = answer.json()["items"].clone();
        assert_eq!(items.as_array().map(Vec::len), Some(1), "{which}");
        assert_eq!(
            (
                &items[0]["id"],
                &items[0]["name"],
                &items[0]["slug"],
                &items[0]["created_at"]
            ),
            (
                &json!(viewers),
                &json!("viewers"),
                &json!("viewers"),
                &json!(START)
            ),
            "{which}"
        );
        let members = items[0]["members"].clone();
        assert_eq!(
            (&members[0]["user_id"], &members[0]["role"]),
            (&json!(eve.id), &json!("viewer")),
            "{which}"
        );
        assert_eq!(members.as_array().map(Vec::len), Some(1), "{which}");
        for path in [
            format!("/api/v1/organizations/{viewers}"),
            format!("/api/v1/workspaces/{viewers}/links"),
        ] {
            problem(
                &root.call(Method::GET, &path, None).await,
                StatusCode::NOT_FOUND,
            );
        }

        // Only site admins repair, only a live member, only while there is
        // no Owner.
        problem(
            &bob.call(Method::GET, OWNERLESS, None).await,
            StatusCode::FORBIDDEN,
        );
        problem(
            &appoint(&mut bob, viewers, eve.id).await,
            StatusCode::FORBIDDEN,
        );
        let mut stranger = world.client();
        problem(
            &stranger.call(Method::GET, OWNERLESS, None).await,
            StatusCode::UNAUTHORIZED,
        );
        problem(
            &appoint(&mut root, viewers, bob_user.id).await,
            StatusCode::NOT_FOUND,
        );
        problem(
            &appoint(&mut root, viewers, ada.id).await,
            StatusCode::NOT_FOUND,
        );
        problem(
            &appoint(&mut root, alone, ada.id).await,
            StatusCode::NOT_FOUND,
        );
        problem(&appoint(&mut root, -1, eve.id).await, StatusCode::NOT_FOUND);
        problem(
            &appoint(&mut root, admins, cy.id).await,
            StatusCode::CONFLICT,
        );
        let answer = root
            .call(
                Method::POST,
                &format!("/api/v1/admin/organizations/{viewers}/owner"),
                Some(json!({ "user_id": "eve" })),
            )
            .await;
        problem(&answer, StatusCode::UNPROCESSABLE_ENTITY);
        let answer = appoint(&mut root, viewers, eve.id).await;
        assert_eq!(answer.status, StatusCode::NO_CONTENT, "{which}");
        assert_eq!(
            audit(&world, 1).await,
            [format!(
                "member.owner_appointed organization:{viewers}:user:{}",
                eve.id
            )],
            "{which}"
        );
        assert_eq!(
            world.t.db.workspace_role(viewers, eve.id).await.unwrap(),
            Some(WorkspaceRole::Owner),
            "{which}"
        );
        problem(
            &appoint(&mut root, viewers, eve.id).await,
            StatusCode::CONFLICT,
        );
        let answer = root.call(Method::GET, OWNERLESS, None).await;
        assert_eq!(answer.json(), json!({ "items": [] }), "{which}");
    }
}

/// A fault in the middle of a repair answers `500`.
#[tokio::test]
async fn repair_faults() {
    let cases: [(&'static str, Method); 3] = [
        ("DROP TABLE workspace_members", Method::GET),
        (
            "UPDATE workspace_members SET created_at = 'poison'",
            Method::GET,
        ),
        (
            "CREATE TRIGGER f BEFORE UPDATE OF role ON workspace_members \
             BEGIN SELECT RAISE(ABORT, 'fault'); END",
            Method::POST,
        ),
    ];
    for (fault, method) in cases {
        let world = World::new().await;
        let (mut root, root_user) = world.signed_in("root@example.com", Role::Admin).await;
        let ada = world.user("ada@example.com", Role::Member).await;
        let eve = world.user("eve@example.com", Role::Member).await;
        let viewers = organization(&world, "viewers", &ada).await;
        join(&world, viewers, &eve, WorkspaceRole::Viewer, &ada).await;
        let change = Change {
            at: START,
            by: Some(root_user.id),
        };
        assert!(
            world
                .t
                .db
                .delete_user(ada.id, &change)
                .await
                .unwrap()
                .is_some()
        );
        world.t.db.execute_raw_for_tests(fault).await;
        let answer = if method == Method::GET {
            root.call(Method::GET, OWNERLESS, None).await
        } else {
            appoint(&mut root, viewers, eve.id).await
        };
        problem(&answer, StatusCode::INTERNAL_SERVER_ERROR);
    }
}
