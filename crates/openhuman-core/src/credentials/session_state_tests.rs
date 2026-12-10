use super::*;
use crate::credentials::backend_credential::{
    backend_bearer_secret, direct_backend_credential, resolve_backend_credential,
    BackendCredential, LOCAL_SESSION_BACKEND_UNAVAILABLE,
};
use crate::credentials::profiles::{AuthProfile, AuthProfileKind, TokenSet};
use chrono::Utc;
use serde_json::json;
use std::collections::BTreeMap;
use tempfile::TempDir;

fn test_config(tmp: &TempDir) -> Config {
    let mut config = Config {
        workspace_dir: tmp.path().join("workspace"),
        action_dir: tmp.path().join("workspace"),
        config_path: tmp.path().join("config.toml"),
        ..Config::default()
    };
    // These fixtures test credential selection and issuer binding with fake
    // tokens. Secret encryption has dedicated module-backed coverage.
    config.secrets.encrypt = false;
    config
}

#[tokio::test]
async fn bound_session_token_release_requires_issuing_backend() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(&tmp);
    config.api_url = Some("https://issuer.example/".into());
    config.resolved_endpoints.control_plane_url = Some("https://issuer.example".into());
    let mut metadata = std::collections::HashMap::new();
    metadata.insert(
        SESSION_ISSUING_BACKEND_META.into(),
        "https://issuer.example".into(),
    );
    AuthService::from_config(&config)
        .store_provider_token(
            APP_SESSION_PROVIDER,
            DEFAULT_AUTH_PROFILE_NAME,
            "synthetic-session",
            metadata,
            true,
        )
        .await
        .unwrap();
    assert_eq!(
        get_session_token(&config).await.unwrap().as_deref(),
        Some("synthetic-session")
    );
    assert!(matches!(
        resolve_backend_credential(&config).await.unwrap(),
        BackendCredential::Session(_)
    ));
    let state = build_session_state(&config).await.unwrap();
    assert_eq!(
        state.issuing_backend.as_deref(),
        Some("https://issuer.example")
    );
    config.api_url = Some("https://different.example".into());
    config.resolved_endpoints.control_plane_url = Some("https://different.example".into());
    assert!(get_session_token(&config)
        .await
        .unwrap_err()
        .starts_with("SESSION_BACKEND_MISMATCH"));
    assert!(resolve_backend_credential(&config)
        .await
        .unwrap_err()
        .starts_with("SESSION_BACKEND_MISMATCH"));
    assert!(direct_backend_credential(&config, "test").await.is_none());
    crate::credentials::api_key::store_api_key(&config, "synthetic-key")
        .await
        .unwrap();
    assert!(matches!(
        resolve_backend_credential(&config).await.unwrap(),
        BackendCredential::ApiKey(_)
    ));
}

#[test]
fn issuing_backend_normalizes_origin_and_rejects_url_secrets() {
    assert_eq!(
        normalize_session_backend("HTTPS://ISSUER.EXAMPLE:443/path/").unwrap(),
        "https://issuer.example"
    );
    for invalid in [
        "https://operator:secret@issuer.example",
        "https://issuer.example?token=secret",
        "https://issuer.example#secret",
        "file:///private",
    ] {
        assert_eq!(
            normalize_session_backend(invalid).unwrap_err(),
            "invalid issuing backend"
        );
    }
    let legacy: AuthStateResponse = serde_json::from_value(
        json!({"isAuthenticated":false,"userId":null,"user":null,"profileId":null}),
    )
    .unwrap();
    assert!(legacy.issuing_backend.is_none());
}

// ── profile_name_or_default ────────────────────────────────────

#[test]
fn profile_name_or_default_returns_default_for_none_and_empty() {
    assert_eq!(profile_name_or_default(None), DEFAULT_AUTH_PROFILE_NAME);
    assert_eq!(profile_name_or_default(Some("")), DEFAULT_AUTH_PROFILE_NAME);
    assert_eq!(
        profile_name_or_default(Some("   ")),
        DEFAULT_AUTH_PROFILE_NAME
    );
}

#[test]
fn profile_name_or_default_returns_value_when_present() {
    assert_eq!(profile_name_or_default(Some("work")), "work");
    assert_eq!(profile_name_or_default(Some("  work  ")), "work");
}

#[test]
fn is_local_session_token_requires_local_signature_marker() {
    assert!(is_local_session_token("header.payload.local"));
    assert!(is_local_session_token("  header.payload.local  "));
    assert!(!is_local_session_token("header.payload.remote"));
    assert!(!is_local_session_token("header.payload.local.extra"));
    assert!(!is_local_session_token("not-a-jwt"));
}

#[test]
fn slugify_local_session_host_normalizes_machine_names() {
    assert_eq!(
        slugify_local_session_host("My MacBook Pro"),
        "my-macbook-pro"
    );
    assert_eq!(slugify_local_session_host("DESKTOP_123"), "desktop-123");
    assert_eq!(slugify_local_session_host("   "), "device");
    assert_eq!(slugify_local_session_host("---"), "device");
}

// ── parse_fields_value ─────────────────────────────────────────

#[test]
fn parse_fields_value_returns_empty_for_none() {
    let map = parse_fields_value(None).unwrap();
    assert!(map.is_empty());
}

#[test]
fn parse_fields_value_rejects_non_object() {
    let err = parse_fields_value(Some(json!("not an object"))).unwrap_err();
    assert!(err.contains("fields must be a JSON object"));
    assert!(parse_fields_value(Some(json!([1, 2]))).is_err());
    assert!(parse_fields_value(Some(json!(5))).is_err());
}

#[test]
fn parse_fields_value_rejects_empty_keys() {
    let err = parse_fields_value(Some(json!({"": "v"}))).unwrap_err();
    assert!(err.contains("empty keys"));
    let err = parse_fields_value(Some(json!({"   ": "v"}))).unwrap_err();
    assert!(err.contains("empty keys"));
}

#[test]
fn parse_fields_value_renders_scalar_values_as_strings() {
    let out = parse_fields_value(Some(json!({
        "s": "hello",
        "n": 42,
        "b": true,
        "nil": null,
        "obj": { "nested": 1 }
    })))
    .unwrap();
    assert_eq!(out.get("s"), Some(&"hello".to_string()));
    assert_eq!(out.get("n"), Some(&"42".to_string()));
    assert_eq!(out.get("b"), Some(&"true".to_string()));
    assert_eq!(out.get("nil"), Some(&String::new()));
    assert!(out.get("obj").unwrap().contains("nested"));
}

// ── profile_kind_label ─────────────────────────────────────────

#[test]
fn profile_kind_label_is_lowercase_string_form() {
    assert_eq!(profile_kind_label(AuthProfileKind::OAuth), "oauth");
    assert_eq!(profile_kind_label(AuthProfileKind::Token), "token");
}

// ── summarize_auth_profile ─────────────────────────────────────

fn profile_fixture(kind: AuthProfileKind, token: Option<&str>) -> AuthProfile {
    let now = Utc::now();
    AuthProfile {
        id: "p:default".into(),
        provider: "p".into(),
        profile_name: "default".into(),
        kind,
        account_id: Some("acct".into()),
        workspace_id: Some("ws".into()),
        token_set: match kind {
            AuthProfileKind::OAuth => Some(TokenSet {
                access_token: "at".into(),
                refresh_token: None,
                id_token: None,
                expires_at: None,
                token_type: None,
                scope: None,
            }),
            AuthProfileKind::Token => None,
        },
        token: token.map(str::to_string),
        metadata: BTreeMap::from([
            ("user_id".to_string(), "u1".to_string()),
            ("email".to_string(), "a@b.c".to_string()),
        ]),
        created_at: now,
        updated_at: now,
    }
}

#[test]
fn summarize_auth_profile_oauth_has_token_set_only() {
    let p = profile_fixture(AuthProfileKind::OAuth, None);
    let summary = summarize_auth_profile(&p);
    assert_eq!(summary.kind, "oauth");
    assert!(!summary.has_token);
    assert!(summary.has_token_set);
    assert_eq!(summary.account_id.as_deref(), Some("acct"));
    assert_eq!(summary.workspace_id.as_deref(), Some("ws"));
    // Metadata keys sorted
    assert_eq!(summary.metadata_keys, vec!["email", "user_id"]);
}

#[test]
fn summarize_auth_profile_token_has_token_only() {
    let p = profile_fixture(AuthProfileKind::Token, Some("raw-token"));
    let summary = summarize_auth_profile(&p);
    assert_eq!(summary.kind, "token");
    assert!(summary.has_token);
    assert!(!summary.has_token_set);
}

#[test]
fn summarize_auth_profile_treats_whitespace_token_as_missing() {
    let p = profile_fixture(AuthProfileKind::Token, Some("   "));
    let summary = summarize_auth_profile(&p);
    assert!(!summary.has_token);
}

// ── session_user_value ─────────────────────────────────────────

#[test]
fn session_user_value_returns_none_without_user_json() {
    let p = profile_fixture(AuthProfileKind::Token, Some("t"));
    assert!(session_user_value(&p).is_none());
}

#[test]
fn session_user_value_parses_stored_user_json_string() {
    let mut p = profile_fixture(AuthProfileKind::Token, Some("t"));
    p.metadata.insert(
        "user_json".into(),
        r#"{"id":"u1","name":"Alice"}"#.to_string(),
    );
    let v = session_user_value(&p).expect("user_json should parse");
    assert_eq!(v["id"], "u1");
    assert_eq!(v["name"], "Alice");
}

#[test]
fn session_user_value_returns_none_for_invalid_user_json() {
    let mut p = profile_fixture(AuthProfileKind::Token, Some("t"));
    p.metadata
        .insert("user_json".into(), "not valid json".to_string());
    assert!(session_user_value(&p).is_none());
}

// ── build_session_state / get_session_token ────────────────────

#[tokio::test]
async fn build_session_state_returns_unauthenticated_when_store_is_empty() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp);
    let state = build_session_state(&config).await.expect("state");
    assert!(!state.is_authenticated);
    assert!(state.user_id.is_none());
    assert!(state.user.is_none());
    assert!(state.profile_id.is_none());
}

#[tokio::test]
async fn get_session_token_returns_none_when_store_is_empty() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp);
    assert!(get_session_token(&config).await.unwrap().is_none());
}

/// Regression for CodeRabbit feedback on PR #2085: a profile whose
/// token is whitespace-only must come back as `None`, matching the
/// `is_authenticated` view (which trims + filters empty).
#[test]
fn session_token_from_profile_normalises_blank_tokens_to_none() {
    let p_blank = profile_fixture(AuthProfileKind::Token, Some("   "));
    assert!(session_token_from_profile(Some(&p_blank)).is_none());

    let p_empty = profile_fixture(AuthProfileKind::Token, Some(""));
    assert!(session_token_from_profile(Some(&p_empty)).is_none());

    let p_none = profile_fixture(AuthProfileKind::Token, None);
    assert!(session_token_from_profile(Some(&p_none)).is_none());

    let p_real = profile_fixture(AuthProfileKind::Token, Some("  tok  "));
    // Trim leaks into the returned value — this matches the
    // `is_authenticated` semantic that "  tok  " is a real token.
    assert_eq!(
        session_token_from_profile(Some(&p_real)).as_deref(),
        Some("tok")
    );
}

#[tokio::test]
async fn get_session_token_returns_stored_token_when_present() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp);
    let service = AuthService::from_config(&config);
    service
        .store_provider_token(
            APP_SESSION_PROVIDER,
            DEFAULT_AUTH_PROFILE_NAME,
            "raw-session-token",
            std::collections::HashMap::new(),
            true,
        )
        .await
        .expect("store token");
    assert_eq!(
        get_session_token(&config).await.unwrap().as_deref(),
        Some("raw-session-token")
    );
    let state = build_session_state(&config).await.unwrap();
    assert!(state.is_authenticated);
    assert!(state.profile_id.is_some());
}

#[tokio::test]
async fn backend_bearer_secret_prefers_api_key_and_returns_none_when_empty() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp);
    assert_eq!(backend_bearer_secret(&config).await.unwrap(), None);
    crate::credentials::api_key::store_api_key(&config, "th_test_key")
        .await
        .expect("store API key");
    assert_eq!(
        backend_bearer_secret(&config).await.unwrap().as_deref(),
        Some("th_test_key")
    );
}

#[tokio::test]
async fn backend_bearer_secret_falls_back_to_session_token() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp);
    AuthService::from_config(&config)
        .store_provider_token(
            APP_SESSION_PROVIDER,
            DEFAULT_AUTH_PROFILE_NAME,
            "raw-session-token",
            std::collections::HashMap::new(),
            true,
        )
        .await
        .expect("store session token");
    assert_eq!(
        backend_bearer_secret(&config).await.unwrap().as_deref(),
        Some("raw-session-token")
    );
}

#[tokio::test]
async fn offline_local_token_is_never_a_backend_bearer() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp);
    AuthService::from_config(&config)
        .store_provider_token(
            APP_SESSION_PROVIDER,
            DEFAULT_AUTH_PROFILE_NAME,
            "desktop.test.local",
            std::collections::HashMap::new(),
            true,
        )
        .await
        .unwrap();
    let error = resolve_backend_credential(&config).await.unwrap_err();
    assert_eq!(error, LOCAL_SESSION_BACKEND_UNAVAILABLE);
    assert!(crate::core::observability::is_backend_unavailable_message(
        &error
    ));
    // Regression (Sentry 36649): the local-session refusal must classify as
    // expected, not reach Sentry as an `rpc.invoke_method` error.
    assert!(matches!(
        crate::core::observability::expected_error_kind(&error),
        Some(crate::core::observability::ExpectedErrorKind::BackendUnavailable)
    ));
}

/// Regression: when both an app-session profile and a stored API key are
/// present, `auth.get_state` must report `credential: "api-key"`, matching
/// `resolve_backend_credential`'s precedence — every backend request the
/// runtime actually makes authenticates with the key, not the session, so
/// the state must not misidentify which credential is live.
#[tokio::test]
async fn build_session_state_prefers_the_api_key_over_a_present_session() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp);
    let service = AuthService::from_config(&config);
    let mut session_meta = std::collections::HashMap::new();
    session_meta.insert("user_id".to_string(), "user-123".to_string());
    service
        .store_provider_token(
            APP_SESSION_PROVIDER,
            DEFAULT_AUTH_PROFILE_NAME,
            "raw-session-token",
            session_meta,
            true,
        )
        .await
        .expect("store session token");
    crate::credentials::api_key::store_api_key(&config, "th_test_key")
        .await
        .expect("store api key");

    let state = build_session_state(&config).await.unwrap();
    assert!(state.is_authenticated);
    assert_eq!(
        state.credential.as_deref(),
        Some(crate::credentials::responses::CREDENTIAL_API_KEY),
        "the api key must win when both credentials are present: {state:?}"
    );
    assert!(
        state.user_id.is_none(),
        "an api-key state must not leak the session's user_id: {state:?}"
    );
}

// ── classify_session_token (local expiry precheck, #3297) ──────────

fn token_profile_with_expiry(token: Option<&str>, expires_at: Option<&str>) -> AuthProfile {
    let mut p = profile_fixture(AuthProfileKind::Token, token);
    match expires_at {
        Some(rfc3339) => {
            p.metadata
                .insert(SESSION_EXPIRES_AT_META.to_string(), rfc3339.to_string());
        }
        None => {
            p.metadata.remove(SESSION_EXPIRES_AT_META);
        }
    }
    p
}

#[test]
fn classify_absent_when_no_profile_or_empty_token() {
    let now = Utc::now();
    assert_eq!(classify_session_token(None, now), SessionTokenCheck::Absent);
    let p = token_profile_with_expiry(Some("   "), None);
    assert_eq!(
        classify_session_token(Some(&p), now),
        SessionTokenCheck::Absent
    );
}

#[test]
fn classify_live_when_no_recorded_expiry() {
    // exp-less / local sessions fall through to presence-only (401 net covers revocation).
    let now = Utc::now();
    let p = token_profile_with_expiry(Some("jwt-token"), None);
    assert_eq!(
        classify_session_token(Some(&p), now),
        SessionTokenCheck::Live("jwt-token".to_string())
    );
}

#[test]
fn classify_live_when_expiry_in_future() {
    let now = Utc::now();
    let future = (now + chrono::Duration::hours(1)).to_rfc3339();
    let p = token_profile_with_expiry(Some("jwt-token"), Some(&future));
    assert_eq!(
        classify_session_token(Some(&p), now),
        SessionTokenCheck::Live("jwt-token".to_string())
    );
}

#[test]
fn classify_expired_when_exp_in_past() {
    let now = Utc::now();
    let past = (now - chrono::Duration::hours(1)).to_rfc3339();
    let p = token_profile_with_expiry(Some("jwt-token"), Some(&past));
    assert_eq!(
        classify_session_token(Some(&p), now),
        SessionTokenCheck::Expired
    );
}

#[test]
fn classify_expired_within_skew_window() {
    // exp is technically in the future but inside the 30s skew → treat as expired
    // so an in-flight request can't race the boundary into a 401.
    let now = Utc::now();
    let soon = (now + chrono::Duration::seconds(10)).to_rfc3339();
    let p = token_profile_with_expiry(Some("jwt-token"), Some(&soon));
    assert_eq!(
        classify_session_token(Some(&p), now),
        SessionTokenCheck::Expired
    );
}

// ── direct_backend_credential ──────────────────────────────────

#[tokio::test]
async fn direct_backend_credential_skips_without_a_usable_credential() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp);
    // Signed out: nothing to authenticate a direct backend call with.
    assert!(direct_backend_credential(&config, "test").await.is_none());

    // The offline local session has no TinyHumans account (Sentry 36649).
    AuthService::from_config(&config)
        .store_provider_token(
            APP_SESSION_PROVIDER,
            DEFAULT_AUTH_PROFILE_NAME,
            "desktop.test.local",
            std::collections::HashMap::new(),
            true,
        )
        .await
        .unwrap();
    assert!(direct_backend_credential(&config, "test").await.is_none());
}

#[tokio::test]
async fn direct_backend_credential_returns_a_live_session() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(&tmp);
    AuthService::from_config(&config)
        .store_provider_token(
            APP_SESSION_PROVIDER,
            DEFAULT_AUTH_PROFILE_NAME,
            "raw-session-token",
            std::collections::HashMap::new(),
            true,
        )
        .await
        .unwrap();
    // The gate is "a control plane was resolved onto the config".
    config.resolved_endpoints.control_plane_url = Some("https://api.example.test".into());
    assert_eq!(
        direct_backend_credential(&config, "test").await,
        Some(BackendCredential::Session("raw-session-token".into()))
    );
}

#[test]
fn only_two_profiles_of_this_installation_make_a_profile_switch() {
    let tmp = tempfile::tempdir().unwrap();
    let _env = crate::config::test_env::EnvVarGuard::locked().with("HOME", tmp.path());
    let root = crate::config::default_root_openhuman_dir().unwrap();
    let local = root.join("users/local/.secret_key");
    let user = root.join("users/u1/.secret_key");
    let elsewhere = tmp.path().join("scratch/.secret_key");

    assert!(is_profile_switch(&local, &user));
    assert!(is_profile_switch(&user, &local));
    assert!(!is_profile_switch(&user, &user));
    assert!(
        !is_profile_switch(&elsewhere, &user),
        "another root is not this installation"
    );
    assert!(!is_profile_switch(&user, &elsewhere));
}

#[test]
fn a_bound_session_is_released_only_to_an_endpoint_on_its_issuing_origin() {
    let mut bound = profile_fixture(AuthProfileKind::Token, Some("header.payload.signature"));
    bound.metadata.insert(
        SESSION_ISSUING_BACKEND_META.into(),
        "https://issuer.example".into(),
    );

    assert!(check_session_endpoint(Some(&bound), "https://issuer.example/openai/v1").is_ok());
    assert!(check_session_endpoint(Some(&bound), "https://issuer.example").is_ok());
    for endpoint in [
        "https://other.example/openai/v1",
        "https://issuer.example:8443/openai/v1",
        "http://issuer.example/openai/v1",
        "not a url",
    ] {
        assert!(
            check_session_endpoint(Some(&bound), endpoint)
                .unwrap_err()
                .starts_with("SESSION_BACKEND_MISMATCH"),
            "{endpoint}"
        );
    }
}

#[test]
fn unbound_local_and_absent_sessions_have_no_endpoint_restriction() {
    let unbound = profile_fixture(AuthProfileKind::Token, Some("header.payload.signature"));
    let mut local = profile_fixture(AuthProfileKind::Token, Some("header.payload.local"));
    local.metadata.insert(
        SESSION_ISSUING_BACKEND_META.into(),
        "https://issuer.example".into(),
    );

    assert!(check_session_endpoint(Some(&unbound), "https://other.example/openai/v1").is_ok());
    assert!(check_session_endpoint(Some(&local), "https://other.example/openai/v1").is_ok());
    assert!(check_session_endpoint(None, "https://other.example/openai/v1").is_ok());
}
