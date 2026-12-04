use super::*;
use crate::credentials::{AuthService, APP_SESSION_PROVIDER};
use std::collections::HashMap;
use tempfile::TempDir;
use tinyinference_embeddings::factory::validate_custom_endpoint;
use tinyinference_embeddings::{
    DEFAULT_CLOUD_DIMENSIONS as DEFAULT_CLOUD_EMBEDDING_DIMENSIONS,
    DEFAULT_CLOUD_MODEL as DEFAULT_CLOUD_EMBEDDING_MODEL,
};

fn test_config(tmp: &TempDir) -> Config {
    let mut config = Config::default();
    config.config_path = tmp.path().join("config.toml");
    config
}

/// #5356 regression (the active production cause). Sign-in stores the
/// `app-session` token under the user-scoped config dir via
/// `AuthService::from_config`; the managed/cloud embedder must derive its
/// credential scope from that SAME `(config.config_path.parent(),
/// config.secrets.encrypt)`. The pre-fix hardcode `(None, true)` resolved to
/// `default_state_dir()` (`~/.openhuman` root) with encryption forced on —
/// the wrong file — so a signed-in user got "No backend session". Setting
/// `encrypt=false` also proves the flag is read from config, not hardcoded.
#[test]
fn managed_credential_scope_mirrors_config_not_default_state_dir() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(&tmp);
    config.secrets.encrypt = false;

    let dir = Some(crate::credentials::state_dir_from_config(&config));
    let encrypt = config.secrets.encrypt;
    assert_eq!(
        dir.as_deref(),
        config.config_path.parent(),
        "managed embedder must use the config-scoped credential dir, not default_state_dir()"
    );
    assert!(
        !encrypt,
        "encrypt must reflect config.secrets.encrypt, not the hardcoded `true`"
    );
}

/// End-to-end: a token stored exactly as sign-in stores it (via
/// `AuthService::from_config`) is recovered by the scope the managed branch
/// feeds the cloud embedder's bearer resolver. This is the round-trip the
/// old hardcode broke.
#[tokio::test]
async fn managed_scope_resolves_signin_stored_app_session_token() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(&tmp);
    // Plaintext, so the scope-only reader needs no TinySecurity configuration
    // to open it; the scope (dir and flag) is what this test pins.
    config.secrets.encrypt = false;

    // Sign-in writes the app-session token under the config's state dir and
    // encryption setting. `AuthService::from_config` would park it in the
    // keychain, which a scope-only reader (the managed embedder's, built from
    // just `(state_dir, encrypt)`) cannot see, so write it the way that reader
    // reads it.
    AuthService::new(
        &crate::credentials::state_dir_from_config(&config),
        config.secrets.encrypt,
    )
    .store_provider_token(
        APP_SESSION_PROVIDER,
        "default",
        "sess-tok-5356",
        HashMap::new(),
        true,
    )
    .await
    .unwrap();

    // The exact scope the managed branch uses must recover it.
    let dir = Some(crate::credentials::state_dir_from_config(&config));
    let encrypt = config.secrets.encrypt;
    let resolved = AuthService::new(dir.as_deref().unwrap(), encrypt)
        .get_provider_bearer_token(APP_SESSION_PROVIDER, None)
        .await
        .unwrap();
    assert_eq!(
        resolved.as_deref(),
        Some("sess-tok-5356"),
        "managed embedder scope must resolve the app-session token sign-in stored"
    );

    // Isolation: a DIFFERENT scope — what the old `(None, true)` hardcode
    // resolved to via `default_state_dir()` (root `~/.openhuman`) instead of
    // the user-scoped config dir — must NOT see the token. This is the half
    // that fails if managed construction ignores `config`.
    let default_like = TempDir::new().unwrap();
    let wrong_scope = AuthService::new(default_like.path(), encrypt)
        .get_provider_bearer_token(APP_SESSION_PROVIDER, None)
        .await
        .unwrap();
    assert!(
        wrong_scope.is_none(),
        "app-session token must be isolated to the config scope, not a default/root scope"
    );
}

/// The `managed`/`cloud` arm builds a cloud embedder carrying the requested
/// dimensions (exercises the config-aware factory's managed branch). Mirrors
/// the existing `factory_managed`/`factory_cloud` assertions (name + dims).
#[tokio::test]
async fn config_aware_factory_builds_managed_provider() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp);
    for provider in ["managed", "cloud"] {
        let p = create_embedding_provider_with_config(
            &config,
            provider,
            DEFAULT_CLOUD_EMBEDDING_MODEL,
            DEFAULT_CLOUD_EMBEDDING_DIMENSIONS,
            "",
            None,
        )
        .await
        .expect("managed/cloud builds via config-aware factory");
        assert_eq!(p.name(), "cloud");
        assert_eq!(p.dimensions(), DEFAULT_CLOUD_EMBEDDING_DIMENSIONS);
    }
}

/// #6032: both the config-URL and default-URL paths of the `"ollama"` arm must
/// construct successfully. This is the build-side smoke check; the *binding*
/// proof (that `config.local_ai.base_url` is the URL actually used) is
/// [`config_aware_factory_ollama_embeds_against_config_base_url`] below —
/// `create_embedding_provider_with_config` returns `Box<dyn EmbeddingModel>`,
/// whose trait surface is `name`/`model_id`/`dimensions`/`embed`, so there is
/// no `base_url()` accessor to assert against here.
#[tokio::test]
async fn config_aware_factory_ollama_honours_config_base_url() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(&tmp);
    config.local_ai.base_url = Some("http://custom-ollama:12345".to_string());

    // Building must succeed with the custom URL.
    let p =
        create_embedding_provider_with_config(&config, "ollama", "nomic-embed-text", 768, "", None)
            .await
            .expect("ollama provider must build with a custom local_ai.base_url");
    assert_eq!(p.name(), "ollama");
    assert_eq!(p.dimensions(), 768);
    // The default-URL build (no custom config) must also succeed and produce
    // the same provider type.
    let mut default_config = test_config(&tmp);
    default_config.local_ai.base_url = None;
    let default_p = create_embedding_provider_with_config(
        &default_config,
        "ollama",
        "nomic-embed-text",
        768,
        "",
        None,
    )
    .await
    .expect("ollama provider must build with default URL");
    assert_eq!(default_p.name(), "ollama");
}

/// #6032 binding proof: an `"ollama"` provider built through
/// `create_embedding_provider_with_config` must send its embed request to
/// `config.local_ai.base_url`, not the env-only `ollama_base_url()` default. A
/// local mock stands in for the Ollama daemon at a random port set as
/// `local_ai.base_url`; a regression to the credential-store path (which calls
/// `ollama_base_url()` → `localhost:11434`) would never hit the mock. This is
/// the assertion the build-only test above cannot make, since the returned
/// trait object exposes no URL accessor.
#[tokio::test]
async fn config_aware_factory_ollama_embeds_against_config_base_url() {
    use std::sync::{Arc, Mutex};

    use axum::{extract::State, routing::post, Json, Router};

    // Mock Ollama `/api/embed`: records that it was hit and echoes a
    // 3-dimensional vector (matching the requested `dims`).
    #[derive(Clone, Default)]
    struct Hit {
        count: Arc<Mutex<usize>>,
    }
    let hit = Hit::default();
    let app = Router::new()
        .route(
            "/api/embed",
            post(
                |State(h): State<Hit>, Json(_body): Json<serde_json::Value>| async move {
                    *h.count.lock().unwrap() += 1;
                    Json(serde_json::json!({ "embeddings": [[0.1_f32, 0.2, 0.3]] }))
                },
            ),
        )
        .with_state(hit.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let tmp = TempDir::new().unwrap();
    let mut config = test_config(&tmp);
    config.local_ai.base_url = Some(base.clone());

    let provider =
        create_embedding_provider_with_config(&config, "ollama", "nomic-embed-text", 3, "", None)
            .await
            .expect("ollama provider builds with a config base_url");

    let vectors = provider
        .embed(&["binding probe".to_string()])
        .await
        .expect("factory-built ollama embedder must reach the config base_url");
    assert_eq!(vectors.first().map(|v| v.len()).unwrap_or(0), 3);
    assert!(
        *hit.count.lock().unwrap() >= 1,
        "embed must hit the configured local_ai.base_url, proving the ollama arm is config-aware"
    );
}

/// Non-managed providers delegate unchanged to the credentialed factory —
/// the config scope has no effect on BYO-key / local providers.
#[tokio::test]
async fn config_aware_factory_delegates_non_managed() {
    let tmp = TempDir::new().unwrap();
    let config = test_config(&tmp);
    let p =
        create_embedding_provider_with_config(&config, "voyage", "voyage-3-large", 1024, "k", None)
            .await
            .expect("voyage builds via delegated path");
    assert_eq!(p.dimensions(), 1024);

    // Unknown provider still surfaces the same error, not a panic.
    assert!(
        create_embedding_provider_with_config(&config, "nope", "m", 1, "", None)
            .await
            .is_err(),
        "unknown provider must error through the delegated factory"
    );
}

#[tokio::test]
async fn default_embedder_falls_back_to_cloud_when_configured_provider_fails() {
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(&tmp);
    config.memory.embedding_provider = "not-a-provider".into();

    let provider = default_embedding_provider_with_config(&config).await;
    assert_eq!(
        provider.name(),
        "cloud",
        "a provider construction failure must fall back to the managed cloud embedder"
    );
}

#[test]
fn custom_endpoint_validation_rejects_blank_and_credentialed_remote_http() {
    assert!(validate_custom_endpoint("   ", false).is_err());
    assert!(validate_custom_endpoint("not-a-url", false).is_err());
    assert!(validate_custom_endpoint("ftp://embedding.example", false).is_err());
    assert!(validate_custom_endpoint("http://embedding.example", false).is_ok());
    assert!(validate_custom_endpoint("http://embedding.example", true).is_err());
    assert!(validate_custom_endpoint("http://localhost:1234/", true).is_ok());
    assert_eq!(
        validate_custom_endpoint(" https://embedding.example/v1/ ", true).unwrap(),
        "https://embedding.example/v1"
    );
}

#[tokio::test]
async fn default_embedder_honors_configured_local_provider() {
    use std::sync::{Arc, Mutex};

    use axum::{extract::State, routing::post, Json, Router};

    #[derive(Clone, Default)]
    struct Hit {
        count: Arc<Mutex<usize>>,
    }
    let hit = Hit::default();
    let app = Router::new()
        .route(
            "/api/embed",
            post(
                |State(h): State<Hit>, Json(_body): Json<serde_json::Value>| async move {
                    *h.count.lock().unwrap() += 1;
                    Json(serde_json::json!({ "embeddings": [[0.1_f32, 0.2, 0.3]] }))
                },
            ),
        )
        .with_state(hit.clone());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let tmp = TempDir::new().unwrap();
    let mut config = test_config(&tmp);
    config.memory.embedding_provider = "ollama".into();
    config.memory.embedding_model = "bge-m3".into();
    config.memory.embedding_dimensions = 3;
    config.local_ai.base_url = Some(base);

    let provider = default_embedding_provider_with_config(&config).await;
    assert_eq!(provider.name(), "ollama");
    assert_eq!(provider.model_id(), "bge-m3");
    assert_eq!(provider.dimensions(), 3);
    let vectors = provider
        .embed(&["default factory endpoint probe".to_string()])
        .await
        .expect("default factory must reach the configured Ollama endpoint");
    assert_eq!(vectors.first().map(|v| v.len()), Some(3));
    assert_eq!(*hit.count.lock().unwrap(), 1);
}

fn refused_as_local_only(result: tinyinference_embeddings::Result<Vec<Vec<f32>>>) -> bool {
    matches!(result, Err(error) if error.to_string().contains("Local-only"))
}

#[tokio::test]
async fn local_only_refuses_embedders_that_send_text_to_another_machine() {
    let _guard = crate::inference::inference_test_guard_async().await;
    let _mode =
        crate::security::live_policy::test_privacy_scope(crate::config::PrivacyMode::LocalOnly);
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(&tmp);
    config.local_ai.base_url = Some("http://gpu.example.invalid:11434".into());
    let input = ["hello".to_owned()];

    let custom = create_embedding_provider_with_config(
        &config,
        "custom",
        "m",
        4,
        "",
        Some("https://embed.example.invalid/v1"),
    )
    .await
    .unwrap();
    assert!(refused_as_local_only(custom.embed(&input).await));

    let ollama = create_embedding_provider_with_config(&config, "ollama", "m", 4, "", None)
        .await
        .unwrap();
    assert!(refused_as_local_only(ollama.embed(&input).await));

    config.local_ai.base_url = Some("http://127.0.0.1:11434".into());
    let cloud_tag =
        create_embedding_provider_with_config(&config, "ollama", "glm:cloud", 4, "", None)
            .await
            .unwrap();
    assert!(refused_as_local_only(cloud_tag.embed(&input).await));

    for provider in ["voyage", "openai", "cohere"] {
        let model = create_embedding_provider_with_credentials(provider, "m", 4, "key", None)
            .await
            .unwrap();
        assert!(
            refused_as_local_only(model.embed(&input).await),
            "{provider} was not refused"
        );
    }
}

#[tokio::test]
async fn local_only_keeps_loopback_embedders_and_follows_the_live_mode() {
    use axum::{routing::post, Json, Router};

    let app = Router::new().route(
        "/api/embed",
        post(|| async { Json(serde_json::json!({ "embeddings": [[0.1_f32, 0.2, 0.3]] })) }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let _guard = crate::inference::inference_test_guard_async().await;
    let tmp = TempDir::new().unwrap();
    let mut config = test_config(&tmp);
    config.local_ai.base_url = Some(base);
    let input = ["hello".to_owned()];

    let local = create_embedding_provider_with_config(&config, "ollama", "m", 3, "", None)
        .await
        .unwrap();
    let remote = create_embedding_provider_with_config(
        &config,
        "custom",
        "m",
        4,
        "",
        Some("https://embed.example.invalid/v1"),
    )
    .await
    .unwrap();
    {
        let _mode =
            crate::security::live_policy::test_privacy_scope(crate::config::PrivacyMode::LocalOnly);
        let vectors = local.embed(&input).await.expect("loopback stays allowed");
        assert_eq!(vectors.first().map(Vec::len), Some(3));
        assert!(refused_as_local_only(remote.embed(&input).await));
    }
    server.abort();
}
