// SPDX-License-Identifier: AGPL-3.0-or-later
//! Configuration values from .env and the setup wizard: never panic, and a
//! masked database URL never contains the password it hides.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &str| {
    let home = std::path::Path::new("/srv/hywarp");
    if let Ok(database) = hywarp_config::Database::parse(text, home) {
        let masked = database.masked();
        // With credentials, only the scheme, user and host stay: the
        // password is gone whatever it contains. SQLite URLs are a path
        // under the installation and carry no password.
        let server = database.kind() != hywarp_config::DatabaseKind::Sqlite;
        if let Some((scheme, rest)) = text.split_once("://").filter(|_| server) {
            if let Some((credentials, host)) = rest.rsplit_once('@') {
                if let Some((user, _)) = credentials.split_once(':') {
                    assert_eq!(masked, format!("{scheme}://{user}:***@{host}"));
                }
            }
        }
    }
    let _ = hywarp_config::Database::sqlite(std::path::Path::new(text), home);
    let _ = hywarp_config::PublicUrl::parse(text);
    let _ = hywarp_config::parse_port(text);
    if let Ok(days) = hywarp_config::parse_retention_days(text) {
        assert!((1..=hywarp_config::MAX_ANALYTICS_RETENTION_DAYS).contains(&days));
    }
    // A screen rule is one of three names exactly.
    if let Some(rule) = hywarp_config::ScreenRule::parse(text) {
        assert_eq!(rule.as_str(), text);
    }
});
