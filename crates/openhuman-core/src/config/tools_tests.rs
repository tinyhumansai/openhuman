use super::*;
use tinytools::{PermissionLevel, ToolScope};

#[test]
fn read_metadata() {
    assert_eq!(
        ConfigSnapshotTool::new(Arc::new(Config::default())).name(),
        "config_snapshot"
    );
    assert_eq!(ConfigAutonomyTool.name(), "config_get_autonomy");
    assert_eq!(
        ConfigAutonomyTool.permission_level(),
        PermissionLevel::ReadOnly
    );
    assert_eq!(ConfigRuntimeFlagsTool.scope(), ToolScope::All);
}

#[tokio::test]
async fn the_model_view_of_client_config_shows_hosts_without_url_credentials() {
    use crate::config::schema::cloud_providers::CloudProviderCreds;
    use crate::config::schema::voice_providers::VoiceProviderCreds;

    let tmp = tempfile::tempdir().unwrap();
    let mut config = Config {
        workspace_dir: tmp.path().join("workspace"),
        config_path: tmp.path().join("config.toml"),
        api_url: Some("https://api-user:api-pass@api.example.test/v1?k=api-query".into()),
        inference_url: Some(
            "https://inf-user:inf-pass@inference.example.test/v1?k=inf-query".into(),
        ),
        cloud_providers: vec![CloudProviderCreds {
            slug: "team-gateway".into(),
            endpoint: "https://cloud-user:cloud-pass@cloud.example.test/v1?k=cloud-query".into(),
            ..Default::default()
        }],
        voice_providers: vec![VoiceProviderCreds {
            slug: "team-voice".into(),
            endpoint: "https://voice-user:voice-pass@voice.example.test/v1?k=voice-query".into(),
            ..Default::default()
        }],
        ..Config::default()
    };
    config
        .runtime
        .reasoning_effort_by_model
        .insert("vendor/long-token".into(), "high".into());

    let view = ops::model_view(ops::client_config_json(&config).await);

    let text = view.to_string();
    for hidden in [
        "api-pass",
        "api-query",
        "inf-pass",
        "inf-query",
        "cloud-pass",
        "cloud-query",
        "voice-pass",
        "voice-query",
    ] {
        assert!(!text.contains(hidden), "{hidden} in {text}");
    }
    assert_eq!(view["api_url"], "https://***@api.example.test/v1?***");
    assert_eq!(
        view["inference_url"],
        "https://***@inference.example.test/v1?***"
    );
    assert_eq!(
        view["cloud_providers"][0]["endpoint"],
        "https://***@cloud.example.test/v1?***"
    );
    assert_eq!(
        view["voice_providers"][0]["endpoint"],
        "https://***@voice.example.test/v1?***"
    );
    assert_eq!(
        view["reasoning_effort_by_model"]["vendor/long-token"],
        "high"
    );
}

#[test]
fn the_model_view_redacts_the_search_and_resolved_api_urls() {
    let search = ops::model_view(json!({
        "providers": [{
            "id": "searxng",
            "base_url": "https://search-user:search-pass@search.example.test/?k=search-query",
        }],
    }));
    assert_eq!(
        search["providers"][0]["base_url"],
        "https://***@search.example.test/?***"
    );

    let resolved = ops::model_view(json!({
        "api_url": "https://api-user:api-pass@api.example.test/v1",
    }));
    assert_eq!(resolved["api_url"], "https://***@api.example.test/v1");
}
