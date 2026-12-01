// SPDX-License-Identifier: AGPL-3.0-or-later

//! The first-run setup (docs/SETUP_WIZARD.md): the checks behind every step
//! and the install itself, shared by the browser wizard (`hywarp-http`) and
//! the terminal wizard (the `hywarp` binary), so both ask the same questions
//! with the same validation.
//!
//! Install connects, migrates and creates the first admin before it writes
//! `.env`, so a failure at any point leaves no configuration behind and the
//! wizard starts again.

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::net::IpAddr;
use std::path::Path;

use hywarp_config::DatabaseKind;
use hywarp_config::{Config, Database, PublicUrl, Secret};
use hywarp_db::{Db, DbError, NewUser, Role};

/// Per-field messages, keyed by the field names of docs/API.md.
pub type FieldErrors = BTreeMap<&'static str, String>;

fn one(field: &'static str, message: impl Into<String>) -> FieldErrors {
    FieldErrors::from([(field, message.into())])
}

/// Step 2: where the server listens and how users reach it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServerAnswers {
    /// What users type.
    pub public_url: PublicUrl,
    /// The address to listen on.
    pub bind_host: IpAddr,
    /// The port to listen on.
    pub port: u16,
    /// Whether a reverse proxy is in front.
    pub behind_proxy: bool,
}

/// Checks step 2.
pub fn check_server(
    public_url: &str,
    bind_host: &str,
    port: i64,
    behind_proxy: bool,
) -> Result<ServerAnswers, FieldErrors> {
    let mut errors = FieldErrors::new();
    let public_url = PublicUrl::parse(public_url.trim())
        .map_err(|err| errors.insert("public_url", format!("The public URL {err}.")))
        .ok();
    let bind_host = bind_host
        .trim()
        .parse()
        .map_err(|_| {
            errors.insert(
                "bind_host",
                "Enter an IP address, such as 0.0.0.0 or 127.0.0.1.".into(),
            )
        })
        .ok();
    let port = u16::try_from(port)
        .ok()
        .filter(|p| *p != 0)
        .ok_or_else(|| errors.insert("port", "Use a port between 1 and 65535.".into()))
        .ok();
    match (public_url, bind_host, port) {
        (Some(public_url), Some(bind_host), Some(port)) => Ok(ServerAnswers {
            public_url,
            bind_host,
            port,
            behind_proxy,
        }),
        _ => Err(errors),
    }
}

/// The database kinds the wizards offer, for error messages.
pub const DATABASE_KINDS: &str = concat!("postgres, ", "sqlite");

/// A server URL for `kind`, or `wrong` when it names another engine.
fn on_server(
    target: &str,
    home: &Path,
    kind: DatabaseKind,
    wrong: &str,
) -> Result<Database, String> {
    Database::parse(target, home).and_then(|db| {
        (db.kind() == kind)
            .then_some(db)
            .ok_or_else(|| wrong.to_string())
    })
}

/// Step 3: checks the database answer and that it really connects.
/// `target` is a file path for `sqlite`, a server URL for the others.
pub async fn check_database(
    kind: &str,
    target: &str,
    home: &Path,
) -> Result<Database, FieldErrors> {
    let target = target.trim();
    let (field, parsed) = match kind {
        "postgres" => (
            "url",
            on_server(
                target,
                home,
                DatabaseKind::Postgres,
                "Start the URL with postgres:// or postgresql://.",
            ),
        ),
        "sqlite" => (
            "path",
            Database::sqlite(Path::new(target), home).map_err(|_| "Enter a file path.".to_string()),
        ),
        _ => return Err(one("kind", format!("Choose one of: {DATABASE_KINDS}."))),
    };
    let database = parsed.map_err(|err| one(field, err))?;
    // Opening the pool opens and checks a first connection.
    match Db::connect(&database).await {
        Ok(db) => {
            db.close().await;
            Ok(database)
        }
        Err(err) => Err(one(
            field,
            format!("Could not connect: {}", connect_message(&err)),
        )),
    }
}

/// The driver's message without the `database error: ` prefix.
fn connect_message(err: &DbError) -> String {
    let text = err.to_string();
    text.strip_prefix("database error: ")
        .unwrap_or(&text)
        .to_string()
}

/// Step 4: the first admin account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdminAnswers {
    /// Display name.
    pub name: String,
    /// Email, lower-cased.
    pub email: String,
    /// The password, until install hashes it.
    pub password: Secret,
}

/// Whether `email` looks deliverable: one `@`, something either side, a dot
/// in the domain, no spaces, at most 254 characters.
pub fn check_email(email: &str) -> Result<String, String> {
    let email = email.trim().to_lowercase();
    let valid = email.len() <= 254
        && !email.contains(char::is_whitespace)
        && email.split_once('@').is_some_and(|(local, domain)| {
            !local.is_empty()
                && !domain.contains('@')
                && domain.split('.').count() >= 2
                && domain.split('.').all(|label| !label.is_empty())
        });
    if valid {
        Ok(email)
    } else {
        Err("Enter a valid email address.".into())
    }
}

/// A display name: 1 to 100 characters once trimmed.
pub fn check_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 100 {
        Err("Use 1 to 100 characters.".into())
    } else {
        Ok(name.to_string())
    }
}

/// Checks step 4.
pub fn check_admin(name: &str, email: &str, password: &str) -> Result<AdminAnswers, FieldErrors> {
    let mut errors = FieldErrors::new();
    let name = check_name(name)
        .map_err(|err| errors.insert("name", err))
        .ok();
    let email = check_email(email)
        .map_err(|err| errors.insert("email", err))
        .ok();
    let policy = hywarp_auth::check_password_policy(password)
        .map_err(|err| errors.insert("password", err))
        .ok();
    match (name, email, policy) {
        (Some(name), Some(email), Some(())) => Ok(AdminAnswers {
            name,
            email,
            password: Secret::new(password),
        }),
        _ => Err(errors),
    }
}

/// Everything the wizard collected.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answers {
    /// Step 2.
    pub server: Option<ServerAnswers>,
    /// Step 3.
    pub database: Option<Database>,
    /// Step 4.
    pub admin: Option<AdminAnswers>,
}

/// What step 5 shows: every answer, passwords masked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Review {
    /// `PUBLIC_URL`.
    pub public_url: String,
    /// `BIND_HOST`.
    pub bind_host: String,
    /// `PORT`.
    pub port: u16,
    /// `BEHIND_PROXY`.
    pub behind_proxy: bool,
    /// `DATABASE_URL`, masked.
    pub database: String,
    /// The admin's email.
    pub admin_email: String,
}

impl Answers {
    /// The review, once every step is answered.
    pub fn review(&self) -> Option<Review> {
        let (server, database, admin) = (
            self.server.as_ref()?,
            self.database.as_ref()?,
            self.admin.as_ref()?,
        );
        Some(Review {
            public_url: server.public_url.as_str().to_string(),
            bind_host: server.bind_host.to_string(),
            port: server.port,
            behind_proxy: server.behind_proxy,
            database: database.masked(),
            admin_email: admin.email.clone(),
        })
    }
}

/// Why install failed. The message is safe to show the operator.
#[derive(Debug, PartialEq, Eq)]
pub enum InstallError {
    /// A step is not answered yet.
    Incomplete,
    /// The admin's email exists in this database already.
    EmailTaken,
    /// Anything else, with what was being done.
    Failed(String),
}

impl std::fmt::Display for InstallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            InstallError::Incomplete => f.write_str("Every step must be answered first."),
            InstallError::EmailTaken => {
                f.write_str("That email already has an account in this database.")
            }
            InstallError::Failed(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for InstallError {}

fn failed(action: &'static str) -> impl FnOnce(String) -> InstallError {
    move |message| {
        InstallError::Failed(format!(
            "Cannot {action}: {}.",
            message.trim_end_matches('.')
        ))
    }
}

/// What an install made.
#[derive(Debug)]
pub struct Install {
    /// The configuration written and read back.
    pub config: Config,
    /// The open database.
    pub db: Db,
    /// The database had an admin already, made by another server's install
    /// (docs/adr/0024-several-instances.md): this one joined it and
    /// created no account.
    pub joined: bool,
}

/// Migrates the database, creates the admin unless it has one already,
/// then writes `.env` in `home` and loads it back with `env` on top, as a
/// normal start would.
pub async fn install(
    home: &Path,
    env: &HashMap<String, String>,
    answers: &Answers,
    now: i64,
) -> Result<Install, InstallError> {
    let (Some(server), Some(database), Some(admin)) =
        (&answers.server, &answers.database, &answers.admin)
    else {
        return Err(InstallError::Incomplete);
    };
    let db = Db::connect(database)
        .await
        .map_err(|err| failed("connect to the database")(err.to_string()))?;
    let created = create_admin(&db, admin, now).await;
    let written = created.and_then(|joined| {
        hywarp_config::write_env(
            home,
            &[
                ("DATABASE_URL", database.url().expose().to_string()),
                ("PUBLIC_URL", server.public_url.as_str().to_string()),
                ("BIND_HOST", server.bind_host.to_string()),
                ("PORT", server.port.to_string()),
                ("BEHIND_PROXY", server.behind_proxy.to_string()),
            ],
        )
        .map_err(|err| failed("write .env")(err.to_string()))
        .map(|_| joined)
    });
    let loaded = written.and_then(|joined| {
        hywarp_config::load(home, env)
            .map_err(|err| failed("read .env back")(err.to_string()))
            .and_then(|config| {
                config.ok_or(InstallError::Failed(
                    "cannot read .env back: it is empty".into(),
                ))
            })
            .map(|config| (config, joined))
    });
    match loaded {
        Ok((config, joined)) => Ok(Install { config, db, joined }),
        Err(err) => {
            db.close().await;
            Err(err)
        }
    }
}

/// Creates the admin, or finds that another server's install made one
/// first: `true` then.
async fn create_admin(db: &Db, admin: &AdminAnswers, now: i64) -> Result<bool, InstallError> {
    // Hashing only fails without system randomness; its error shares the
    // migration's path out.
    let hash = db
        .migrate()
        .await
        .map_err(|err| failed("migrate the database")(err.to_string()))
        .and_then(|()| {
            hywarp_auth::hash_password(admin.password.expose())
                .ok()
                .ok_or(InstallError::Failed("cannot hash the password".into()))
        })?;
    let new = NewUser {
        email: &admin.email,
        name: &admin.name,
        role: Role::Admin,
        password_hash: &hash,
        change: hywarp_db::Change { at: now, by: None },
        email_verified: true,
    };
    match db.install(&new).await {
        Ok(installed) => Ok(installed == hywarp_db::Installed::Joined),
        Err(DbError::Conflict) => Err(InstallError::EmailTaken),
        Err(err) => Err(failed("create the admin")(err.to_string())),
    }
}

#[cfg(test)]
mod tests;
