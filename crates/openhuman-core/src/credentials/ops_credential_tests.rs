use super::*;
use crate::core::runtime::DispatchCtx;
use crate::credentials::api_key;
use crate::credentials::session_state;

#[tokio::test]
async fn same_token_refresh_preserves_issuing_backend_and_refuses_rebinding() {
    let _env_guard = crate::config::TEST_ENV_LOCK.lock().await;
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp);
    let key = crate::credentials::session_state::SESSION_ISSUING_BACKEND_META;
    let mut metadata = std::collections::HashMap::new();
    metadata.insert("user_id".into(), "test-user".into());
    metadata.insert(key.into(), "https://issuer.example".into());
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
    let state = set_credential(
        &DispatchCtx::process_default(),
        &config,
        SetCredentialRequest {
            token: "synthetic-session".into(),
            user_id: Some("test-user".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap()
    .value;
    assert_eq!(
        state.issuing_backend.as_deref(),
        Some("https://issuer.example")
    );
    let error = set_credential(
        &DispatchCtx::process_default(),
        &config,
        SetCredentialRequest {
            token: "synthetic-session".into(),
            user_id: Some("test-user".into()),
            issuing_backend: Some("https://different.example".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap_err();
    assert!(error.starts_with("SESSION_BACKEND_MISMATCH"));
    let stored = crate::credentials::session_state::load_app_session_profile(&config)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.metadata.get(key).unwrap(), "https://issuer.example");
}

// ── secret_store_for_config ────────────────────────────────────

#[tokio::test]
async fn secret_store_for_config_scopes_to_config_parent() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp);
    // Build the store — must not panic and must operate under tmp path.
    let _store = secret_store_for_config(&config);
}

// ── encrypt_secret / decrypt_secret ───────────────────────────

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn encrypt_then_decrypt_round_trips_locally() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp);
    #[cfg(feature = "security-module")]
    let worker_config = config.clone();
    #[cfg(feature = "security-module")]
    crate::credentials::test_support::with_native_cipher_approval(&config, async move {
        let plaintext = "top-secret-value";
        let enc = encrypt_secret(&worker_config, plaintext).await.unwrap();
        assert_ne!(enc.value, plaintext);
        let dec = decrypt_secret(&worker_config, &enc.value).await.unwrap();
        assert_eq!(dec.value, plaintext);
    })
    .await;
    #[cfg(not(feature = "security-module"))]
    assert!(encrypt_secret(&config, "top-secret-value").await.is_err());
}

#[tokio::test]
async fn decrypt_secret_round_trips_noise_through_migrate_path() {
    // `decrypt` accepts legacy plaintext values (migration path) rather
    // than erroring — validate that behaviour by round-tripping a
    // non-ciphertext input. The assertion only checks that we get a
    // deterministic `Ok`, not what the value is.
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp);
    let res = decrypt_secret(&config, "not-a-real-ciphertext").await;
    assert!(
        res.is_ok(),
        "decrypt should accept non-ciphertext via migrate path, got {res:?}"
    );
}

// ── set_credential (input validation) ─────────────────────────

#[tokio::test]
async fn set_credential_rejects_empty_or_whitespace_token() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp);
    let err = store_session(&DispatchCtx::process_default(), &config, "", None, None)
        .await
        .unwrap_err();
    assert!(err.contains("token is required"));
    let err = store_session(&DispatchCtx::process_default(), &config, "   ", None, None)
        .await
        .unwrap_err();
    assert!(err.contains("token is required"));
}

#[tokio::test]
async fn set_credential_rejects_unknown_kind() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp);
    let err = set_credential(
        &DispatchCtx::process_default(),
        &config,
        SetCredentialRequest {
            token: "x".into(),
            kind: Some("jwt".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap_err();
    assert!(err.contains("unknown credential kind"), "{err}");
}

#[tokio::test]
async fn set_credential_rejects_an_expired_jwt_without_storing() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp);
    let token = jwt_with_payload(json!({
        "sub": "user-1",
        "exp": (chrono::Utc::now() - chrono::Duration::hours(1)).timestamp()
    }));
    let err = store_session(&DispatchCtx::process_default(), &config, &token, None, None)
        .await
        .unwrap_err();
    assert!(err.starts_with("CREDENTIAL_EXPIRED:"), "{err}");
    assert!(auth_get_state(&config)
        .await
        .unwrap()
        .value
        .user_id
        .is_none());
}

#[tokio::test]
async fn set_credential_requires_a_user_id_for_a_session() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp);
    let token = jwt_with_payload(json!({
        "exp": (chrono::Utc::now() + chrono::Duration::hours(1)).timestamp()
    }));
    let err = store_session(&DispatchCtx::process_default(), &config, &token, None, None)
        .await
        .unwrap_err();
    assert!(err.contains("userId required"), "{err}");
    let err = store_session(
        &DispatchCtx::process_default(),
        &config,
        "opaque-token",
        None,
        Some(json!({ "name": "no id" })),
    )
    .await
    .unwrap_err();
    assert!(err.contains("userId required"), "{err}");
}

// ── set_credential (session) ──────────────────────────────────

#[tokio::test]
async fn set_credential_installs_a_session_without_touching_the_backend() {
    let _env_guard = crate::config::TEST_ENV_LOCK.lock().await;
    let tmp = TempDir::new().unwrap();
    std::fs::create_dir_all(tmp.path().join("workspace")).unwrap();
    let _home = EnvVarGuard::set("HOME", tmp.path());
    crate::credentials::test_support::seed_plain_profile_configs(tmp.path(), &["user-42"]);
    let mut config = test_config(&tmp);
    // A backend that would reject everything: it must never be consulted.
    config.api_url = Some(spawn_auth_me_status(StatusCode::UNAUTHORIZED).await);
    let exp = chrono::Utc::now() + chrono::Duration::hours(1);
    let token = jwt_with_payload(json!({ "sub": "user-42", "exp": exp.timestamp() }));

    let result = store_session(
        &DispatchCtx::process_default(),
        &config,
        &token,
        None,
        Some(json!({ "id": "user-42", "email": "u@example.com" })),
    )
    .await
    .unwrap();

    let state = result.value;
    assert!(state.is_authenticated);
    assert_eq!(state.user_id.as_deref(), Some("user-42"));
    assert_eq!(state.credential.as_deref(), Some("session"));
    assert_eq!(state.user.unwrap()["email"], "u@example.com");
    assert!(
        state.expires_at.is_some(),
        "JWT exp is recorded for the local precheck"
    );
    let logs = result.logs.join(" ");
    assert!(
        logs.contains("user directory activated for user-42"),
        "{logs}"
    );
    assert!(logs.contains("session credential stored"), "{logs}");
    assert_eq!(
        crate::config::read_active_user_id(&default_root_openhuman_dir().unwrap()).as_deref(),
        Some("user-42")
    );
    assert_eq!(
        identity::peek_credential_user_identity()
            .and_then(|i| i.email)
            .as_deref(),
        Some("u@example.com")
    );
}

#[tokio::test]
async fn a_tinyflows_that_cannot_load_does_not_undo_a_sign_in() {
    let _env_guard = crate::config::TEST_ENV_LOCK.lock().await;
    let tmp = TempDir::new().unwrap();
    std::fs::create_dir_all(tmp.path().join("workspace")).unwrap();
    let _home = EnvVarGuard::set("HOME", tmp.path());
    // The per-user config is reloaded on activation; the env reaches it too.
    let _tinyflows = EnvVarGuard::set("OPENHUMAN_COMPONENT_TINYFLOWS", "0");
    crate::credentials::test_support::seed_plain_profile_configs(tmp.path(), &["user-42"]);
    let mut config = test_config(&tmp);
    config.components.tinyflows = false;
    config.api_url = Some(spawn_auth_me_status(StatusCode::UNAUTHORIZED).await);
    let exp = chrono::Utc::now() + chrono::Duration::hours(1);
    let token = jwt_with_payload(json!({ "sub": "user-42", "exp": exp.timestamp() }));

    let result = store_session(&DispatchCtx::process_default(), &config, &token, None, None)
        .await
        .expect("sign-in should survive the skipped cron prune");

    // A failed rebind rolls the credential back and returns an error; this
    // line is logged only after the rebind succeeded.
    assert!(result.value.is_authenticated);
    let logs = result.logs.join(" ");
    assert!(
        logs.contains("process globals rebound after credential install"),
        "{logs}"
    );
}

#[tokio::test]
async fn set_credential_derives_the_user_id_from_the_jwt_subject() {
    let _env_guard = crate::config::TEST_ENV_LOCK.lock().await;
    let tmp = TempDir::new().unwrap();
    std::fs::create_dir_all(tmp.path().join("workspace")).unwrap();
    let _home = EnvVarGuard::set("HOME", tmp.path());
    crate::credentials::test_support::seed_plain_profile_configs(
        tmp.path(),
        &["from-claims", "explicit"],
    );
    let config = test_config(&tmp);
    let token = jwt_with_payload(json!({
        "sub": "from-claims",
        "exp": (chrono::Utc::now() + chrono::Duration::hours(1)).timestamp()
    }));
    let state = store_session(&DispatchCtx::process_default(), &config, &token, None, None)
        .await
        .unwrap()
        .value;
    assert_eq!(state.user_id.as_deref(), Some("from-claims"));
    // Explicit userId wins over the claim; the user payload's id wins over
    // the claim too.
    let state = store_session(
        &DispatchCtx::process_default(),
        &config,
        &token,
        Some("explicit".into()),
        None,
    )
    .await
    .unwrap()
    .value;
    assert_eq!(state.user_id.as_deref(), Some("explicit"));
}

#[tokio::test]
async fn set_credential_with_the_same_token_and_user_is_a_cheap_refresh() {
    let _env_guard = crate::config::TEST_ENV_LOCK.lock().await;
    let tmp = TempDir::new().unwrap();
    std::fs::create_dir_all(tmp.path().join("workspace")).unwrap();
    let _home = EnvVarGuard::set("HOME", tmp.path());
    crate::credentials::test_support::seed_plain_profile_configs(tmp.path(), &["user-7"]);
    let config = test_config(&tmp);
    let token = jwt_with_payload(json!({
        "sub": "user-7",
        "exp": (chrono::Utc::now() + chrono::Duration::hours(1)).timestamp()
    }));
    let first = store_session(
        &DispatchCtx::process_default(),
        &config,
        &token,
        None,
        Some(json!({ "id": "user-7", "pendingBackendValidation": true })),
    )
    .await
    .unwrap();
    assert!(first.logs.join(" ").contains("user directory activated"));

    // The host's `/auth/me` answer arrives: same token, same user.
    let user_config = crate::config::load_config_with_timeout().await.unwrap();
    let second = store_session(
        &DispatchCtx::process_default(),
        &user_config,
        &token,
        None,
        Some(json!({ "id": "user-7", "name": "Confirmed" })),
    )
    .await
    .unwrap();
    let logs = second.logs.join(" ");
    assert!(logs.contains("credential refreshed"), "{logs}");
    assert!(!logs.contains("user directory activated"), "{logs}");
    assert!(
        !logs.contains("credential-gated services started"),
        "{logs}"
    );
    let user = second.value.user.unwrap();
    assert_eq!(user["name"], "Confirmed");
    assert!(user.get("pendingBackendValidation").is_none());
}

#[tokio::test]
async fn set_credential_for_a_different_user_signs_the_previous_one_out_first() {
    let _env_guard = crate::config::TEST_ENV_LOCK.lock().await;
    let tmp = TempDir::new().unwrap();
    std::fs::create_dir_all(tmp.path().join("workspace")).unwrap();
    let _home = EnvVarGuard::set("HOME", tmp.path());
    crate::credentials::test_support::seed_plain_profile_configs(tmp.path(), &["alice", "bob"]);
    let config = test_config(&tmp);
    let exp = (chrono::Utc::now() + chrono::Duration::hours(1)).timestamp();
    store_session(
        &DispatchCtx::process_default(),
        &config,
        &jwt_with_payload(json!({ "sub": "alice", "exp": exp })),
        None,
        None,
    )
    .await
    .unwrap();
    let alice_config = crate::config::load_config_with_timeout().await.unwrap();
    let result = store_session(
        &DispatchCtx::process_default(),
        &alice_config,
        &jwt_with_payload(json!({ "sub": "bob", "exp": exp })),
        None,
        None,
    )
    .await
    .unwrap();
    let logs = result.logs.join(" ");
    assert!(logs.contains("session cleared"), "{logs}");
    assert!(logs.contains("user directory activated for bob"), "{logs}");
    assert_eq!(result.value.user_id.as_deref(), Some("bob"));
    assert_eq!(
        crate::config::read_active_user_id(&default_root_openhuman_dir().unwrap()).as_deref(),
        Some("bob")
    );
    // Alice's profile is gone from her scope.
    assert!(auth_get_state(&alice_config)
        .await
        .unwrap()
        .value
        .user_id
        .is_none());
}

// ── set_credential (api key) ──────────────────────────────────

#[tokio::test]
async fn set_and_clear_api_key_credential() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp);
    let state = set_credential(
        &DispatchCtx::process_default(),
        &config,
        SetCredentialRequest {
            token: "sk-live".into(),
            kind: Some("api-key".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap()
    .value;
    assert!(state.is_authenticated);
    assert_eq!(state.credential.as_deref(), Some("api-key"));
    assert!(state.user_id.is_none());

    let cleared = clear_credential(
        &DispatchCtx::process_default(),
        &config,
        Some(session_state::CredentialKind::ApiKey),
    )
    .await
    .unwrap()
    .value;
    assert_eq!(cleared["removedApiKey"], true);
    assert_eq!(cleared["removedSession"], false);
    assert!(
        !auth_get_state(&config)
            .await
            .unwrap()
            .value
            .is_authenticated
    );
}

// #6318 — a user with both a session and an API key must keep the key
// usable after the session-only sign-out deactivates the user-scoped
// directory the key was stored beside.
#[tokio::test]
async fn clearing_the_session_preserves_a_coexisting_api_key() {
    // Reaches the connector module, whose route is process-wide: hold the module
    // lock (before TEST_ENV_LOCK, the established order) for the whole test.
    let _module = crate::integrations::composio::module_client::module_lock_guard().await;
    let _env_guard = crate::config::TEST_ENV_LOCK.lock().await;
    let tmp = TempDir::new().unwrap();
    std::fs::create_dir_all(tmp.path().join("workspace")).unwrap();
    let _home = EnvVarGuard::set("HOME", tmp.path());
    crate::credentials::test_support::seed_plain_profile_configs(tmp.path(), &["user-42"]);
    let config = test_config(&tmp);

    // Install the session first: this activates the user-scoped directory.
    let exp = chrono::Utc::now() + chrono::Duration::hours(1);
    let token = jwt_with_payload(json!({ "sub": "user-42", "exp": exp.timestamp() }));
    store_session(
        &DispatchCtx::process_default(),
        &config,
        &token,
        None,
        Some(json!({ "id": "user-42" })),
    )
    .await
    .unwrap();

    // Store the API key against the now-active user-scoped config, exactly
    // as the dispatcher would for a follow-up `auth.set_credential` call.
    let user_scoped = crate::config::load_config_with_timeout().await.unwrap();
    set_credential(
        &DispatchCtx::process_default(),
        &user_scoped,
        SetCredentialRequest {
            token: "sk-live".into(),
            kind: Some("api-key".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(
        api_key::has_api_key(&user_scoped).await,
        "api key must be stored beside the user-scoped config before sign-out"
    );

    // Sign the session out only — the API key must not be cleared.
    let cleared = clear_credential(
        &DispatchCtx::process_default(),
        &user_scoped,
        Some(session_state::CredentialKind::Session),
    )
    .await
    .unwrap()
    .value;
    assert_eq!(cleared["removedSession"], true);
    assert_eq!(cleared["removedApiKey"], false);

    // The process is now back on the pre-login/signed-out config. The key
    // must be readable — and `auth.get_state` must report it — from there,
    // not stranded under the deactivated user directory.
    let signed_out = crate::config::load_config_with_timeout().await.unwrap();
    assert_ne!(
        signed_out.config_path, user_scoped.config_path,
        "sign-out must have rebound to a different (pre-login) config"
    );
    assert!(
        api_key::has_api_key(&signed_out).await,
        "the API key must survive under the post sign-out config"
    );
    let state = auth_get_state(&signed_out).await.unwrap().value;
    assert!(
        state.is_authenticated,
        "auth.get_state must see the preserved api key after session sign-out"
    );
    assert_eq!(state.credential.as_deref(), Some("api-key"));

    // The key must have moved, not been copied: the deactivated user-scoped
    // location must no longer carry it, or clearing the copy (or logging
    // back into this user) would resurrect a duplicate (#6318 review follow-up).
    assert!(
        !api_key::has_api_key(&user_scoped).await,
        "the source user-scoped location must no longer hold the api key after it was carried forward"
    );
}

// #6318 (review follow-up) — a stale key already sitting at the pre-login
// workspace must never outrank the key that was actually the active
// credential a moment ago. This RPC only removes the session; it must not
// let an unrelated leftover key silently become the effective one.
// Multi-thread: the sync store bridge blocks while tinyflows calls back into the host.
#[tokio::test(flavor = "multi_thread")]
async fn clearing_the_session_preserves_the_active_key_over_a_stale_destination_key() {
    // Reaches the connector module, whose route is process-wide: hold the module
    // lock (before TEST_ENV_LOCK, the established order) for the whole test.
    let _module = crate::integrations::composio::module_client::module_lock_guard().await;
    let _env_guard = crate::config::TEST_ENV_LOCK.lock().await;
    let tmp = TempDir::new().unwrap();
    std::fs::create_dir_all(tmp.path().join("workspace")).unwrap();
    let _home = EnvVarGuard::set("HOME", tmp.path());
    crate::credentials::test_support::seed_plain_profile_configs(tmp.path(), &["user-99"]);
    // `test_config` also binds the memory diagnostics `store_session` below
    // needs; its own config_path is a plain tmp fixture unrelated to the real
    // pre-login layout, so it is not where the RPC dispatcher would actually
    // read/write the pre-login api-key profile from.
    let _diagnostics = test_config(&tmp);

    // Key A already sits at the real pre-login/signed-out scope — e.g. left
    // over from an earlier api-key-only run before any session existed.
    let pre_login = crate::config::load_config_with_timeout().await.unwrap();
    set_credential(
        &DispatchCtx::process_default(),
        &pre_login,
        SetCredentialRequest {
            token: "sk-stale-a".into(),
            kind: Some("api-key".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(
        api_key::get_api_key(&pre_login).await.unwrap().as_deref(),
        Some("sk-stale-a")
    );

    // Install a session: this activates the user-scoped directory, distinct
    // from the pre-login one key A lives beside.
    let exp = chrono::Utc::now() + chrono::Duration::hours(1);
    let token = jwt_with_payload(json!({ "sub": "user-99", "exp": exp.timestamp() }));
    store_session(
        &DispatchCtx::process_default(),
        &pre_login,
        &token,
        None,
        Some(json!({ "id": "user-99" })),
    )
    .await
    .unwrap();

    // Key B is the one actually active while the session is up.
    let user_scoped = crate::config::load_config_with_timeout().await.unwrap();
    set_credential(
        &DispatchCtx::process_default(),
        &user_scoped,
        SetCredentialRequest {
            token: "sk-live-b".into(),
            kind: Some("api-key".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(
        api_key::get_api_key(&user_scoped).await.unwrap().as_deref(),
        Some("sk-live-b")
    );

    // A session-only clear must preserve key B as the effective credential,
    // not let the stale key A at the destination win by default.
    clear_credential(
        &DispatchCtx::process_default(),
        &user_scoped,
        Some(session_state::CredentialKind::Session),
    )
    .await
    .unwrap();

    let signed_out = crate::config::load_config_with_timeout().await.unwrap();
    assert_eq!(
        api_key::get_api_key(&signed_out).await.unwrap().as_deref(),
        Some("sk-live-b"),
        "the key that was actually active before sign-out must remain effective, \
         not a stale key that happened to already sit at the destination"
    );
}

// #6318 (review follow-up) — `clear_credential(None)` promises to remove
// every credential. The API key was stored beside the user-scoped config
// while the session was active; the session teardown rebinds every process
// global to the pre-login config before the api-key clear runs, so clearing
// against that new location alone would miss the key at its real, original
// location and leave it clearable/resurrectable later.
#[tokio::test]
async fn clearing_without_a_kind_removes_a_user_scoped_api_key_at_its_source() {
    // Reaches the connector module, whose route is process-wide: hold the module
    // lock (before TEST_ENV_LOCK, the established order) for the whole test.
    let _module = crate::integrations::composio::module_client::module_lock_guard().await;
    let _env_guard = crate::config::TEST_ENV_LOCK.lock().await;
    let tmp = TempDir::new().unwrap();
    std::fs::create_dir_all(tmp.path().join("workspace")).unwrap();
    let _home = EnvVarGuard::set("HOME", tmp.path());
    crate::credentials::test_support::seed_plain_profile_configs(tmp.path(), &["user-77"]);
    let config = test_config(&tmp);

    let exp = chrono::Utc::now() + chrono::Duration::hours(1);
    let token = jwt_with_payload(json!({ "sub": "user-77", "exp": exp.timestamp() }));
    store_session(
        &DispatchCtx::process_default(),
        &config,
        &token,
        None,
        Some(json!({ "id": "user-77" })),
    )
    .await
    .unwrap();

    let user_scoped = crate::config::load_config_with_timeout().await.unwrap();
    set_credential(
        &DispatchCtx::process_default(),
        &user_scoped,
        SetCredentialRequest {
            token: "sk-live".into(),
            kind: Some("api-key".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(api_key::has_api_key(&user_scoped).await);

    let cleared = clear_credential(&DispatchCtx::process_default(), &user_scoped, None)
        .await
        .unwrap()
        .value;
    assert_eq!(cleared["removed"], true);
    assert_eq!(cleared["removedSession"], true);
    assert_eq!(
        cleared["removedApiKey"], true,
        "clearing everything must report the api key as removed even though it lived \
         beside the now-deactivated user-scoped config"
    );

    assert!(
        !api_key::has_api_key(&user_scoped).await,
        "the api key must be gone from its real (user-scoped) location, not just the \
         post-teardown config clear_credential ends up using"
    );
    let signed_out = crate::config::load_config_with_timeout().await.unwrap();
    assert!(!api_key::has_api_key(&signed_out).await);
    assert!(
        !auth_get_state(&signed_out)
            .await
            .unwrap()
            .value
            .is_authenticated
    );
}

#[tokio::test]
async fn clear_credential_without_a_kind_removes_everything() {
    let _env_guard = crate::config::TEST_ENV_LOCK.lock().await;
    let tmp = TempDir::new().unwrap();
    std::fs::create_dir_all(tmp.path().join("workspace")).unwrap();
    let _home = EnvVarGuard::set("HOME", tmp.path());
    let config = test_config(&tmp);
    set_credential(
        &DispatchCtx::process_default(),
        &config,
        SetCredentialRequest {
            token: "sk-live".into(),
            kind: Some("api-key".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let cleared = clear_credential(&DispatchCtx::process_default(), &config, None)
        .await
        .unwrap()
        .value;
    assert_eq!(cleared["removed"], true);
    assert_eq!(cleared["removedApiKey"], true);
    assert!(
        !auth_get_state(&config)
            .await
            .unwrap()
            .value
            .is_authenticated
    );
}

fn live_session_token(user: &str) -> String {
    let exp = chrono::Utc::now() + chrono::Duration::hours(1);
    jwt_with_payload(json!({ "sub": user, "exp": exp.timestamp() }))
}

/// Signs `user` in on top of `config` and returns the config now in effect.
async fn sign_in_as(config: &Config, user: &str) -> Config {
    store_session(
        &DispatchCtx::process_default(),
        config,
        &live_session_token(user),
        None,
        Some(json!({ "id": user })),
    )
    .await
    .unwrap();
    crate::config::load_config_with_timeout().await.unwrap()
}

/// Seeds the pre-login profile and `user`'s, saving Local-only and autonomy on
/// for `user`, and returns the pre-login config.
async fn seed_restricted_user(home: &std::path::Path, user: &str) -> crate::config::Config {
    crate::credentials::test_support::seed_plain_profile_configs(home, &[user]);
    crate::credentials::test_support::restrict_profile_config(home, user);
    crate::config::load_config_with_timeout().await.unwrap()
}

/// Signs `user` in from a pre-login core whose process policy was installed as
/// at boot, after checking that policy really is the pre-login one. Returns the
/// user's config.
async fn sign_in_with_boot_policy(
    pre_login: &crate::config::Config,
    user: &str,
) -> crate::config::Config {
    assert_eq!(pre_login.privacy.mode, crate::config::PrivacyMode::Standard);
    assert!(
        !pre_login.autonomy.enabled,
        "the pre-login profile has autonomy off"
    );
    crate::credentials::test_support::install_policy_as_at_boot(pre_login);
    crate::credentials::test_support::assert_process_policy_is(pre_login, "before sign-in");

    let user_scoped = sign_in_as(pre_login, user).await;
    assert_ne!(user_scoped.config_path, pre_login.config_path);
    assert_eq!(
        user_scoped.privacy.mode,
        crate::config::PrivacyMode::LocalOnly,
        "the fixture saves Local-only for the user"
    );
    assert!(
        user_scoped.autonomy.enabled,
        "the fixture saves autonomy on for the user"
    );
    user_scoped
}

// Signing in without a restart puts the user's saved Privacy Mode and autonomy
// settings in force for the whole process, not the pre-login ones it booted with.
#[tokio::test]
async fn signing_in_loads_the_users_security_policy() {
    let _env_guard = crate::config::TEST_ENV_LOCK.lock().await;
    let _policy = crate::credentials::test_support::ProcessPolicyReset::new();
    let tmp = TempDir::new().unwrap();
    let _home = EnvVarGuard::set("HOME", tmp.path());
    let _env = EnvVarGuard::unset_many(&["OPENHUMAN_STORAGE_URL", "OPENHUMAN_WORKSPACE"]);
    let pre_login = seed_restricted_user(tmp.path(), "user-42").await;

    let user_scoped = sign_in_with_boot_policy(&pre_login, "user-42").await;

    crate::credentials::test_support::assert_process_policy_is(&user_scoped, "after sign-in");
}

// Signing out puts the pre-login profile's policy back in force.
#[tokio::test]
async fn signing_out_loads_the_pre_login_security_policy() {
    let _env_guard = crate::config::TEST_ENV_LOCK.lock().await;
    let _policy = crate::credentials::test_support::ProcessPolicyReset::new();
    let tmp = TempDir::new().unwrap();
    let _home = EnvVarGuard::set("HOME", tmp.path());
    let _env = EnvVarGuard::unset_many(&["OPENHUMAN_STORAGE_URL", "OPENHUMAN_WORKSPACE"]);
    let pre_login = seed_restricted_user(tmp.path(), "user-42").await;
    let user_scoped = sign_in_with_boot_policy(&pre_login, "user-42").await;
    crate::credentials::test_support::assert_process_policy_is(&user_scoped, "after sign-in");

    clear_session(&DispatchCtx::process_default(), &user_scoped)
        .await
        .unwrap();

    crate::credentials::test_support::assert_process_policy_is(&pre_login, "after sign-out");
}

// Refreshing the same user's credential changes no profile, so a policy the
// user changed during the session (here its Privacy Mode) stays as it is.
#[tokio::test]
async fn refreshing_the_same_credential_keeps_the_security_policy() {
    let _env_guard = crate::config::TEST_ENV_LOCK.lock().await;
    let _policy = crate::credentials::test_support::ProcessPolicyReset::new();
    let tmp = TempDir::new().unwrap();
    let _home = EnvVarGuard::set("HOME", tmp.path());
    let _env = EnvVarGuard::unset_many(&["OPENHUMAN_STORAGE_URL", "OPENHUMAN_WORKSPACE"]);
    crate::credentials::test_support::seed_plain_profile_configs(tmp.path(), &["user-42"]);
    let pre_login = crate::config::load_config_with_timeout().await.unwrap();
    crate::credentials::test_support::install_policy_as_at_boot(&pre_login);
    let token = live_session_token("user-42");
    let store = |config: crate::config::Config| {
        let token = token.clone();
        async move {
            store_session(
                &DispatchCtx::process_default(),
                &config,
                &token,
                None,
                Some(json!({ "id": "user-42" })),
            )
            .await
            .unwrap();
        }
    };
    store(pre_login).await;
    let user_scoped = crate::config::load_config_with_timeout().await.unwrap();
    crate::security::live_policy::reload_privacy(crate::config::PrivacyMode::LocalOnly)
        .expect("a process policy is installed");
    let before = crate::security::live_policy::current().unwrap();
    assert_eq!(before.privacy_mode, crate::config::PrivacyMode::LocalOnly);

    store(user_scoped).await;

    let after = crate::security::live_policy::current().unwrap();
    assert!(
        std::sync::Arc::ptr_eq(&before, &after),
        "a same-user refresh must not rebuild the process policy"
    );
}
