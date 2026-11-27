// SPDX-License-Identifier: AGPL-3.0-or-later
//! Configuration values from .env and the setup wizard: never panic, and a
//! masked database URL never contains the password it hides.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &str| {
    let home = std::path::Path::new("/srv/hywarp");
    if let Ok(database) = hywarp_config::Database::parse(text, home) {
        let masked = database.masked();
        if let Some((_, rest)) = text.split_once("://") {
            if let Some((credentials, _)) = rest.rsplit_once('@') {
                if let Some((_, password)) = credentials.split_once(':') {
                    if password != "***" {
                        assert!(!masked.contains(&format!(":{password}@")), "{masked}");
                    }
                }
            }
        }
    }
    let _ = hywarp_config::Database::sqlite(std::path::Path::new(text), home);
    let _ = hywarp_config::PublicUrl::parse(text);
    let _ = hywarp_config::parse_port(text);
});
