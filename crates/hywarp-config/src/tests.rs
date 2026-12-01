// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use std::net::Ipv6Addr;

fn env(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn home() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

#[cfg(unix)]
fn chmod(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn secrets_never_print() {
    let secret = Secret::new("hunter2");
    assert_eq!(format!("{secret:?}"), "Secret([redacted])");
    assert_eq!(secret.expose(), "hunter2");
}

#[test]
fn no_configuration_means_setup_mode() {
    let dir = home();
    assert_eq!(load(dir.path(), &HashMap::new()), Ok(None));
    // Other keys alone are not a configuration.
    assert_eq!(load(dir.path(), &env(&[("PORT", "9000")])), Ok(None));
}

#[test]
fn defaults() {
    let dir = home();
    let config = load(
        dir.path(),
        &env(&[("DATABASE_URL", "sqlite://data/app.db")]),
    )
    .unwrap()
    .unwrap();
    assert_eq!(config.database.kind(), DatabaseKind::Sqlite);
    assert_eq!(
        config.database.url().expose(),
        format!("sqlite://{}", dir.path().join("data/app.db").display())
    );
    assert_eq!(config.server.bind_host, IpAddr::from([127, 0, 0, 1]));
    assert_eq!(config.server.port, 8080);
    assert!(!config.server.behind_proxy);
    assert_eq!(config.server.public_url.as_str(), "http://127.0.0.1:8080");
    assert!(!config.server.public_url.is_https());
    assert_eq!(config.log_format, LogFormat::Json);
    assert_eq!(config.log_level, "info");
    assert_eq!(
        config.session_ttl,
        Duration::from_secs(DEFAULT_SESSION_TTL_HOURS * 3600)
    );
    assert_eq!(
        config.session_max,
        Duration::from_secs(DEFAULT_SESSION_MAX_DAYS * 86_400)
    );
    assert_eq!(config.link_create_per_hour, DEFAULT_LINK_CREATE_PER_HOUR);
}

#[test]
fn every_key() {
    let dir = home();
    let config = load(
        dir.path(),
        &env(&[
            ("DATABASE_URL", "sqlite:///var/lib/app.db"),
            ("BIND_HOST", "::1"),
            ("PORT", "9000"),
            ("BEHIND_PROXY", "true"),
            ("PUBLIC_URL", "https://app.example.com/"),
            ("LOG_FORMAT", "text"),
            ("LOG_LEVEL", "debug,sqlx=warn"),
            ("SESSION_TTL_HOURS", "2"),
            ("SESSION_MAX_DAYS", "3"),
            ("METRICS_TOKEN", "a metrics token of thirty-two chars"),
            ("LINK_CREATE_PER_HOUR", "7"),
            ("SMTP_URL", "smtps://app:pw@mail.example.com:465"),
            ("SMTP_FROM", "App <no-reply@example.com>"),
        ]),
    )
    .unwrap()
    .unwrap();
    assert_eq!(config.database.kind(), DatabaseKind::Sqlite);
    assert_eq!(config.server.bind_host, IpAddr::from(Ipv6Addr::LOCALHOST));
    assert_eq!(config.server.port, 9000);
    assert!(config.server.behind_proxy);
    assert_eq!(config.server.public_url.as_str(), "https://app.example.com");
    assert!(config.server.public_url.is_https());
    assert_eq!(config.log_format, LogFormat::Text);
    assert_eq!(config.log_level, "debug,sqlx=warn");
    assert_eq!(config.session_ttl, Duration::from_secs(7200));
    assert_eq!(config.session_max, Duration::from_secs(3 * 86_400));
    assert_eq!(config.link_create_per_hour, 7);
    let mail = config.mail.as_ref().unwrap();
    assert_eq!(mail.url.expose(), "smtps://app:pw@mail.example.com:465");
    assert_eq!(mail.from, "App <no-reply@example.com>");
    assert_eq!(
        config.metrics_token.as_ref().map(Secret::expose),
        Some("a metrics token of thirty-two chars")
    );
}

#[test]
fn default_public_urls() {
    assert_eq!(
        default_public_url(IpAddr::from(Ipv6Addr::LOCALHOST), 80),
        "http://[::1]:80"
    );
    // Every address: users reach it on loopback, not 0.0.0.0.
    assert_eq!(
        default_public_url(IpAddr::from(Ipv6Addr::UNSPECIFIED), 80),
        "http://[::1]:80"
    );
    assert_eq!(
        default_public_url(IpAddr::from([0, 0, 0, 0]), 8080),
        "http://127.0.0.1:8080"
    );
    assert_eq!(
        default_public_url(IpAddr::from([10, 0, 0, 5]), 8080),
        "http://10.0.0.5:8080"
    );
    // Any other IPv6 address is kept, in brackets.
    assert_eq!(
        default_public_url("2001:db8::5".parse().unwrap(), 8080),
        "http://[2001:db8::5]:8080"
    );
}

#[test]
fn invalid_values_name_the_key() {
    let dir = home();
    let cases = [
        (
            "DATABASE_URL",
            "redis://x",
            &*format!("DATABASE_URL must start with {SCHEMES}.").leak(),
        ),
        ("BIND_HOST", "localhost", "BIND_HOST must be an IP address."),
        (
            "SESSION_MAX_DAYS",
            "0",
            "SESSION_MAX_DAYS must be between 1 and 3650.",
        ),
        (
            "LINK_CREATE_PER_HOUR",
            "0",
            "LINK_CREATE_PER_HOUR must be between 1 and 1000000.",
        ),
        (
            "LINK_CREATE_PER_HOUR",
            "1000001",
            "LINK_CREATE_PER_HOUR must be between 1 and 1000000.",
        ),
        (
            "LINK_CREATE_PER_HOUR",
            "many",
            "LINK_CREATE_PER_HOUR must be between 1 and 1000000.",
        ),
        (
            "METRICS_TOKEN",
            "short",
            "METRICS_TOKEN must be at least 32 characters.",
        ),
        ("PORT", "0", "PORT must be between 1 and 65535."),
        ("PORT", "70000", "PORT must be between 1 and 65535."),
        (
            "BEHIND_PROXY",
            "maybe",
            "BEHIND_PROXY must be true or false.",
        ),
        (
            "PUBLIC_URL",
            "ftp://x",
            "PUBLIC_URL must start with http:// or https://.",
        ),
        ("LOG_FORMAT", "xml", "LOG_FORMAT must be json or text."),
        (
            "SESSION_TTL_HOURS",
            "0",
            "SESSION_TTL_HOURS must be between 1 and 8760.",
        ),
        (
            "SESSION_TTL_HOURS",
            "x",
            "SESSION_TTL_HOURS must be between 1 and 8760.",
        ),
    ];
    for (key, value, message) in cases {
        let mut vars = env(&[("DATABASE_URL", "sqlite://app.db")]);
        vars.insert(key.into(), value.into());
        let err = load(dir.path(), &vars).unwrap_err();
        assert_eq!(err.to_string(), message, "{key}={value}");
    }
}

#[test]
fn blank_database_url_is_missing() {
    let dir = home();
    let err = load(dir.path(), &env(&[("DATABASE_URL", "  ")])).unwrap_err();
    assert_eq!(err, ConfigError::Missing("DATABASE_URL"));
    assert_eq!(err.to_string(), "DATABASE_URL is not set.");
}

#[test]
fn booleans() {
    for (value, expected) in [
        ("1", true),
        ("yes", true),
        ("on", true),
        ("0", false),
        ("no", false),
        ("off", false),
        ("false", false),
    ] {
        assert_eq!(parse_bool(Some(value)), Ok(expected), "{value}");
    }
}

#[test]
fn database_urls() {
    let home = Path::new("/srv/app");
    let pg = Database::parse("postgresql://u:p@h/db", home).unwrap();
    assert_eq!(pg.kind(), DatabaseKind::Postgres);
    assert_eq!(
        Database::parse("postgres://", home).unwrap_err(),
        "has no host"
    );
    assert_eq!(
        Database::parse("postgres:///db", home).unwrap_err(),
        "has no host"
    );
    let absolute = Database::parse("sqlite:///var/lib/app.db?mode=rwc", home).unwrap();
    assert_eq!(absolute.url().expose(), "sqlite:///var/lib/app.db");
    assert_eq!(
        Database::parse("sqlite://", home).unwrap_err(),
        "has no file path"
    );
}

#[test]
fn masking() {
    let home = Path::new("/srv");
    let cases = [
        (
            "postgres://app:s3cret@db:5432/app",
            "postgres://app:***@db:5432/app",
        ),
        ("postgres://app@db/app", "postgres://app@db/app"),
        ("postgres://db", "postgres://db"),
        ("postgres://a:b@db", "postgres://a:***@db"),
        // A password typed with a raw `/`, `?` or `#` is still hidden: found
        // by the config_values fuzz target.
        ("postgres://app:pa/ss@db/app", "postgres://app:***@db/app"),
        ("postgres://app:p?w#d@db", "postgres://app:***@db"),
        ("postgres://http:/@/x", "postgres://http:***@/x"),
    ];
    for (url, masked) in cases {
        assert_eq!(
            Database::parse(url, home).unwrap().masked(),
            masked,
            "{url}"
        );
    }
    // A SQLite file holds no credentials: it is shown as the path it is,
    // with the system's separator (`\` on Windows).
    assert_eq!(
        Database::parse("sqlite://x.db", home).unwrap().masked(),
        format!("sqlite://{}", home.join("x.db").display())
    );
    let odd = Database {
        kind: DatabaseKind::Sqlite,
        url: Secret::new("no-scheme"),
    };
    assert_eq!(odd.masked(), "no-scheme");
}

#[test]
fn public_urls() {
    assert!(PublicUrl::parse("http://[::1]:8080").is_ok());
    assert_eq!(PublicUrl::parse("https://").unwrap_err(), "has no host");
    for bad in [
        "https://a.com/path",
        "https://a.com?q",
        "https://u@a.com",
        "https://a b",
    ] {
        assert_eq!(
            PublicUrl::parse(bad).unwrap_err(),
            "must be a scheme, a host and an optional port, with no path",
            "{bad}"
        );
    }
}

#[test]
fn environment_wins_over_the_file() {
    let dir = home();
    let path = write_env(
        dir.path(),
        &[
            ("DATABASE_URL", "sqlite://a.db".into()),
            ("PORT", "9001".into()),
        ],
    )
    .unwrap();
    assert_eq!(path, dir.path().join(".env"));
    let config = load(dir.path(), &env(&[("PORT", "9002")]))
        .unwrap()
        .unwrap();
    assert_eq!(config.server.port, 9002);
    let config = load(dir.path(), &HashMap::new()).unwrap().unwrap();
    assert_eq!(config.server.port, 9001);
}

#[test]
fn written_values_read_back_exactly() {
    let dir = home();
    let tricky = "sqlite://p'a$HOME\"b#c d\\e.db";
    write_env(
        dir.path(),
        &[
            ("DATABASE_URL", tricky.into()),
            ("LOG_LEVEL", String::new()),
        ],
    )
    .unwrap();
    let values = read_env_file(&dir.path().join(".env")).unwrap().unwrap();
    assert_eq!(values.get("DATABASE_URL").map(String::as_str), Some(tricky));
    assert_eq!(values.get("LOG_LEVEL").map(String::as_str), Some(""));
}

#[test]
fn only_values_that_need_quotes_get_them() {
    let dir = home();
    let path = write_env(
        dir.path(),
        &[
            ("PUBLIC_URL", "http://[::1]:8080".into()),
            ("OIDC_NAME", "Company login".into()),
            ("SMTP_URL", "smtp://u:it's@mail".into()),
        ],
    )
    .unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    let written: Vec<&str> = text.lines().skip(1).collect();
    assert_eq!(
        written,
        [
            "PUBLIC_URL=http://[::1]:8080",
            "OIDC_NAME='Company login'",
            "SMTP_URL='smtp://u:it'\"'\"'s@mail'",
        ]
    );
}

#[test]
fn control_characters_are_refused() {
    let dir = home();
    let err = write_env(dir.path(), &[("PUBLIC_URL", "a\nb".into())]).unwrap_err();
    assert_eq!(
        err.to_string(),
        "PUBLIC_URL must not contain control characters."
    );
    assert!(!dir.path().join(".env").exists());
}

#[test]
fn write_failure_is_reported() {
    let dir = home();
    let missing = dir.path().join("missing");
    let err = write_env(&missing, &[("PORT", "1".into())]).unwrap_err();
    assert!(matches!(err, ConfigError::Io { .. }), "{err:?}");
    assert!(
        err.to_string()
            .starts_with(&missing.join(".env").display().to_string())
    );
}

#[test]
fn unreadable_env_is_reported() {
    let dir = home();
    // A folder named .env cannot be parsed as a file.
    std::fs::create_dir(dir.path().join(".env")).unwrap();
    #[cfg(unix)]
    chmod(&dir.path().join(".env"), 0o700);
    let err = load(dir.path(), &HashMap::new()).unwrap_err();
    assert!(matches!(err, ConfigError::Io { .. }), "{err:?}");
}

#[test]
fn malformed_env_is_reported() {
    let dir = home();
    write_env(dir.path(), &[("PORT", "1".into())]).unwrap();
    let path = dir.path().join(".env");
    let mut text = std::fs::read_to_string(&path).unwrap();
    text.push_str("BROKEN='unterminated\n");
    std::fs::write(&path, text).unwrap();
    let err = load(dir.path(), &HashMap::new()).unwrap_err();
    assert!(matches!(err, ConfigError::Io { .. }), "{err:?}");
}

#[cfg(unix)]
#[test]
fn env_readable_by_others_is_refused() {
    let dir = home();
    let path = write_env(dir.path(), &[("DATABASE_URL", "sqlite://a.db".into())]).unwrap();
    chmod(&path, 0o644);
    let err = load(dir.path(), &HashMap::new()).unwrap_err();
    assert_eq!(
        err,
        ConfigError::InsecurePermissions {
            path: path.clone(),
            mode: 0o644
        }
    );
    assert!(err.to_string().contains("mode 644"));
}

#[cfg(unix)]
#[test]
fn unreadable_folder_is_reported() {
    let dir = home();
    let inner = dir.path().join("inner");
    std::fs::create_dir(&inner).unwrap();
    chmod(&inner, 0o000);
    // Root ignores mode bits; everyone else gets the error.
    let root = std::fs::metadata(inner.join(".env"))
        .is_err_and(|err| err.kind() == std::io::ErrorKind::NotFound);
    let result = load(&inner, &HashMap::new());
    chmod(&inner, 0o700);
    if root {
        return;
    }
    assert!(matches!(result, Err(ConfigError::Io { .. })), "{result:?}");
}

/// Only a missing `.env` means "not set up": any other failure to look
/// at it is an error, never a reason to start the setup wizard.
#[cfg(unix)]
#[test]
fn a_home_that_is_a_file_is_reported() {
    let dir = home();
    let file = dir.path().join("file");
    std::fs::write(&file, "").unwrap();
    let result = load(&file, &HashMap::new());
    assert!(matches!(result, Err(ConfigError::Io { .. })), "{result:?}");
}

#[cfg(unix)]
#[test]
fn unreadable_env_file_is_reported() {
    let dir = home();
    let path = write_env(dir.path(), &[("DATABASE_URL", "sqlite://a.db".into())]).unwrap();
    chmod(&path, 0o000);
    // Root ignores mode bits; everyone else gets the error.
    let root = std::fs::read(&path).is_ok();
    let result = load(dir.path(), &HashMap::new());
    chmod(&path, 0o600);
    if root {
        return;
    }
    assert!(matches!(result, Err(ConfigError::Io { .. })), "{result:?}");
}

#[test]
fn mail_settings_come_in_pairs() {
    let dir = home();
    for (vars, message) in [
        (
            vec![("SMTP_URL", "smtp://localhost:25")],
            "SMTP_FROM is needed with SMTP_URL.",
        ),
        (
            vec![("SMTP_FROM", "a@example.com")],
            "SMTP_URL is needed with SMTP_FROM.",
        ),
        (
            vec![
                ("SMTP_URL", "http://mail.example.com"),
                ("SMTP_FROM", "a@example.com"),
            ],
            "SMTP_URL must start with smtp:// or smtps://.",
        ),
        (
            vec![("SMTP_URL", "smtp://localhost:25"), ("SMTP_FROM", "nobody")],
            "SMTP_FROM must be an email address, such as App <no-reply@example.com>.",
        ),
    ] {
        let mut env = env(&[("DATABASE_URL", "sqlite://a.db")]);
        for (k, v) in vars {
            env.insert(k.into(), v.into());
        }
        let err = load(dir.path(), &env).unwrap_err();
        assert_eq!(err.to_string(), message);
    }
    let config = load(dir.path(), &env(&[("DATABASE_URL", "sqlite://a.db")]))
        .unwrap()
        .unwrap();
    assert_eq!(config.mail, None);
}

#[test]
fn single_sign_on_settings() {
    let dir = home();
    let with = |pairs: &[(&str, &str)]| {
        let mut vars = env(&[("DATABASE_URL", "sqlite://a.db")]);
        for (k, v) in pairs {
            vars.insert((*k).into(), (*v).into());
        }
        load(dir.path(), &vars)
    };
    let full = [
        ("OIDC_ISSUER", "https://id.example.com/"),
        ("OIDC_CLIENT_ID", "app"),
        ("OIDC_CLIENT_SECRET", "s3cret"),
    ];
    let sso = with(&full).unwrap().unwrap().sso.unwrap();
    assert_eq!(sso.issuer, "https://id.example.com");
    assert_eq!(sso.name, "Single sign-on");
    assert!(!sso.create_users);
    let mut named = full.to_vec();
    named.extend([
        ("OIDC_NAME", "Company login"),
        ("OIDC_CREATE_USERS", "true"),
        ("OIDC_ISSUER", "http://127.0.0.1:9000"),
    ]);
    let sso = with(&named).unwrap().unwrap().sso.unwrap();
    assert_eq!(
        (sso.name.as_str(), sso.create_users),
        ("Company login", true)
    );
    assert_eq!(with(&[]).unwrap().unwrap().sso, None);
    for (pairs, message) in [
        (
            vec![("OIDC_ISSUER", "https://id.example.com")],
            "OIDC_ISSUER goes with OIDC_CLIENT_ID and OIDC_CLIENT_SECRET, all three or none.",
        ),
        (
            vec![
                ("OIDC_ISSUER", "http://id.example.com"),
                ("OIDC_CLIENT_ID", "a"),
                ("OIDC_CLIENT_SECRET", "s"),
            ],
            "OIDC_ISSUER must start with https://.",
        ),
    ] {
        assert_eq!(with(&pairs).unwrap_err().to_string(), message);
    }
    let mut bad = full.to_vec();
    bad.push(("OIDC_CREATE_USERS", "maybe"));
    assert_eq!(
        with(&bad).unwrap_err().to_string(),
        "OIDC_CREATE_USERS must be true or false."
    );
}

#[test]
fn public_url_hosts() {
    for (url, host) in [
        ("https://app.example.com", "app.example.com"),
        ("http://127.0.0.1:8080/", "127.0.0.1"),
        ("http://[::1]:8080", "::1"),
        ("https://App.Example.com.:8443", "App.Example.com"),
    ] {
        assert_eq!(PublicUrl::parse(url).unwrap().host(), host, "{url}");
    }
}

#[test]
fn short_url() {
    let dir = home();
    let load = |pairs: &[(&str, &str)]| {
        let mut all = vec![("DATABASE_URL", "sqlite://a.db")];
        all.extend_from_slice(pairs);
        load(dir.path(), &env(&all))
    };
    let config = load(&[]).unwrap().unwrap();
    assert_eq!(config.server.short_url, None);
    assert_eq!(config.server.link_base(), "http://127.0.0.1:8080");

    let config = load(&[("SHORT_URL", "https://s.example/")])
        .unwrap()
        .unwrap();
    assert_eq!(config.server.link_base(), "https://s.example");
    assert_eq!(config.server.public_url.as_str(), "http://127.0.0.1:8080");

    // A host of its own: another port, scheme or case of the same host is
    // not one.
    for same in [
        "http://127.0.0.1:9000",
        "https://127.0.0.1",
        "http://127.0.0.1.:1",
    ] {
        assert_eq!(
            load(&[("SHORT_URL", same)]).unwrap_err().to_string(),
            "SHORT_URL must have a different host than PUBLIC_URL (ports do not tell hosts apart).",
            "{same}"
        );
    }
    assert!(
        load(&[
            ("PUBLIC_URL", "https://App.Example.com"),
            ("SHORT_URL", "https://app.example.com:444"),
        ])
        .is_err()
    );
    assert_eq!(
        load(&[("SHORT_URL", "s.example")]).unwrap_err().to_string(),
        "SHORT_URL must start with http:// or https://."
    );
    assert_eq!(
        load(&[("SHORT_URL", "https://s.example/a")])
            .unwrap_err()
            .to_string(),
        "SHORT_URL must be a scheme, a host and an optional port, with no path."
    );
}

fn captcha_env(pairs: &[(&str, &str)]) -> Result<Option<Captcha>, ConfigError> {
    let dir = home();
    let mut all = vec![("DATABASE_URL", "sqlite://a.db")];
    all.extend_from_slice(pairs);
    load(dir.path(), &env(&all)).map(|config| config.unwrap().captcha)
}

const CAPTCHA: [(&str, &str); 3] = [
    ("CAPTCHA_PROVIDER", "turnstile"),
    ("CAPTCHA_SITE_KEY", "aaaa-bbbb_cc.1"),
    ("CAPTCHA_SECRET_KEY", "  s3cret "),
];

#[test]
fn captcha_is_off_unless_configured() {
    assert_eq!(captcha_env(&[]), Ok(None));
    // Empty values count as unset, as everywhere else.
    assert_eq!(
        captcha_env(&[
            ("CAPTCHA_PROVIDER", ""),
            ("CAPTCHA_SITE_KEY", " "),
            ("CAPTCHA_SECRET_KEY", ""),
            ("CAPTCHA_SEND_CLIENT_IP", ""),
        ]),
        Ok(None)
    );
}

#[test]
fn captcha_settings() {
    let captcha = captcha_env(&CAPTCHA).unwrap().unwrap();
    assert_eq!(captcha.provider, CaptchaProvider::Turnstile);
    assert_eq!(captcha.site_key, "aaaa-bbbb_cc.1");
    assert_eq!(captcha.secret_key.expose(), "s3cret");
    assert!(!captcha.send_client_ip);
    // The secret is not in what a debug print shows.
    let shown = format!("{captcha:?}");
    assert!(shown.contains("aaaa-bbbb_cc.1"), "{shown}");
    assert!(!shown.contains("s3cret"), "{shown}");

    for (name, provider) in [
        ("turnstile", CaptchaProvider::Turnstile),
        ("hcaptcha", CaptchaProvider::Hcaptcha),
        ("recaptcha", CaptchaProvider::Recaptcha),
    ] {
        let mut pairs = CAPTCHA.to_vec();
        pairs.extend([
            ("CAPTCHA_PROVIDER", name),
            ("CAPTCHA_SEND_CLIENT_IP", "true"),
        ]);
        let captcha = captcha_env(&pairs).unwrap().unwrap();
        assert_eq!(captcha.provider, provider);
        assert!(captcha.send_client_ip);
        assert_eq!(provider.as_str(), name);
        assert_eq!(CaptchaProvider::parse(name), Some(provider));
    }
    assert_eq!(CaptchaProvider::parse("Turnstile"), None);
    assert_eq!(CaptchaProvider::parse(""), None);

    // A site key as long as allowed.
    let longest = "k".repeat(200);
    let mut pairs = CAPTCHA.to_vec();
    pairs.push(("CAPTCHA_SITE_KEY", &longest));
    assert_eq!(captcha_env(&pairs).unwrap().unwrap().site_key, longest);
}

#[test]
fn captcha_settings_that_do_not_start() {
    let together =
        "CAPTCHA_PROVIDER goes with CAPTCHA_SITE_KEY and CAPTCHA_SECRET_KEY, all three or none.";
    // Any one or two of the three.
    for kept in [[0, 0], [1, 1], [2, 2], [0, 1], [0, 2], [1, 2]] {
        let pairs: Vec<_> = kept.iter().map(|n| CAPTCHA[*n]).collect();
        assert_eq!(
            captcha_env(&pairs).unwrap_err().to_string(),
            together,
            "{kept:?}"
        );
    }
    let too_long = "k".repeat(201);
    for (key, value, message) in [
        (
            "CAPTCHA_PROVIDER",
            "friendly",
            "CAPTCHA_PROVIDER must be turnstile, hcaptcha or recaptcha.",
        ),
        (
            "CAPTCHA_SITE_KEY",
            "key\"><script>",
            "CAPTCHA_SITE_KEY must be the provider's site key: letters, digits, '-', '_' and '.', at most 200 characters.",
        ),
        (
            "CAPTCHA_SITE_KEY",
            too_long.as_str(),
            "CAPTCHA_SITE_KEY must be the provider's site key: letters, digits, '-', '_' and '.', at most 200 characters.",
        ),
        (
            "CAPTCHA_SECRET_KEY",
            "two words",
            "CAPTCHA_SECRET_KEY must be the provider's secret key, without spaces.",
        ),
        (
            "CAPTCHA_SEND_CLIENT_IP",
            "maybe",
            "CAPTCHA_SEND_CLIENT_IP must be true or false.",
        ),
    ] {
        let mut pairs = CAPTCHA.to_vec();
        pairs.push((key, value));
        let message_shown = captcha_env(&pairs).unwrap_err().to_string();
        assert_eq!(message_shown, message);
        // No message repeats the secret.
        assert!(!message_shown.contains("s3cret"));
    }
    assert_eq!(
        captcha_env(&[("CAPTCHA_SEND_CLIENT_IP", "true")])
            .unwrap_err()
            .to_string(),
        "CAPTCHA_SEND_CLIENT_IP needs CAPTCHA_PROVIDER, CAPTCHA_SITE_KEY and CAPTCHA_SECRET_KEY."
    );
}

#[test]
fn captcha_providers() {
    let hcaptcha: &[&str] = &["https://hcaptcha.com", "https://*.hcaptcha.com"];
    let none: &[&str] = &[];
    let facts = [
        (
            CaptchaProvider::Turnstile,
            "https://challenges.cloudflare.com/turnstile/v0/siteverify",
            CaptchaSources {
                script: &["https://challenges.cloudflare.com"],
                frame: &["https://challenges.cloudflare.com"],
                style: none,
                connect: none,
            },
        ),
        (
            CaptchaProvider::Hcaptcha,
            "https://api.hcaptcha.com/siteverify",
            CaptchaSources {
                script: hcaptcha,
                frame: hcaptcha,
                style: hcaptcha,
                connect: hcaptcha,
            },
        ),
        (
            CaptchaProvider::Recaptcha,
            "https://www.google.com/recaptcha/api/siteverify",
            CaptchaSources {
                script: &[
                    "https://www.google.com/recaptcha/",
                    "https://www.gstatic.com/recaptcha/",
                ],
                frame: &[
                    "https://www.google.com/recaptcha/",
                    "https://recaptcha.google.com/recaptcha/",
                ],
                style: none,
                connect: &["https://www.google.com/recaptcha/"],
            },
        ),
    ];
    assert_eq!(facts.map(|(provider, _, _)| provider), CaptchaProvider::ALL);
    for (provider, verify_url, sources) in facts {
        assert_eq!(provider.verify_url(), verify_url);
        assert_eq!(provider.sources(), sources);
        // Tokens and the secret travel over TLS only, and every allowed
        // source is an HTTPS one.
        assert!(provider.verify_url().starts_with("https://"));
        for source in [
            sources.script,
            sources.frame,
            sources.style,
            sources.connect,
        ]
        .concat()
        {
            assert!(source.starts_with("https://"), "{source}");
        }
    }
}

fn analytics_env(dir: &Path, pairs: &[(&str, &str)]) -> Result<Analytics, ConfigError> {
    let mut all = vec![("DATABASE_URL", "sqlite://a.db")];
    all.extend_from_slice(pairs);
    load(dir, &env(&all)).map(|config| config.unwrap().analytics)
}

#[test]
fn detailed_analytics_are_off_by_default() {
    let dir = home();
    let off = Analytics {
        detailed: false,
        retention_days: DEFAULT_ANALYTICS_RETENTION_DAYS,
        identifier_days: DEFAULT_ANALYTICS_IDENTIFIER_DAYS,
        screen: ScreenRule::OutsideEurope,
        honour_gpc: true,
        geoip_database: None,
        geoip_download: None,
        maxmind: None,
    };
    assert_eq!(analytics_env(dir.path(), &[]), Ok(off.clone()));
    assert_eq!(DEFAULT_ANALYTICS_RETENTION_DAYS, 90);
    // Empty values count as unset, as everywhere else.
    assert_eq!(
        analytics_env(
            dir.path(),
            &[
                ("ANALYTICS_DETAILED", ""),
                ("ANALYTICS_RETENTION_DAYS", " "),
                ("GEOIP_DATABASE", ""),
                ("GEOIP_DOWNLOAD", ""),
                ("MAXMIND_ACCOUNT_ID", " "),
                ("MAXMIND_LICENSE_KEY", ""),
                ("ANALYTICS_IDENTIFIER_DAYS", ""),
                ("ANALYTICS_SCREEN", ""),
                ("ANALYTICS_HONOUR_GPC", ""),
            ]
        ),
        Ok(off)
    );
    assert_eq!(DEFAULT_ANALYTICS_IDENTIFIER_DAYS, 30);
    // The retention also applies to rows kept before it was turned off.
    let kept = analytics_env(dir.path(), &[("ANALYTICS_RETENTION_DAYS", "7")]).unwrap();
    assert_eq!((kept.detailed, kept.retention_days), (false, 7));
    // Nothing is downloaded while they are off, whatever it says.
    let off = analytics_env(dir.path(), &[("GEOIP_DOWNLOAD", "true")]).unwrap();
    assert_eq!(off.geoip_download, None);
}

#[test]
fn the_geoip_database_is_downloaded_unless_named_or_turned_off() {
    let dir = home();
    let on = |extra: &[(&str, &str)]| {
        let mut pairs = vec![("ANALYTICS_DETAILED", "true")];
        pairs.extend_from_slice(extra);
        analytics_env(dir.path(), &pairs).unwrap()
    };
    let downloaded = Some(dir.path().join("data/geoip"));
    assert_eq!(GEOIP_DOWNLOAD_DIR, "data/geoip");
    assert_eq!(on(&[]).geoip_download, downloaded);
    assert_eq!(on(&[("GEOIP_DOWNLOAD", "true")]).geoip_download, downloaded);
    assert_eq!(on(&[("GEOIP_DOWNLOAD", "false")]).geoip_download, None);
    // A file the administrator names is used as it is.
    let named = on(&[("GEOIP_DATABASE", "city.mmdb")]);
    assert_eq!(
        (named.geoip_database, named.geoip_download),
        (Some(dir.path().join("city.mmdb")), None)
    );
    assert_eq!(on(&[]).maxmind, None);
}

#[test]
fn a_maxmind_account_downloads_geolite2() {
    let dir = home();
    let key = format!("{}_mmk", "k".repeat(196));
    let ids = "1".repeat(200);
    let on = analytics_env(
        dir.path(),
        &[
            ("ANALYTICS_DETAILED", "true"),
            ("MAXMIND_ACCOUNT_ID", ids.as_str()),
            ("MAXMIND_LICENSE_KEY", key.as_str()),
        ],
    )
    .unwrap();
    assert_eq!(on.geoip_download, Some(dir.path().join("data/geoip")));
    let maxmind = on.maxmind.unwrap();
    assert_eq!(maxmind.account_id, "1".repeat(200));
    assert_eq!(maxmind.license_key.expose(), key);
    assert!(!format!("{maxmind:?}").contains("mmk"));
    // Still turned off, or replaced by a file of the administrator's.
    for extra in [("GEOIP_DOWNLOAD", "false"), ("GEOIP_DATABASE", "city.mmdb")] {
        let off = analytics_env(
            dir.path(),
            &[
                ("ANALYTICS_DETAILED", "true"),
                ("MAXMIND_ACCOUNT_ID", "123456"),
                ("MAXMIND_LICENSE_KEY", "abc_mmk"),
                extra,
            ],
        )
        .unwrap();
        assert_eq!(off.geoip_download, None, "{extra:?}");
    }
}

#[test]
fn maxmind_settings_that_are_refused() {
    let dir = home();
    let both = "MAXMIND_ACCOUNT_ID goes with MAXMIND_LICENSE_KEY, both or neither.";
    let id = "MAXMIND_ACCOUNT_ID must be the account ID MaxMind shows: digits only.";
    let key = "MAXMIND_LICENSE_KEY must be a license key from MaxMind: at most 200 characters, without spaces.";
    let long_id = "1".repeat(201);
    let long_key = "k".repeat(201);
    for (pairs, message) in [
        (vec![("MAXMIND_ACCOUNT_ID", "123456")], both),
        (vec![("MAXMIND_LICENSE_KEY", "s3cret_mmk")], both),
        (
            vec![
                ("MAXMIND_ACCOUNT_ID", "12a456"),
                ("MAXMIND_LICENSE_KEY", "s3cret_mmk"),
            ],
            id,
        ),
        (
            vec![
                ("MAXMIND_ACCOUNT_ID", long_id.as_str()),
                ("MAXMIND_LICENSE_KEY", "s3cret_mmk"),
            ],
            id,
        ),
        (
            vec![
                ("MAXMIND_ACCOUNT_ID", "123456"),
                ("MAXMIND_LICENSE_KEY", "s3cret mmk"),
            ],
            key,
        ),
        (
            vec![
                ("MAXMIND_ACCOUNT_ID", "123456"),
                ("MAXMIND_LICENSE_KEY", long_key.as_str()),
            ],
            key,
        ),
    ] {
        let mut all = vec![("ANALYTICS_DETAILED", "true")];
        all.extend(pairs.iter().copied());
        let err = analytics_env(dir.path(), &all).unwrap_err();
        assert_eq!(err.to_string(), message, "{pairs:?}");
        assert!(!err.to_string().contains("s3cret"));
    }
    let off = analytics_env(
        dir.path(),
        &[
            ("MAXMIND_ACCOUNT_ID", "123456"),
            ("MAXMIND_LICENSE_KEY", "s3cret_mmk"),
        ],
    );
    assert_eq!(
        off.unwrap_err().to_string(),
        "MAXMIND_ACCOUNT_ID needs ANALYTICS_DETAILED=true."
    );
}

#[test]
fn detailed_analytics_settings() {
    let dir = home();
    let on = analytics_env(
        dir.path(),
        &[
            ("ANALYTICS_DETAILED", "true"),
            ("ANALYTICS_RETENTION_DAYS", "3650"),
            ("GEOIP_DATABASE", "data/city.mmdb"),
        ],
    )
    .unwrap();
    assert!(on.detailed);
    assert_eq!(on.retention_days, 3650);
    // A relative path starts at the installation folder.
    assert_eq!(on.geoip_database, Some(dir.path().join("data/city.mmdb")));
    // An absolute path is used as it is. Built from another folder, since
    // "/srv/..." is not absolute on Windows, which wants a drive.
    let elsewhere = home();
    let file = elsewhere.path().join("city.mmdb");
    let absolute = analytics_env(
        dir.path(),
        &[
            ("ANALYTICS_DETAILED", "true"),
            ("ANALYTICS_RETENTION_DAYS", "1"),
            ("GEOIP_DATABASE", file.to_str().unwrap()),
        ],
    )
    .unwrap();
    assert_eq!(absolute.retention_days, 1);
    assert_eq!(absolute.geoip_database, Some(file));
}

#[test]
fn analytics_settings_that_are_refused() {
    let dir = home();
    let days = "ANALYTICS_RETENTION_DAYS must be between 1 and 3650.";
    for (pairs, message) in [
        (
            vec![("ANALYTICS_DETAILED", "maybe")],
            "ANALYTICS_DETAILED must be true or false.",
        ),
        (vec![("ANALYTICS_RETENTION_DAYS", "0")], days),
        (vec![("ANALYTICS_RETENTION_DAYS", "3651")], days),
        (vec![("ANALYTICS_RETENTION_DAYS", "-1")], days),
        (vec![("ANALYTICS_RETENTION_DAYS", "forever")], days),
        (
            vec![("ANALYTICS_IDENTIFIER_DAYS", "0")],
            "ANALYTICS_IDENTIFIER_DAYS must be between 1 and 90.",
        ),
        (
            vec![("ANALYTICS_IDENTIFIER_DAYS", "91")],
            "ANALYTICS_IDENTIFIER_DAYS must be between 1 and 90.",
        ),
        (
            vec![
                ("ANALYTICS_RETENTION_DAYS", "7"),
                ("ANALYTICS_IDENTIFIER_DAYS", "8"),
            ],
            "ANALYTICS_IDENTIFIER_DAYS must be between 1 and 7.",
        ),
        (
            vec![("ANALYTICS_IDENTIFIER_DAYS", "a month")],
            "ANALYTICS_IDENTIFIER_DAYS must be between 1 and 90.",
        ),
        (
            vec![("ANALYTICS_SCREEN", "always")],
            "ANALYTICS_SCREEN must be outside-europe, everywhere or never.",
        ),
        (
            vec![("ANALYTICS_SCREEN", "Never")],
            "ANALYTICS_SCREEN must be outside-europe, everywhere or never.",
        ),
        (
            vec![("ANALYTICS_HONOUR_GPC", "sometimes")],
            "ANALYTICS_HONOUR_GPC must be true or false.",
        ),
        (
            vec![("GEOIP_DATABASE", "city.mmdb")],
            "GEOIP_DATABASE needs ANALYTICS_DETAILED=true.",
        ),
        (
            vec![("GEOIP_DOWNLOAD", "never")],
            "GEOIP_DOWNLOAD must be true or false.",
        ),
        (
            vec![
                ("GEOIP_DATABASE", "city.mmdb"),
                ("ANALYTICS_DETAILED", "false"),
            ],
            "GEOIP_DATABASE needs ANALYTICS_DETAILED=true.",
        ),
    ] {
        let err = analytics_env(dir.path(), &pairs).unwrap_err();
        assert_eq!(err.to_string(), message, "{pairs:?}");
    }
}

#[test]
fn privacy_settings_of_analytics() {
    let dir = home();
    // The identifiers are kept no longer than the rows they are in.
    let short = analytics_env(dir.path(), &[("ANALYTICS_RETENTION_DAYS", "7")]).unwrap();
    assert_eq!((short.retention_days, short.identifier_days), (7, 7));
    let set = analytics_env(
        dir.path(),
        &[
            ("ANALYTICS_RETENTION_DAYS", "400"),
            ("ANALYTICS_IDENTIFIER_DAYS", "400"),
            ("ANALYTICS_SCREEN", "everywhere"),
            ("ANALYTICS_HONOUR_GPC", "false"),
        ],
    )
    .unwrap();
    assert_eq!(set.identifier_days, 400);
    assert_eq!(set.screen, ScreenRule::Everywhere);
    assert!(!set.honour_gpc);
    let one = analytics_env(dir.path(), &[("ANALYTICS_IDENTIFIER_DAYS", "1")]).unwrap();
    assert_eq!(one.identifier_days, 1);
    for (value, rule) in [
        ("outside-europe", ScreenRule::OutsideEurope),
        ("everywhere", ScreenRule::Everywhere),
        ("never", ScreenRule::Never),
    ] {
        let set = analytics_env(dir.path(), &[("ANALYTICS_SCREEN", value)]).unwrap();
        assert_eq!(set.screen, rule);
        assert_eq!(rule.as_str(), value);
    }
    let honoured = analytics_env(dir.path(), &[("ANALYTICS_HONOUR_GPC", "true")]).unwrap();
    assert!(honoured.honour_gpc);
}

fn audit_env(dir: &Path, pairs: &[(&str, &str)]) -> Result<Audit, ConfigError> {
    let mut all = vec![("DATABASE_URL", "sqlite://a.db")];
    all.extend_from_slice(pairs);
    load(dir, &env(&all)).map(|config| config.unwrap().audit)
}

#[test]
fn audit_events_are_kept_a_year_and_their_addresses_ninety_days() {
    let dir = home();
    let year = Audit {
        retention_days: 365,
        ip_days: 90,
    };
    assert_eq!(audit_env(dir.path(), &[]), Ok(year));
    assert_eq!(
        (
            DEFAULT_AUDIT_RETENTION_DAYS,
            DEFAULT_AUDIT_IP_RETENTION_DAYS,
            MIN_AUDIT_RETENTION_DAYS,
            MAX_AUDIT_RETENTION_DAYS
        ),
        (365, 90, 30, 3650)
    );
    let empty = [
        ("AUDIT_RETENTION_DAYS", " "),
        ("AUDIT_IP_RETENTION_DAYS", ""),
    ];
    assert_eq!(audit_env(dir.path(), &empty), Ok(year));
    // The addresses are kept no longer than the events they are in.
    let shortest = audit_env(dir.path(), &[("AUDIT_RETENTION_DAYS", "30")]);
    assert_eq!(
        shortest,
        Ok(Audit {
            retention_days: 30,
            ip_days: 30
        })
    );
    let longest = audit_env(
        dir.path(),
        &[
            ("AUDIT_RETENTION_DAYS", "3650"),
            ("AUDIT_IP_RETENTION_DAYS", "3650"),
        ],
    );
    assert_eq!(
        longest,
        Ok(Audit {
            retention_days: 3650,
            ip_days: 3650
        })
    );
    let one = audit_env(dir.path(), &[("AUDIT_IP_RETENTION_DAYS", "1")]);
    assert_eq!(one.map(|audit| audit.ip_days), Ok(1));
    let kept = "AUDIT_RETENTION_DAYS must be between 30 and 3650.";
    let ip = "AUDIT_IP_RETENTION_DAYS must be between 1 and 365.";
    for (pairs, message) in [
        (vec![("AUDIT_RETENTION_DAYS", "29")], kept),
        (vec![("AUDIT_RETENTION_DAYS", "3651")], kept),
        (vec![("AUDIT_RETENTION_DAYS", "forever")], kept),
        (vec![("AUDIT_IP_RETENTION_DAYS", "0")], ip),
        (vec![("AUDIT_IP_RETENTION_DAYS", "366")], ip),
        (
            vec![
                ("AUDIT_RETENTION_DAYS", "60"),
                ("AUDIT_IP_RETENTION_DAYS", "61"),
            ],
            "AUDIT_IP_RETENTION_DAYS must be between 1 and 60.",
        ),
    ] {
        let err = audit_env(dir.path(), &pairs).unwrap_err();
        assert_eq!(err.to_string(), message, "{pairs:?}");
    }
}

fn pages_env(dir: &Path, pairs: &[(&str, &str)]) -> Result<Pages, ConfigError> {
    let mut all = vec![("DATABASE_URL", "sqlite://a.db")];
    all.extend_from_slice(pairs);
    load(dir, &env(&all)).map(|config| config.unwrap().pages)
}

#[test]
fn public_pages_come_from_the_public_folder_by_default() {
    let dir = home();
    assert_eq!(DEFAULT_PUBLIC_DIR, "public");
    assert_eq!(
        pages_env(dir.path(), &[]),
        Ok(Pages {
            public_dir: Some(dir.path().join("public")),
            scripts: false,
            privacy_url: None,
        })
    );
    // A folder of the operator's choice, relative to the installation.
    let www = pages_env(dir.path(), &[("PUBLIC_DIR", " www/site ")]).unwrap();
    assert_eq!(www.public_dir, Some(dir.path().join("www/site")));
    // An absolute one is used as it is.
    let elsewhere = dir.path().join("elsewhere");
    let absolute = pages_env(dir.path(), &[("PUBLIC_DIR", elsewhere.to_str().unwrap())]);
    assert_eq!(absolute.unwrap().public_dir, Some(elsewhere));
    // Set empty, the feature is off.
    for empty in ["", "  "] {
        let off = pages_env(dir.path(), &[("PUBLIC_DIR", empty)]).unwrap();
        assert_eq!(off.public_dir, None, "{empty:?}");
    }
    let scripts = pages_env(dir.path(), &[("PUBLIC_SCRIPTS", "true")]).unwrap();
    assert!(scripts.scripts);
    assert_eq!(
        pages_env(dir.path(), &[("PUBLIC_SCRIPTS", "maybe")]),
        Err(ConfigError::Invalid {
            key: "PUBLIC_SCRIPTS",
            reason: "must be true or false".into()
        })
    );
}

#[test]
fn the_privacy_url_is_a_path_here_or_an_https_address() {
    let dir = home();
    for good in [
        "/privacy",
        "/privacy/",
        "/legal/privacy.html#cookies",
        "/p?lang=en&x=1",
        "https://example.com/privacy",
        "https://e",
    ] {
        let pages = pages_env(dir.path(), &[("PRIVACY_URL", good)]).unwrap();
        assert_eq!(pages.privacy_url.as_deref(), Some(good));
    }
    let trimmed = pages_env(dir.path(), &[("PRIVACY_URL", " /privacy ")]).unwrap();
    assert_eq!(trimmed.privacy_url.as_deref(), Some("/privacy"));
    let longest = format!("/{}", "p".repeat(PRIVACY_URL_MAX - 1));
    assert_eq!(parse_privacy_url(&longest), Ok(longest.clone()));
    let shape = "must be a path on this server such as /privacy, or an https:// address";
    let plain =
        "must be at most 2048 characters, with no spaces, quotes, angle brackets or backslashes";
    for (bad, reason) in [
        ("privacy", shape),
        ("//evil.example/privacy", shape),
        ("http://example.com/privacy", shape),
        ("https://", shape),
        ("javascript:alert(1)", shape),
        ("/a b", plain),
        ("/a\"onmouseover=x", plain),
        ("/a'b", plain),
        ("/<script>", plain),
        ("/a>b", plain),
        ("/a\\b", plain),
        ("/a`b", plain),
        ("/a\tb", plain),
        ("/é", plain),
    ] {
        assert_eq!(parse_privacy_url(bad), Err(reason.to_string()), "{bad:?}");
    }
    assert_eq!(
        parse_privacy_url(&format!("{longest}p")),
        Err(plain.to_string())
    );
    assert_eq!(
        pages_env(dir.path(), &[("PRIVACY_URL", "privacy")]),
        Err(ConfigError::Invalid {
            key: "PRIVACY_URL",
            reason: shape.into()
        })
    );
}
