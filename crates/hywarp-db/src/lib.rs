// SPDX-License-Identifier: AGPL-3.0-or-later

//! The only crate that writes SQL (ADR 0004).
//!
//! One pool through sqlx's `Any` driver serves PostgreSQL and SQLite. Every
//! statement is a `&'static str` in portable SQL (`$1` parameters, standard
//! types, `RETURNING`, `ON CONFLICT`); sqlx refuses anything built at run
//! time unless wrapped in `AssertSqlSafe`, which this crate never does. What
//! cannot be portable lives in [`Backend`]: the migrations and the
//! connection options. Flags are stored as 0/1 integers and times as Unix
//! seconds, so both engines decode them alike.
//!
//! Methods use combinators rather than `?`, so every failure goes through
//! the one `From<sqlx::Error>` conversion that the closed-pool test covers.

use std::fmt;
use std::time::Duration;

use hywarp_config::{Database, DatabaseKind};
use sqlx::AnyPool;
use sqlx::any::AnyPoolOptions;

/// Why a database operation failed.
#[derive(Debug, PartialEq, Eq)]
pub enum DbError {
    /// A unique value (such as an email) is taken.
    Conflict,
    /// Anything else, with the driver's message for the log. Never shown to
    /// users: it can name tables and values.
    Failed(String),
}

impl fmt::Display for DbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DbError::Conflict => f.write_str("the value is already taken"),
            DbError::Failed(message) => write!(f, "database error: {message}"),
        }
    }
}

impl std::error::Error for DbError {}

impl From<sqlx::Error> for DbError {
    fn from(err: sqlx::Error) -> DbError {
        let unique = matches!(&err, sqlx::Error::Database(db) if db.is_unique_violation());
        if unique {
            DbError::Conflict
        } else {
            DbError::Failed(err.to_string())
        }
    }
}

impl From<sqlx::migrate::MigrateError> for DbError {
    fn from(err: sqlx::migrate::MigrateError) -> DbError {
        DbError::Failed(err.to_string())
    }
}

/// What differs between the engines, and nothing else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Backend(DatabaseKind);

impl Backend {
    /// The engine.
    pub fn kind(self) -> DatabaseKind {
        self.0
    }

    /// The migrations, embedded at build time.
    fn migrator(self) -> sqlx::migrate::Migrator {
        match self.0 {
            DatabaseKind::Postgres => sqlx::migrate!("migrations/postgres"),
            DatabaseKind::Sqlite => sqlx::migrate!("migrations/sqlite"),
        }
    }

    /// The connection URL: SQLite creates its file when missing; sqlx
    /// already turns on foreign keys and WAL for it. The `Any` driver parses
    /// the URL before SQLite reads its path, and would take the `C:` of
    /// `sqlite://C:\...` for a host and port, so SQLite gets `sqlite:<path>`.
    fn url(self, database: &Database) -> String {
        let url = database.url().expose();
        match self.0 {
            DatabaseKind::Postgres => url.to_string(),
            DatabaseKind::Sqlite => {
                let path = url.strip_prefix("sqlite://").unwrap_or(url);
                format!("sqlite:{path}?mode=rwc")
            }
        }
    }

    /// Creates the folder a SQLite file goes in, readable by its owner
    /// only; SQLite creates the file but not its folder.
    fn prepare(self, database: &Database) -> Result<(), DbError> {
        let path = database
            .url()
            .expose()
            .strip_prefix("sqlite://")
            .map(std::path::Path::new);
        match path.and_then(std::path::Path::parent) {
            Some(parent) if self.0 == DatabaseKind::Sqlite => {
                let mut builder = std::fs::DirBuilder::new();
                builder.recursive(true);
                #[cfg(unix)]
                std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
                builder.create(parent).map_err(|err| {
                    DbError::Failed(format!("cannot create {}: {err}", parent.display()))
                })
            }
            _ => Ok(()),
        }
    }

    /// The statement that takes the lock two first installs share, waiting
    /// for it, with [`INSTALL_LOCK`] as its one parameter; `None` on SQLite,
    /// which serves one server (docs/adr/0024-several-instances.md). The
    /// lock is a session's, so it ends when its connection closes.
    fn install_lock(self) -> Option<&'static str> {
        match self.0 {
            DatabaseKind::Postgres => Some("SELECT pg_advisory_lock($1)"),
            DatabaseKind::Sqlite => None,
        }
    }

    /// SQLite allows one writer at a time; one connection avoids "database
    /// is locked" errors under concurrent writes.
    fn max_connections(self) -> u32 {
        match self.0 {
            DatabaseKind::Postgres => 10,
            DatabaseKind::Sqlite => 1,
        }
    }
}

/// The key of the PostgreSQL advisory lock around a first install: the
/// bytes of `hywarp:i` as a number. sqlx takes another key of its own
/// around every migration run.
const INSTALL_LOCK: i64 = 0x6879_7761_7270_3a69;

/// A user's role.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    /// Manages users.
    Admin,
    /// Everyone else.
    Member,
}

impl Role {
    /// The stored name.
    pub fn as_str(self) -> &'static str {
        match self {
            Role::Admin => "admin",
            Role::Member => "member",
        }
    }

    /// The role with this stored name.
    pub fn parse(name: &str) -> Option<Role> {
        match name {
            "admin" => Some(Role::Admin),
            "member" => Some(Role::Member),
            _ => None,
        }
    }
}

/// A yes or no column, stored as `0` or `1` on every engine
/// (docs/ARCHITECTURE.md).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Flag(pub bool);

impl From<i64> for Flag {
    fn from(stored: i64) -> Flag {
        Flag(stored != 0)
    }
}

/// What a record's `*_by` column holds for a change made by the
/// organization token `token_id`: its ID negated, which no user ID is
/// (docs/adr/0026-organization-tokens.md).
pub fn token_actor(token_id: i64) -> i64 {
    -token_id
}

/// Who changed a record, and when (ADR 0009).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Change {
    /// Unix seconds.
    pub at: i64,
    /// The signed-in user who made it, or an organization token as
    /// [`token_actor`]; `None` for a sign-up, the setup wizard or the
    /// command line.
    pub by: Option<i64>,
}

/// A user, as everyone may see it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct User {
    /// Its ID.
    pub id: i64,
    /// Lower-cased email, unique among live users.
    pub email: String,
    /// Display name.
    pub name: String,
    /// Role.
    pub role: Role,
    /// Whether logins need a TOTP code.
    pub totp_enabled: bool,
    /// Disabled users cannot log in.
    pub disabled: bool,
    /// Unix seconds.
    pub created_at: i64,
    /// Unix seconds of the last change.
    pub updated_at: i64,
    /// Who created it.
    pub created_by: Option<i64>,
    /// Who changed it last.
    pub updated_by: Option<i64>,
    /// Unix seconds the email was confirmed; `None` until then (only
    /// self sign-ups start unconfirmed).
    pub email_verified_at: Option<i64>,
    /// Unix seconds of the last login, if any.
    pub last_login_at: Option<i64>,
}

/// A user with the secrets only the login code may read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Credentials {
    /// The user.
    pub user: User,
    /// The Argon2id PHC string.
    pub password_hash: String,
    /// The base32 TOTP secret, also while setup is pending.
    pub totp_secret: Option<String>,
    /// The last TOTP step accepted, so a code is never used twice.
    pub totp_last_step: Option<i64>,
}

/// A soft-deleted user, which an admin can restore.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeletedUser {
    /// The user as it was.
    pub user: User,
    /// Unix seconds.
    pub deleted_at: i64,
    /// Who deleted it.
    pub deleted_by: Option<i64>,
}

/// One version of a user: its state after a change (ADR 0009). Secrets
/// are never kept.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct UserVersion {
    /// 1 for the creation, then one more per change.
    pub version: i64,
    /// `created`, `updated`, `deleted` or `restored`.
    pub change_type: String,
    /// Unix seconds.
    pub changed_at: i64,
    /// Who changed it.
    pub changed_by: Option<i64>,
    /// Email then.
    pub email: String,
    /// Name then.
    pub name: String,
    /// Role then.
    pub role: String,
    /// Two-factor sign-in on then (0 or 1).
    pub totp_enabled: i64,
    /// Disabled then (0 or 1).
    pub disabled: i64,
}

/// A personal API token, as its owner and admins see it. The token itself
/// is shown once, when made.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct ApiToken {
    /// Its ID.
    pub id: i64,
    /// Whose it is.
    pub user_id: i64,
    /// Their email, for admins.
    pub user_email: String,
    /// What it is for, as its owner named it.
    pub name: String,
    /// Its first characters, to tell tokens apart.
    pub prefix: String,
    /// Unix seconds.
    pub created_at: i64,
    /// Unix seconds of its last use, if any.
    pub last_used_at: Option<i64>,
    /// Unix seconds it stops working at, if ever.
    pub expires_at: Option<i64>,
}

/// What making a token needs.
#[derive(Clone, Debug)]
pub struct NewApiToken<'a> {
    /// Whose it is.
    pub user_id: i64,
    /// What it is for.
    pub name: &'a str,
    /// SHA-256 of the token.
    pub token_hash: &'a str,
    /// Its first characters.
    pub prefix: &'a str,
    /// Unix seconds it stops working at, if ever.
    pub expires_at: Option<i64>,
    /// Unix seconds.
    pub now: i64,
}

/// What creating a user needs.
#[derive(Clone, Debug)]
pub struct NewUser<'a> {
    /// Email; stored lower-cased.
    pub email: &'a str,
    /// Display name.
    pub name: &'a str,
    /// Role.
    pub role: Role,
    /// Argon2id PHC string.
    pub password_hash: &'a str,
    /// When, and by whom.
    pub change: Change,
    /// Whether the email counts as confirmed from the start: yes unless the
    /// user signed up themselves and must confirm it.
    pub email_verified: bool,
}

/// Changes to a user; `None` leaves a field as it is.
#[derive(Clone, Debug, Default)]
pub struct UserPatch<'a> {
    /// New display name.
    pub name: Option<&'a str>,
    /// New role.
    pub role: Option<Role>,
    /// Disable or enable.
    pub disabled: Option<bool>,
}

/// A login session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session {
    /// SHA-256 of the cookie token.
    pub token_hash: String,
    /// The user.
    pub user_id: i64,
    /// The token unsafe requests must send in `X-CSRF-Token`.
    pub csrf_token: String,
    /// Password checked, TOTP code still to come.
    pub mfa_pending: bool,
    /// Unix seconds.
    pub created_at: i64,
    /// Unix seconds.
    pub expires_at: i64,
}

/// What creating a session needs.
#[derive(Clone, Debug)]
pub struct NewSession<'a> {
    /// SHA-256 of the cookie token.
    pub token_hash: &'a str,
    /// The user.
    pub user_id: i64,
    /// The CSRF token.
    pub csrf_token: &'a str,
    /// Waiting for a TOTP code.
    pub mfa_pending: bool,
    /// Unix seconds.
    pub now: i64,
    /// Unix seconds.
    pub expires_at: i64,
    /// Client address, for the user's session list.
    pub ip: &'a str,
    /// Client `User-Agent`, cut to 256 characters by the caller.
    pub user_agent: &'a str,
}

/// Something that happened, for the audit log.
#[derive(Clone, Debug)]
pub struct NewEvent<'a> {
    /// Unix seconds.
    pub at: i64,
    /// Who did it, when someone signed in did.
    pub actor: Option<&'a User>,
    /// The organization token that did it, as its ID and name, when one
    /// did (docs/adr/0026-organization-tokens.md).
    pub token: Option<(i64, &'a str)>,
    /// What happened, such as `user.created`.
    pub action: &'a str,
    /// What it happened to, such as `user:5`.
    pub target: Option<&'a str>,
    /// The client address.
    pub ip: Option<&'a str>,
    /// The workspace it happened in, when it happened in one.
    pub workspace_id: Option<i64>,
    /// A few words on the target as it was then, such as a member's email
    /// or a link's slug, for the workspace's own log.
    pub detail: Option<&'a str>,
}

/// An event of one workspace, as its admins see it: no client address.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct Activity {
    /// Its id, in recording order.
    pub id: i64,
    /// Unix seconds.
    pub created_at: i64,
    /// Who did it.
    pub created_by: Option<i64>,
    /// Their email then.
    pub created_by_email: Option<String>,
    /// The name of the organization token that did it, as it was then.
    pub token_name: Option<String>,
    /// What happened.
    pub action: String,
    /// What it happened to.
    pub target: Option<String>,
    /// A few words on the target as it was then.
    pub detail: Option<String>,
}

/// A recorded event.
#[derive(Clone, Debug, PartialEq, Eq, sqlx::FromRow)]
pub struct Event {
    /// Its id, in recording order.
    pub id: i64,
    /// Unix seconds.
    pub created_at: i64,
    /// Who did it.
    pub created_by: Option<i64>,
    /// Their email then.
    pub created_by_email: Option<String>,
    /// The name of the organization token that did it, as it was then.
    pub token_name: Option<String>,
    /// What happened.
    pub action: String,
    /// What it happened to.
    pub target: Option<String>,
    /// The client address.
    pub ip: Option<String>,
}

/// The columns of a [`UserRow`], for `concat!`.
macro_rules! user_columns {
    () => {
        concat!(
            "id, email, name, role, totp_enabled, disabled, created_at, updated_at, last_login_at",
            ", created_by, updated_by",
            ", email_verified_at",
        )
    };
}

#[derive(sqlx::FromRow)]
struct UserRow {
    id: i64,
    email: String,
    name: String,
    role: String,
    totp_enabled: i64,
    disabled: i64,
    created_at: i64,
    updated_at: i64,
    created_by: Option<i64>,
    updated_by: Option<i64>,
    email_verified_at: Option<i64>,
    last_login_at: Option<i64>,
}

impl From<UserRow> for User {
    fn from(row: UserRow) -> User {
        User {
            id: row.id,
            email: row.email,
            name: row.name,
            // The CHECK constraint allows nothing else.
            role: Role::parse(&row.role).unwrap_or(Role::Member),
            totp_enabled: row.totp_enabled != 0,
            disabled: row.disabled != 0,
            created_at: row.created_at,
            updated_at: row.updated_at,
            created_by: row.created_by,
            updated_by: row.updated_by,
            email_verified_at: row.email_verified_at,
            last_login_at: row.last_login_at,
        }
    }
}

#[derive(sqlx::FromRow)]
struct CredentialsRow {
    #[sqlx(flatten)]
    user: UserRow,
    password_hash: String,
    totp_secret: Option<String>,
    totp_last_step: Option<i64>,
}

impl From<CredentialsRow> for Credentials {
    fn from(row: CredentialsRow) -> Credentials {
        Credentials {
            user: row.user.into(),
            password_hash: row.password_hash,
            totp_secret: row.totp_secret,
            totp_last_step: row.totp_last_step,
        }
    }
}

#[derive(sqlx::FromRow)]
struct DeletedUserRow {
    #[sqlx(flatten)]
    user: UserRow,
    deleted_at: i64,
    deleted_by: Option<i64>,
}

impl From<DeletedUserRow> for DeletedUser {
    fn from(row: DeletedUserRow) -> DeletedUser {
        DeletedUser {
            user: row.user.into(),
            deleted_at: row.deleted_at,
            deleted_by: row.deleted_by,
        }
    }
}

type SessionRow = (String, i64, String, i64, i64, i64);

fn session(row: SessionRow) -> Session {
    let (token_hash, user_id, csrf_token, mfa_pending, created_at, expires_at) = row;
    Session {
        token_hash,
        user_id,
        csrf_token,
        mfa_pending: mfa_pending != 0,
        created_at,
        expires_at,
    }
}

fn flag(value: bool) -> i64 {
    i64::from(value)
}

/// The database.
#[derive(Clone, Debug)]
pub struct Db {
    pool: AnyPool,
    backend: Backend,
}

impl Db {
    /// Opens a pool. Does not migrate.
    pub async fn connect(database: &Database) -> Result<Db, DbError> {
        sqlx::any::install_default_drivers();
        let backend = Backend(database.kind());
        backend.prepare(database)?;
        AnyPoolOptions::new()
            .max_connections(backend.max_connections())
            .acquire_timeout(Duration::from_secs(10))
            .connect(&backend.url(database))
            .await
            .map(|pool| Db { pool, backend })
            .map_err(DbError::from)
    }

    /// The engine.
    pub fn backend(&self) -> Backend {
        self.backend
    }

    /// Applies the migrations not applied yet.
    pub async fn migrate(&self) -> Result<(), DbError> {
        self.backend
            .migrator()
            .run(&self.pool)
            .await
            .map_err(DbError::from)
    }

    /// Checks that the database answers.
    pub async fn ping(&self) -> Result<(), DbError> {
        sqlx::query(self.sql("SELECT 1"))
            .execute(&self.pool)
            .await
            .map(drop)
            .map_err(DbError::from)
    }

    /// The statement in this engine's syntax. Tests check every statement
    /// they run for SQL only some engines accept (ADR 0004).
    fn sql(&self, statement: &'static str) -> &'static str {
        #[cfg(any(test, feature = "testkit"))]
        testkit::check_portable(statement);
        statement
    }

    /// Closes every connection; later calls fail.
    pub async fn close(&self) {
        self.pool.close().await;
    }

    /// How many live users exist.
    pub async fn count_users(&self) -> Result<i64, DbError> {
        sqlx::query_scalar(self.sql(concat!(
            "SELECT COUNT(*) FROM users",
            " WHERE deleted_at IS NULL",
        )))
        .fetch_one(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// How many enabled admins exist.
    pub async fn count_active_admins(&self) -> Result<i64, DbError> {
        sqlx::query_scalar(self.sql(concat!(
            "SELECT COUNT(*) FROM users WHERE role = 'admin' AND disabled = 0",
            " AND deleted_at IS NULL",
        )))
        .fetch_one(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// Creates a user and their personal workspace;
    /// [`DbError::Conflict`] when a live user has the email.
    pub async fn create_user(&self, new: &NewUser<'_>) -> Result<User, DbError> {
        self.create_user_joining(new, None, None).await
    }

    /// Creates a user and their personal workspace, and with them, as one
    /// write, an organization they own and the membership an invitation
    /// gives (docs/adr/0012-organization-details.md).
    /// [`DbError::Conflict`] when a live user has the email or a live
    /// workspace the organization's slug; [`DbError::Failed`] when the
    /// invitation cannot be used.
    pub async fn create_user_joining(
        &self,
        new: &NewUser<'_>,
        organization: Option<&NewOrganization<'_>>,
        invitation: Option<&Invitation>,
    ) -> Result<User, DbError> {
        let email = new.email.trim().to_lowercase();
        let created = async {
            let mut tx = self.pool.begin().await?;
            sqlx::query(self.sql(concat!(
                "INSERT INTO users (email, name, role, password_hash, created_at, updated_at",
                ", created_by, updated_by",
                ") VALUES ($1, $2, $3, $4, $5, $6",
                ", $7, $8",
                ")",
            )))
            .bind(&email)
            .bind(new.name.trim())
            .bind(new.role.as_str())
            .bind(new.password_hash)
            .bind(new.change.at)
            .bind(new.change.at)
            .bind(new.change.by)
            .bind(new.change.by)
            .execute(&mut *tx)
            .await?;
            if new.email_verified {
                Self::verify_email_in(self, &mut tx, &email, new.change.at).await?;
            }
            // Read back by the unique email: MySQL has no RETURNING.
            let row = sqlx::query_as::<_, UserRow>(self.sql(concat!(
                "SELECT ",
                user_columns!(),
                " FROM users WHERE email = $1",
                " AND deleted_at IS NULL",
            )))
            .bind(&email)
            .fetch_one(&mut *tx)
            .await?;
            self.keep_version(&mut tx, row.id, "created", &new.change)
                .await?;
            self.create_personal_workspace(&mut tx, row.id, &new.change)
                .await?;
            // What they make themselves is theirs.
            let theirs = Change {
                at: new.change.at,
                by: Some(row.id),
            };
            if let Some(organization) = organization {
                self.create_organization_in(&mut tx, organization, row.id, &theirs)
                    .await?;
            }
            if let Some(invitation) = invitation {
                let accepted = self
                    .accept_invitation_in(&mut tx, invitation, row.id, &theirs)
                    .await?;
                if !accepted {
                    return Err(sqlx::Error::RowNotFound);
                }
            }
            tx.commit().await.map(|()| User::from(row))
        };
        created.await.map_err(DbError::from)
    }

    /// A live user by ID.
    pub async fn user(&self, id: i64) -> Result<Option<User>, DbError> {
        sqlx::query_as::<_, UserRow>(self.sql(concat!(
            "SELECT ",
            user_columns!(),
            " FROM users WHERE id = $1",
            " AND deleted_at IS NULL",
        )))
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map(|row| row.map(User::from))
        .map_err(DbError::from)
    }

    /// A live user and their secrets, by email.
    pub async fn credentials_by_email(&self, email: &str) -> Result<Option<Credentials>, DbError> {
        sqlx::query_as::<_, CredentialsRow>(self.sql(concat!(
            "SELECT ",
            user_columns!(),
            ", password_hash, totp_secret, totp_last_step FROM users WHERE email = $1",
            " AND deleted_at IS NULL",
        )))
        .bind(email.trim().to_lowercase())
        .fetch_optional(&self.pool)
        .await
        .map(|row| row.map(Credentials::from))
        .map_err(DbError::from)
    }

    /// A live user and their secrets, by ID.
    pub async fn credentials(&self, id: i64) -> Result<Option<Credentials>, DbError> {
        sqlx::query_as::<_, CredentialsRow>(self.sql(concat!(
            "SELECT ",
            user_columns!(),
            ", password_hash, totp_secret, totp_last_step FROM users WHERE id = $1",
            " AND deleted_at IS NULL",
        )))
        .bind(id)
        .fetch_optional(&self.pool)
        .await
        .map(|row| row.map(Credentials::from))
        .map_err(DbError::from)
    }

    /// A page of live users, oldest first, and their total.
    pub async fn list_users(&self, limit: i64, offset: i64) -> Result<(Vec<User>, i64), DbError> {
        let rows = sqlx::query_as::<_, UserRow>(self.sql(concat!(
            "SELECT ",
            user_columns!(),
            " FROM users",
            " WHERE deleted_at IS NULL",
            " ORDER BY id LIMIT $1 OFFSET $2",
        )))
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await;
        let total = self.count_users().await;
        rows.map_err(DbError::from)
            .and_then(|rows| total.map(|total| (rows.into_iter().map(User::from).collect(), total)))
    }

    /// Applies `patch` to a live user; `None` when there is none.
    pub async fn update_user(
        &self,
        id: i64,
        patch: &UserPatch<'_>,
        change: &Change,
    ) -> Result<Option<User>, DbError> {
        let updated = async {
            let mut tx = self.pool.begin().await?;
            sqlx::query(self.sql(concat!(
                "UPDATE users SET name = COALESCE($1, name), role = COALESCE($2, role), \
                 disabled = COALESCE($3, disabled) WHERE id = $4",
                " AND deleted_at IS NULL",
            )))
            .bind(patch.name.map(str::trim))
            .bind(patch.role.map(Role::as_str))
            .bind(patch.disabled.map(flag))
            .bind(id)
            .execute(&mut *tx)
            .await?;
            self.touch(&mut tx, id, change).await?;
            self.keep_version(&mut tx, id, "updated", change).await?;
            tx.commit().await
        };
        // Read back: MySQL has no RETURNING, and counts only changed rows.
        match updated.await.map_err(DbError::from) {
            Ok(()) => self.user(id).await,
            Err(err) => Err(err),
        }
    }

    /// Deletes a live user and ends their sessions, and in the same write
    /// hands on the organizations they were the only Owner of (ADR 0012);
    /// `None` when there is no such live user.
    pub async fn delete_user(
        &self,
        id: i64,
        change: &Change,
    ) -> Result<Option<Succession>, DbError> {
        let deleted = async {
            let mut tx = self.pool.begin().await?;
            self.keep_version(&mut tx, id, "deleted", change).await?;
            let done = sqlx::query(self.sql(
                "UPDATE users SET deleted_at = $1, deleted_by = $2, deleted_id = id \
                 WHERE id = $3 AND deleted_at IS NULL",
            ))
            .bind(change.at)
            .bind(change.by)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            if done.rows_affected() == 0 {
                return Ok(None);
            }
            sqlx::query(self.sql("DELETE FROM sessions WHERE user_id = $1"))
                .bind(id)
                .execute(&mut *tx)
                .await?;
            let succession = self.hand_on_in(&mut tx, id, change).await?;
            tx.commit().await.map(|()| Some(succession))
        };
        deleted.await.map_err(DbError::from)
    }

    /// A page of deleted users, most recently deleted first, and their
    /// total.
    pub async fn list_deleted_users(
        &self,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<DeletedUser>, i64), DbError> {
        let rows = sqlx::query_as::<_, DeletedUserRow>(self.sql(concat!(
            "SELECT ",
            user_columns!(),
            ", deleted_at, deleted_by FROM users WHERE deleted_at IS NOT NULL \
             ORDER BY deleted_at DESC, id DESC LIMIT $1 OFFSET $2",
        )))
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await;
        let total =
            sqlx::query_scalar(self.sql("SELECT COUNT(*) FROM users WHERE deleted_at IS NOT NULL"))
                .fetch_one(&self.pool)
                .await
                .map_err(DbError::from);
        rows.map_err(DbError::from).and_then(|rows| {
            total.map(|total| (rows.into_iter().map(DeletedUser::from).collect(), total))
        })
    }

    /// Restores a deleted user; `None` when there is no such deleted user,
    /// [`DbError::Conflict`] when a live user has taken the email since.
    pub async fn restore_user(&self, id: i64, change: &Change) -> Result<Option<User>, DbError> {
        let restored = async {
            let mut tx = self.pool.begin().await?;
            let done = sqlx::query(self.sql(
                "UPDATE users SET deleted_at = NULL, deleted_by = NULL, deleted_id = 0 \
                 WHERE id = $1 AND deleted_at IS NOT NULL",
            ))
            .bind(id)
            .execute(&mut *tx)
            .await?;
            // A user who was not deleted is not restored, and gets no
            // version.
            let restored = done.rows_affected() > 0;
            if restored {
                self.touch(&mut tx, id, change).await?;
                self.keep_version(&mut tx, id, "restored", change).await?;
            }
            tx.commit().await.map(|()| restored)
        };
        match restored.await.map_err(DbError::from) {
            Ok(true) => self.user(id).await,
            Ok(false) => Ok(None),
            Err(err) => Err(err),
        }
    }

    /// Every version of a user, deleted or not, oldest first.
    pub async fn user_history(&self, id: i64) -> Result<Vec<UserVersion>, DbError> {
        sqlx::query_as::<_, UserVersion>(self.sql(
            "SELECT version, change_type, changed_at, changed_by, email, name, role, \
             totp_enabled, disabled FROM users_history WHERE user_id = $1 ORDER BY version",
        ))
        .bind(id)
        .fetch_all(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// Keeps the user's state after `change` as its next version. Inserts
    /// nothing when there is no such live user.
    async fn keep_version(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
        id: i64,
        kind: &str,
        change: &Change,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(self.sql(concat!(
            "INSERT INTO users_history (user_id, version, change_type, changed_at, changed_by, \
             email, name, role, totp_enabled, disabled) \
             SELECT id, (SELECT COALESCE(MAX(version), 0) + 1 FROM users_history WHERE user_id = $1), \
             $2, $3, $4, email, name, role, totp_enabled, disabled FROM users WHERE id = $5",
            " AND deleted_at IS NULL",
        )))
        .bind(id)
        .bind(kind)
        .bind(change.at)
        .bind(change.by)
        .bind(id)
        .execute(&mut **tx)
        .await
        .map(drop)
    }

    /// Records when, and by whom, a user last changed.
    async fn touch(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
        id: i64,
        change: &Change,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(self.sql(concat!(
            "UPDATE users SET updated_at = $1",
            ", updated_by = $2 WHERE id = $3",
        )))
        .bind(change.at)
        .bind(change.by)
        .bind(id)
        .execute(&mut **tx)
        .await
        .map(drop)
    }

    /// Sets a live user's password hash.
    pub async fn set_password(
        &self,
        id: i64,
        password_hash: &str,
        change: &Change,
    ) -> Result<(), DbError> {
        let set = async {
            let mut tx = self.pool.begin().await?;
            sqlx::query(self.sql(concat!(
                "UPDATE users SET password_hash = $1 WHERE id = $2",
                " AND deleted_at IS NULL",
            )))
            .bind(password_hash)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            self.touch(&mut tx, id, change).await?;
            // The version says when and by whom; the hash is never kept.
            self.keep_version(&mut tx, id, "updated", change).await?;
            tx.commit().await
        };
        set.await.map_err(DbError::from)
    }

    /// Sets or clears a live user's TOTP secret and whether it is on.
    pub async fn set_totp(
        &self,
        id: i64,
        secret: Option<&str>,
        enabled: bool,
        change: &Change,
    ) -> Result<(), DbError> {
        let set = async {
            let mut tx = self.pool.begin().await?;
            sqlx::query(self.sql(concat!(
                "UPDATE users SET totp_secret = $1, totp_enabled = $2, totp_last_step = NULL \
                 WHERE id = $3",
                " AND deleted_at IS NULL",
            )))
            .bind(secret)
            .bind(flag(enabled))
            .bind(id)
            .execute(&mut *tx)
            .await?;
            self.touch(&mut tx, id, change).await?;
            self.keep_version(&mut tx, id, "updated", change).await?;
            tx.commit().await
        };
        set.await.map_err(DbError::from)
    }

    /// step was already recorded, which means the code was replayed.
    pub async fn use_totp_step(&self, id: i64, step: i64) -> Result<bool, DbError> {
        sqlx::query(self.sql(
            "UPDATE users SET totp_last_step = $1 \
             WHERE id = $2 AND (totp_last_step IS NULL OR totp_last_step < $3)",
        ))
        .bind(step)
        .bind(id)
        .bind(step)
        .execute(&self.pool)
        .await
        .map(|done| done.rows_affected() > 0)
        .map_err(DbError::from)
    }

    /// Records a successful login.
    pub async fn record_login(&self, id: i64, now: i64) -> Result<(), DbError> {
        sqlx::query(self.sql("UPDATE users SET last_login_at = $1 WHERE id = $2"))
            .bind(now)
            .bind(id)
            .execute(&self.pool)
            .await
            .map(drop)
            .map_err(DbError::from)
    }

    /// Creates a session.
    pub async fn create_session(&self, new: &NewSession<'_>) -> Result<(), DbError> {
        sqlx::query(self.sql(
            "INSERT INTO sessions (token_hash, user_id, csrf_token, mfa_pending, created_at, \
             expires_at, last_seen_at, ip, user_agent) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        ))
        .bind(new.token_hash)
        .bind(new.user_id)
        .bind(new.csrf_token)
        .bind(flag(new.mfa_pending))
        .bind(new.now)
        .bind(new.expires_at)
        .bind(new.now)
        .bind(new.ip)
        .bind(new.user_agent)
        .execute(&self.pool)
        .await
        .map(drop)
        .map_err(DbError::from)
    }

    /// The session with this token hash, unless it expired by `now`.
    pub async fn session(&self, token_hash: &str, now: i64) -> Result<Option<Session>, DbError> {
        sqlx::query_as::<_, SessionRow>(self.sql(
            "SELECT token_hash, user_id, csrf_token, mfa_pending, created_at, expires_at FROM sessions \
             WHERE token_hash = $1 AND expires_at > $2",
        ))
        .bind(token_hash)
        .bind(now)
        .fetch_optional(&self.pool)
        .await
        .map(|row| row.map(session))
        .map_err(DbError::from)
    }

    /// Slides a session's expiry forward and marks the TOTP step done.
    pub async fn refresh_session(
        &self,
        token_hash: &str,
        now: i64,
        expires_at: i64,
    ) -> Result<(), DbError> {
        sqlx::query(self.sql(
            "UPDATE sessions SET last_seen_at = $1, expires_at = $2, mfa_pending = 0 \
             WHERE token_hash = $3",
        ))
        .bind(now)
        .bind(expires_at)
        .bind(token_hash)
        .execute(&self.pool)
        .await
        .map(drop)
        .map_err(DbError::from)
    }

    /// Ends one session.
    pub async fn delete_session(&self, token_hash: &str) -> Result<(), DbError> {
        sqlx::query(self.sql("DELETE FROM sessions WHERE token_hash = $1"))
            .bind(token_hash)
            .execute(&self.pool)
            .await
            .map(drop)
            .map_err(DbError::from)
    }

    /// Ends every session of a user except `keep` (a token hash), if given.
    pub async fn delete_user_sessions(
        &self,
        user_id: i64,
        keep: Option<&str>,
    ) -> Result<u64, DbError> {
        sqlx::query(
            self.sql("DELETE FROM sessions WHERE user_id = $1 AND token_hash <> COALESCE($2, '')"),
        )
        .bind(user_id)
        .bind(keep)
        .execute(&self.pool)
        .await
        .map(|done| done.rows_affected())
        .map_err(DbError::from)
    }

    /// Removes sessions that expired by `now`.
    pub async fn delete_expired_sessions(&self, now: i64) -> Result<u64, DbError> {
        sqlx::query(self.sql("DELETE FROM sessions WHERE expires_at <= $1"))
            .bind(now)
            .execute(&self.pool)
            .await
            .map(|done| done.rows_affected())
            .map_err(DbError::from)
    }

    /// Marks the live user with this email confirmed, inside a write.
    async fn verify_email_in(
        &self,
        tx: &mut sqlx::Transaction<'static, sqlx::Any>,
        email: &str,
        at: i64,
    ) -> Result<(), sqlx::Error> {
        sqlx::query(self.sql(concat!(
            "UPDATE users SET email_verified_at = $1 WHERE email = $2",
            " AND deleted_at IS NULL",
        )))
        .bind(at)
        .bind(email)
        .execute(&mut **tx)
        .await
        .map(drop)
    }

    /// Marks a user's email confirmed, if it was not already.
    pub async fn set_email_verified(&self, id: i64, at: i64) -> Result<(), DbError> {
        sqlx::query(self.sql(
            "UPDATE users SET email_verified_at = $1 WHERE id = $2 AND email_verified_at IS NULL",
        ))
        .bind(at)
        .bind(id)
        .execute(&self.pool)
        .await
        .map(drop)
        .map_err(DbError::from)
    }

    /// Stores a link token for `purpose` (`reset` or `verify`).
    pub async fn create_email_token(
        &self,
        token_hash: &str,
        user_id: i64,
        purpose: &str,
        now: i64,
        expires_at: i64,
    ) -> Result<(), DbError> {
        sqlx::query(self.sql(
            "INSERT INTO email_tokens (token_hash, user_id, purpose, created_at, expires_at) \
             VALUES ($1, $2, $3, $4, $5)",
        ))
        .bind(token_hash)
        .bind(user_id)
        .bind(purpose)
        .bind(now)
        .bind(expires_at)
        .execute(&self.pool)
        .await
        .map(drop)
        .map_err(DbError::from)
    }

    /// Uses a link token once: the user it was for, or `None` when it is
    /// unknown, for another purpose, used or expired.
    pub async fn use_email_token(
        &self,
        token_hash: &str,
        purpose: &str,
        now: i64,
    ) -> Result<Option<i64>, DbError> {
        let used = sqlx::query(self.sql(
            "UPDATE email_tokens SET used_at = $1 WHERE token_hash = $2 AND purpose = $3 \
             AND used_at IS NULL AND expires_at > $4",
        ))
        .bind(now)
        .bind(token_hash)
        .bind(purpose)
        .bind(now)
        .execute(&self.pool)
        .await
        .map_err(DbError::from);
        match used {
            Ok(done) if done.rows_affected() == 1 => sqlx::query_scalar(
                self.sql("SELECT user_id FROM email_tokens WHERE token_hash = $1"),
            )
            .bind(token_hash)
            .fetch_optional(&self.pool)
            .await
            .map_err(DbError::from),
            Ok(_) => Ok(None),
            Err(err) => Err(err),
        }
    }

    /// Makes a token and answers it as listed.
    pub async fn create_api_token(&self, new: &NewApiToken<'_>) -> Result<ApiToken, DbError> {
        let inserted = sqlx::query(self.sql(
            "INSERT INTO api_tokens (user_id, name, token_hash, prefix, created_at, updated_at, \
             expires_at) VALUES ($1, $2, $3, $4, $5, $6, $7)",
        ))
        .bind(new.user_id)
        .bind(new.name)
        .bind(new.token_hash)
        .bind(new.prefix)
        .bind(new.now)
        .bind(new.now)
        .bind(new.expires_at)
        .execute(&self.pool)
        .await
        .map_err(DbError::from);
        match inserted {
            Ok(_) => sqlx::query_as::<_, ApiToken>(self.sql(
                "SELECT t.id, t.user_id, u.email AS user_email, t.name, t.prefix, t.created_at, \
                 t.last_used_at, t.expires_at FROM api_tokens t JOIN users u ON u.id = t.user_id \
                 WHERE t.token_hash = $1",
            ))
            .bind(new.token_hash)
            .fetch_one(&self.pool)
            .await
            .map_err(DbError::from),
            Err(err) => Err(err),
        }
    }

    /// Tokens not revoked, newest first: one user's, or everyone's.
    pub async fn list_api_tokens(&self, user_id: Option<i64>) -> Result<Vec<ApiToken>, DbError> {
        sqlx::query_as::<_, ApiToken>(self.sql(
            "SELECT t.id, t.user_id, u.email AS user_email, t.name, t.prefix, t.created_at, \
             t.last_used_at, t.expires_at FROM api_tokens t JOIN users u ON u.id = t.user_id \
             WHERE t.revoked_at IS NULL AND t.user_id = COALESCE($1, t.user_id) ORDER BY t.id DESC",
        ))
        .bind(user_id)
        .fetch_all(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// Revokes a token, one user's (`user_id`) or anyone's (`None`);
    /// `false` when there is no such token in use.
    pub async fn revoke_api_token(
        &self,
        id: i64,
        user_id: Option<i64>,
        change: &Change,
    ) -> Result<bool, DbError> {
        sqlx::query(self.sql(
            "UPDATE api_tokens SET revoked_at = $1, updated_at = $2, revoked_by = $3 \
             WHERE id = $4 AND user_id = COALESCE($5, user_id) AND revoked_at IS NULL",
        ))
        .bind(change.at)
        .bind(change.at)
        .bind(change.by)
        .bind(id)
        .bind(user_id)
        .execute(&self.pool)
        .await
        .map(|done| done.rows_affected() > 0)
        .map_err(DbError::from)
    }

    /// The token in use with this hash at `now`: its ID, owner and last use.
    pub async fn api_token(
        &self,
        token_hash: &str,
        now: i64,
    ) -> Result<Option<(i64, i64, Option<i64>)>, DbError> {
        sqlx::query_as::<_, (i64, i64, Option<i64>)>(self.sql(
            "SELECT id, user_id, last_used_at FROM api_tokens WHERE token_hash = $1 \
             AND revoked_at IS NULL AND (expires_at IS NULL OR expires_at > $2)",
        ))
        .bind(token_hash)
        .bind(now)
        .fetch_optional(&self.pool)
        .await
        .map_err(DbError::from)
    }

    /// Records a token's use.
    pub async fn touch_api_token(&self, id: i64, now: i64) -> Result<(), DbError> {
        sqlx::query(self.sql("UPDATE api_tokens SET last_used_at = $1 WHERE id = $2"))
            .bind(now)
            .bind(id)
            .execute(&self.pool)
            .await
            .map(drop)
            .map_err(DbError::from)
    }

    /// Records an event.
    pub async fn record_event(&self, event: &NewEvent<'_>) -> Result<(), DbError> {
        sqlx::query(self.sql(
            "INSERT INTO audit_events (created_at, created_by, created_by_email, action, target, ip, \
             workspace_id, detail, token_name) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        ))
        .bind(event.at)
        .bind(
            event
                .actor
                .map(|user| user.id)
                .or(event.token.map(|(id, _)| token_actor(id))),
        )
        .bind(event.actor.map(|user| user.email.as_str()))
        .bind(event.action)
        .bind(event.target)
        .bind(event.ip)
        .bind(event.workspace_id)
        .bind(event.detail)
        .bind(event.token.map(|(_, name)| name))
        .execute(&self.pool)
        .await
        .map(drop)
        .map_err(DbError::from)
    }

    /// A page of events, newest first, and how many there are.
    pub async fn list_events(&self, limit: i64, offset: i64) -> Result<(Vec<Event>, i64), DbError> {
        let rows = sqlx::query_as::<_, Event>(self.sql(
            "SELECT id, created_at, created_by, created_by_email, token_name, action, target, ip \
             FROM audit_events \
             ORDER BY id DESC LIMIT $1 OFFSET $2",
        ))
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await;
        let total = sqlx::query_scalar(self.sql("SELECT COUNT(*) FROM audit_events"))
            .fetch_one(&self.pool)
            .await
            .map_err(DbError::from);
        rows.map_err(DbError::from)
            .and_then(|rows| total.map(|total| (rows, total)))
    }

    /// A page of the events of one workspace, newest first, and how many
    /// there are. Events of other workspaces, and those of none, are never
    /// among them.
    pub async fn list_activity(
        &self,
        workspace_id: i64,
        limit: i64,
        offset: i64,
    ) -> Result<(Vec<Activity>, i64), DbError> {
        let rows = sqlx::query_as::<_, Activity>(self.sql(
            "SELECT id, created_at, created_by, created_by_email, token_name, action, target, detail \
             FROM audit_events WHERE workspace_id = $1 ORDER BY id DESC LIMIT $2 OFFSET $3",
        ))
        .bind(workspace_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(&self.pool)
        .await;
        let total = sqlx::query_scalar(
            self.sql("SELECT COUNT(*) FROM audit_events WHERE workspace_id = $1"),
        )
        .bind(workspace_id)
        .fetch_one(&self.pool)
        .await
        .map_err(DbError::from);
        rows.map_err(DbError::from)
            .and_then(|rows| total.map(|total| (rows, total)))
    }

    /// Deletes, for good, the events recorded before `before`; how many
    /// (docs/adr/0028-audit-retention.md).
    pub async fn delete_events_before(&self, before: i64) -> Result<u64, DbError> {
        sqlx::query(self.sql("DELETE FROM audit_events WHERE created_at < $1"))
            .bind(before)
            .execute(&self.pool)
            .await
            .map(|done| done.rows_affected())
            .map_err(DbError::from)
    }

    /// Clears the client address of the events recorded before `before`,
    /// keeping the events; how many were cleared.
    pub async fn clear_event_ips_before(&self, before: i64) -> Result<u64, DbError> {
        sqlx::query(
            self.sql("UPDATE audit_events SET ip = NULL WHERE created_at < $1 AND ip IS NOT NULL"),
        )
        .bind(before)
        .execute(&self.pool)
        .await
        .map(|done| done.rows_affected())
        .map_err(DbError::from)
    }
}

mod abuse;
pub use abuse::{BlockedHost, BlockedHostVersion, Takedown, TakedownVersion};
mod clicks;
pub use clicks::{Click, DayClicks, HostClicks, MAX_HOSTS_PER_DAY};
mod links;
pub use links::{
    Imported, Link, LinkDefaults, LinkPatch, LinkTarget, LinkVersion, NewLink, Workspace,
    WorkspaceKind, WorkspaceRole,
};

mod shared;
pub use shared::{Installed, SsoPending};
mod summary;
pub use summary::TopLink;
mod tags;
pub use tags::{Tag, TagVersion};
mod visits;
pub use visits::{
    CityClicks, Dimension, MAX_VISITS_PER_DAY, NewVisit, ScreenClicks, Share, Visit, VisitRange,
};

mod organization_tokens;
pub use organization_tokens::{NewOrganizationToken, OrganizationToken};

mod organizations;
pub use organizations::{
    Appointment, DeletedWorkspace, Invitation, Logo, Member, MemberVersion, NewInvitation,
    NewOrganization, Organization, OrganizationPatch, Resend, SEND_FAILED, SEND_LINK, SEND_PENDING,
    SEND_SENT, Succession, WorkspaceVersion,
};

#[cfg(any(test, feature = "testkit"))]
pub mod testkit;

#[cfg(test)]
mod tests;
