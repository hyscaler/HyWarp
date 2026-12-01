// SPDX-License-Identifier: AGPL-3.0-or-later

//! Fresh, migrated databases for tests (docs/TESTING.md): a SQLite file in
//! a temporary folder.
//! When `HYWARP_TEST_POSTGRES_URL`, `HYWARP_TEST_MYSQL_URL` or
//! `HYWARP_TEST_MARIADB_URL` names a server (`scripts/test-db.sh up`), also a
//! new database on it per call.

use std::path::Path;

use hywarp_config::Database;

use crate::Db;

/// The variable naming the PostgreSQL server for tests.
pub const POSTGRES_ENV: &str = "HYWARP_TEST_POSTGRES_URL";

/// A migrated test database and what keeps it alive.
#[derive(Debug)]
pub struct TestDb {
    /// The open, migrated database.
    pub db: Db,
    /// Where it is.
    pub database: Database,
    /// The SQLite file's folder, removed on drop.
    pub dir: tempfile::TempDir,
}

/// A migrated SQLite database in a new temporary folder.
pub async fn sqlite() -> TestDb {
    let dir = tempfile::tempdir().unwrap_or_else(|err| unreachable!("no temp folder: {err}"));
    let database = Database::sqlite(Path::new("test.db"), dir.path())
        .unwrap_or_else(|err| unreachable!("{err}"));
    open(database, dir).await
}

/// A migrated, empty PostgreSQL database, or `None` without a server.
pub async fn postgres() -> Option<TestDb> {
    on_server(POSTGRES_ENV, true).await
}

/// A new PostgreSQL database with nothing in it, not even the migrations,
/// or `None` without a server: for servers that start on it together.
pub async fn postgres_empty() -> Option<TestDb> {
    on_server(POSTGRES_ENV, false).await
}

/// Every engine available: SQLite always, the servers when configured.
pub async fn all() -> Vec<TestDb> {
    let mut dbs = vec![sqlite().await];
    dbs.extend(postgres().await);
    dbs
}

/// A new database on the server the variable `env` names, migrated when
/// `migrated`, or `None` when the variable is not set.
async fn on_server(env: &str, migrated: bool) -> Option<TestDb> {
    let server = std::env::var(env).ok()?;
    let dir = tempfile::tempdir().unwrap_or_else(|err| unreachable!("no temp folder: {err}"));
    let name = format!("hywarp_test_{}", unique());
    let database = |url: &str| {
        Database::parse(url, dir.path()).unwrap_or_else(|err| unreachable!("{env} {err}"))
    };
    let admin = Db::connect(&database(&server))
        .await
        .unwrap_or_else(|err| unreachable!("{err}"));
    static SWEPT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if !SWEPT.swap(true, std::sync::atomic::Ordering::SeqCst) {
        sweep(&admin).await;
    }
    // Test code only: the name is generated above, never input.
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE DATABASE {name}")))
        .execute(&admin.pool)
        .await
        .unwrap_or_else(|err| unreachable!("{err}"));
    admin.close().await;
    let (base, _) = server.rsplit_once('/').unwrap_or((&server, ""));
    let database = database(&format!("{base}/{name}"));
    if migrated {
        return Some(open(database, dir).await);
    }
    let db = Db::connect(&database)
        .await
        .unwrap_or_else(|err| unreachable!("{err}"));
    Some(TestDb { db, database, dir })
}

/// How old a test database may get before a later run drops it: no test
/// process lives this long, so nothing still uses one this old.
const STALE_NANOS: u128 = 30 * 60 * 1_000_000_000;

/// Drops the test databases earlier runs left on the server. Tests never
/// drop their own (a database cannot be dropped while the test's pool is
/// open), so without this they pile up until the server runs out of room.
/// Best effort: a failure here leaves the old databases for the next run.
async fn sweep(admin: &Db) {
    let Ok(names) = sqlx::query_scalar::<_, String>(
        "SELECT CAST(datname AS TEXT) FROM pg_database WHERE datname LIKE 'hywarp_test_%'",
    )
    .fetch_all(&admin.pool)
    .await
    else {
        return;
    };
    let now = nanos();
    for name in names {
        if is_stale(&name, now) {
            // Test code only: `is_stale` allowed digits and `_` alone.
            let drop = format!("DROP DATABASE IF EXISTS {name} WITH (FORCE)");
            let _ = sqlx::query(sqlx::AssertSqlSafe(drop))
                .execute(&admin.pool)
                .await;
        }
    }
}

/// Whether `name` is one of ours (`hywarp_test_<pid>_<nanos>_<n>`, digits
/// only) made more than `STALE_NANOS` before `now`.
fn is_stale(name: &str, now: u128) -> bool {
    let Some(rest) = name.strip_prefix("hywarp_test_") else {
        return false;
    };
    if !rest.bytes().all(|b| b.is_ascii_digit() || b == b'_') {
        return false;
    }
    match rest.split('_').nth(1).and_then(|n| n.parse::<u128>().ok()) {
        Some(made) => now.saturating_sub(made) > STALE_NANOS,
        None => false,
    }
}

fn nanos() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default()
}

/// A name no other test database has: tests run at once, and the clock
/// alone can repeat.
fn unique() -> String {
    static COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    format!("{}_{}_{n}", std::process::id(), nanos())
}

async fn open(database: Database, dir: tempfile::TempDir) -> TestDb {
    let db = Db::connect(&database)
        .await
        .unwrap_or_else(|err| unreachable!("{err}"));
    db.migrate()
        .await
        .unwrap_or_else(|err| unreachable!("{err}"));
    TestDb { db, database, dir }
}

impl Db {
    /// Runs a fixed statement, for tests that break a database on purpose.
    pub async fn execute_raw_for_tests(&self, sql: &'static str) {
        sqlx::query(sql)
            .execute(&self.pool)
            .await
            .unwrap_or_else(|err| unreachable!("{sql}: {err}"));
    }

    /// Reads one text value, which may be `NULL`, with a fixed statement,
    /// for tests of a column no query answers.
    pub async fn text_for_tests(&self, sql: &'static str) -> Option<String> {
        sqlx::query_scalar(sql)
            .fetch_one(&self.pool)
            .await
            .unwrap_or_else(|err| unreachable!("{sql}: {err}"))
    }

    /// Reads the text value of every row a fixed statement answers, for
    /// tests of a column no query answers.
    pub async fn texts_for_tests(&self, sql: &'static str) -> Vec<String> {
        sqlx::query_scalar(sql)
            .fetch_all(&self.pool)
            .await
            .unwrap_or_else(|err| unreachable!("{sql}: {err}"))
    }
}

/// Fails a test that runs SQL only some engines accept (ADR 0004), or whose
/// parameters are not `$1`, `$2`, ... in order, each once: MySQL binds `?`
/// by position.
pub fn check_portable(sql: &str) {
    const ENGINE_ONLY: [&str; 16] = [
        "`",
        "AUTOINCREMENT",
        "SERIAL",
        "ILIKE",
        "::",
        "NOW()",
        "LIMIT ?",
        "IFNULL",
        "INSERT OR",
        "ON DUPLICATE",
        "ON CONFLICT",
        "RANDOM()",
        "RAND()",
        "RETURNING",
        "TRUE",
        "FALSE",
    ];
    for token in ENGINE_ONLY {
        assert!(!sql.contains(token), "{token} in {sql}");
    }
    let numbers: Vec<usize> = sql
        .split('$')
        .skip(1)
        .map(|rest| {
            let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
            digits
                .parse()
                .unwrap_or_else(|_| unreachable!("a $ without a number in {sql}"))
        })
        .collect();
    assert_eq!(
        numbers,
        (1..=numbers.len()).collect::<Vec<_>>(),
        "parameters out of order in {sql}"
    );
}

#[cfg(test)]
#[test]
fn only_old_test_databases_are_stale() {
    let now = 10 * STALE_NANOS;
    let old = now - STALE_NANOS - 1;
    let young = now - STALE_NANOS;
    assert!(is_stale(&format!("hywarp_test_42_{old}_0"), now));
    assert!(!is_stale(&format!("hywarp_test_42_{young}_0"), now));
    assert!(!is_stale(&format!("other_test_42_{old}_0"), now));
    assert!(!is_stale(&format!("hywarp_test_42_{old}_0; DROP"), now));
    assert!(!is_stale("hywarp_test_42", now));
    assert!(!is_stale("hywarp_test_42_x_0", now));
    assert!(nanos() > 0);
}
