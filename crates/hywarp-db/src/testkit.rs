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
    on_server(POSTGRES_ENV).await
}

/// Every engine available: SQLite always, the servers when configured.
pub async fn all() -> Vec<TestDb> {
    let mut dbs = vec![sqlite().await];
    dbs.extend(postgres().await);
    dbs
}

/// A new database on the server the variable `env` names, migrated, or
/// `None` when the variable is not set.
async fn on_server(env: &str) -> Option<TestDb> {
    let server = std::env::var(env).ok()?;
    let dir = tempfile::tempdir().unwrap_or_else(|err| unreachable!("no temp folder: {err}"));
    let name = format!("hywarp_test_{}", unique());
    let database = |url: &str| {
        Database::parse(url, dir.path()).unwrap_or_else(|err| unreachable!("{env} {err}"))
    };
    let admin = Db::connect(&database(&server))
        .await
        .unwrap_or_else(|err| unreachable!("{err}"));
    // Test code only: the name is generated above, never input.
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE DATABASE {name}")))
        .execute(&admin.pool)
        .await
        .unwrap_or_else(|err| unreachable!("{err}"));
    admin.close().await;
    let (base, _) = server.rsplit_once('/').unwrap_or((&server, ""));
    let database = database(&format!("{base}/{name}"));
    Some(open(database, dir).await)
}

/// A name no other test database has: tests run at once, and the clock
/// alone can repeat.
fn unique() -> String {
    static COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    format!("{}_{nanos}_{n}", std::process::id())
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
