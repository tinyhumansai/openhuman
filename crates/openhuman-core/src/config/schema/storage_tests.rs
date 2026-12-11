use super::*;

#[test]
fn defaults_to_the_classic_layout() {
    assert_eq!(StorageConfig::default().url, None);
    let parsed: StorageConfig = toml::from_str("").unwrap();
    assert_eq!(parsed, StorageConfig::default());
}

#[test]
fn reads_a_url_from_toml() {
    let parsed: StorageConfig = toml::from_str("url = \"memory\"").unwrap();
    assert_eq!(parsed.url.as_deref(), Some("memory"));
}

#[test]
fn debug_never_prints_credentials() {
    let config = StorageConfig {
        url: Some("mongodb://app:hunter2@db.internal/openhuman".into()),
        ..StorageConfig::default()
    };
    let shown = format!("{config:?}");
    assert!(!shown.contains("hunter2"), "{shown}");
    assert!(
        shown.contains("mongodb://***@db.internal/openhuman"),
        "{shown}"
    );
    assert_eq!(redact_url("sqlite:/tmp/x"), "sqlite:/tmp/x");
    assert_eq!(redact_url("mongodb://h/db"), "mongodb://h/db");
}

#[test]
fn redact_drops_query_and_fragment_tokens() {
    assert_eq!(
        redact_url(
            "mongodb://db.internal/openhuman?authMechanismProperties=AWS_SESSION_TOKEN%3Asecret"
        ),
        "mongodb://db.internal/openhuman?***"
    );
    assert_eq!(
        redact_url("mongodb://app:pw@db/x?token=secret#frag"),
        "mongodb://***@db/x?***"
    );
}

#[test]
fn journal_retention_defaults_to_thirty_days_and_reads_from_toml() {
    assert_eq!(StorageConfig::default().journal_retention_days, 30);
    let unset: StorageConfig = toml::from_str("url = \"memory\"").unwrap();
    assert_eq!(unset.journal_retention_days, 30);
    let set: StorageConfig = toml::from_str("journal_retention_days = 7").unwrap();
    assert_eq!(set.journal_retention_days, 7);
}

#[test]
fn redact_hides_userinfo_when_the_password_has_a_query_char() {
    assert_eq!(
        redact_url("mongodb://app:p/ss@db.internal/oh"),
        "mongodb://***@db.internal/oh"
    );
    // A `?` or `#` before the `@` is ambiguous (password or query): hide all.
    for url in [
        "mongodb://app:p?ss@db.internal/oh",
        "mongodb://app:p#ss@db.internal/oh",
    ] {
        assert_eq!(redact_url(url), "mongodb://***", "{url}");
    }
}

#[test]
fn redact_hides_a_query_value_that_holds_an_at() {
    assert_eq!(
        redact_url("mongodb://db/oh?password=@hunter2"),
        "mongodb://***"
    );
    assert_eq!(
        redact_url("mongodb://db/x?token=prefix@SECRET"),
        "mongodb://***"
    );
}

#[test]
fn redact_hides_userinfo_of_a_scheme_relative_url() {
    assert_eq!(redact_url("//app:hunter2@db.internal"), "//***@db.internal");
}

#[test]
fn redact_masks_whole_userinfo_of_a_schemeless_value_with_slashes_in_the_password() {
    for (url, shown) in [
        ("user:pa//ss@proxy.internal:8080", "***@proxy.internal:8080"),
        ("user:p//a//ss@proxy.internal", "***@proxy.internal"),
        ("proxy.internal:8080", "proxy.internal:8080"),
    ] {
        assert_eq!(redact_url(url), shown, "{url}");
    }
    assert_eq!(
        redact_url("http://user:pa//ss@proxy.internal:8080"),
        "http://***@proxy.internal:8080"
    );
}
