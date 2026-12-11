use super::*;

#[test]
fn bare_model_names_route_to_ollama() {
    assert_eq!(provider_string_for("llama3"), "ollama:llama3");
    assert_eq!(provider_string_for("ollama:llama3"), "ollama:llama3");
    assert_eq!(provider_string_for("acme:gpt-4o"), "acme:gpt-4o");
    assert_eq!(provider_string_for("openhuman"), "openhuman");
}

#[test]
fn configured_models_lists_sentinel_and_strips_temperature_suffix() {
    let mut config = Config::default();
    config.default_model = Some("gpt-4o@0.7".to_string());
    config.chat_provider = Some("acme:claude@1".to_string());
    config.local_ai.chat_model_id = "qwen".to_string();
    let ids: Vec<String> = configured_models(&config)
        .into_iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(ids[0], "openhuman");
    assert!(ids.contains(&"gpt-4o".to_string()));
    assert!(ids.contains(&"acme:claude".to_string()));
    assert!(ids.contains(&"ollama:qwen".to_string()));
}

#[test]
fn configured_managed_default_keeps_colon_bearing_model_owner() {
    let config = Config {
        default_model: Some("qwen3:14b@NaN".to_string()),
        ..Config::default()
    };
    let listed = configured_models(&config);
    assert!(listed
        .iter()
        .any(|model| { model.id == "qwen3:14b" && model.owned_by == "openhuman" }));
}

async fn resolve_failure(model: &str) -> BackendFailure {
    let _env_lock = crate::config::TEST_ENV_LOCK.lock().await;
    let tmp = tempfile::tempdir().expect("tempdir");
    unsafe {
        std::env::set_var("OPENHUMAN_WORKSPACE", tmp.path());
    }
    let result = HostChatBackend.resolve(model, None).await;
    unsafe {
        std::env::remove_var("OPENHUMAN_WORKSPACE");
    }
    match result {
        Ok(_) => panic!("`{model}` resolved to a chat model"),
        Err(failure) => failure,
    }
}

#[tokio::test]
async fn subprocess_agent_routes_are_not_served() {
    for model in [
        "claude-code:sonnet",
        "claude_agent_sdk:sonnet",
        "claude-agent-sdk:sonnet",
        "Claude-Code:sonnet@0.2",
    ] {
        let failure = resolve_failure(model).await;
        assert_eq!(
            failure.message,
            format!("model `{model}` is not available on this endpoint")
        );
    }
}

#[test]
fn configured_models_omits_subprocess_agent_routes() {
    let mut config = Config::default();
    config.chat_provider = Some("claude-code:sonnet".to_string());
    config.coding_provider = Some("claude_agent_sdk:opus".to_string());
    config.agentic_provider = Some("acme:gpt-4o".to_string());
    config.default_model = Some("claude-code:haiku".to_string());
    config
        .cloud_providers
        .push(crate::config::schema::cloud_providers::CloudProviderCreds {
            id: "p_cc".to_string(),
            slug: "claude-code".to_string(),
            label: "Claude Code".to_string(),
            endpoint: "https://example.invalid/v1".to_string(),
            auth_style: crate::config::schema::cloud_providers::AuthStyle::Bearer,
            default_model: Some("sonnet".to_string()),
        });
    let ids: Vec<String> = configured_models(&config)
        .into_iter()
        .map(|m| m.id)
        .collect();
    assert!(ids.contains(&"acme:gpt-4o".to_string()));
    assert!(
        !ids.iter().any(|id| id.contains("claude")),
        "listed: {ids:?}"
    );
}
