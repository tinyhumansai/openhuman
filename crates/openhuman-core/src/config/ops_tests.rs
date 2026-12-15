use super::*;
use tempfile::tempdir;

// ── env_flag_enabled ────────────────────────────────────────────

use crate::config::TEST_ENV_LOCK as ENV_LOCK;

#[tokio::test]
async fn sandbox_settings_reject_unpersisted_env_passthrough_updates() {
    let tmp = tempdir().unwrap();
    let mut config = tmp_config(&tmp);
    let result = crate::config::ops::apply_sandbox_settings(
        &mut config,
        crate::config::ops::SandboxSettingsPatch {
            env_passthrough: Some(vec!["CUSTOM_VAR".into()]),
            ..Default::default()
        },
    )
    .await;

    assert!(result.unwrap_err().contains("env_passthrough"));
}

#[tokio::test]
async fn sandbox_settings_reject_retired_firejail_and_bubblewrap_backends() {
    let tmp = tempdir().unwrap();
    let config = tmp_config(&tmp);

    for backend in ["firejail", "bubblewrap"] {
        let mut config = config.clone();
        let error = crate::config::ops::apply_sandbox_settings(
            &mut config,
            crate::config::ops::SandboxSettingsPatch {
                backend: Some(backend.to_owned()),
                ..Default::default()
            },
        )
        .await
        .expect_err("retired backend must not be saved");

        assert!(error.contains("TinyBox"), "{error}");
    }
}

// ── apply_*_settings ─────────────────────────────────────────

fn tmp_config(tmp: &tempfile::TempDir) -> Config {
    let mut cfg = Config::default();
    cfg.workspace_dir = tmp.path().join("workspace");
    cfg.config_path = tmp.path().join("config.toml");
    std::fs::create_dir_all(&cfg.workspace_dir).unwrap();
    cfg
}

#[tokio::test]
async fn apply_analytics_settings_publishes_the_saved_setting() {
    let _guard = ENV_LOCK.lock().await;
    let tmp = tempdir().unwrap();
    let mut cfg = tmp_config(&tmp);
    for enabled in [true, false] {
        apply_analytics_settings(
            &mut cfg,
            AnalyticsSettingsPatch {
                enabled: Some(enabled),
            },
        )
        .await
        .expect("apply");
        assert_eq!(crate::core::analytics_consent::granted(), enabled);
    }
}

#[tokio::test]
async fn apply_analytics_settings_waits_for_an_in_flight_save() {
    let _guard = ENV_LOCK.lock().await;
    let tmp = tempdir().unwrap();
    let mut cfg = tmp_config(&tmp);
    crate::core::analytics_consent::publish(false);
    let revision = crate::core::analytics_consent::revision();
    let in_flight = crate::core::analytics_consent::SAVE_ORDER.lock().await;
    let mut pending = Box::pin(apply_analytics_settings(
        &mut cfg,
        AnalyticsSettingsPatch {
            enabled: Some(true),
        },
    ));
    let waited = tokio::time::timeout(std::time::Duration::from_millis(100), &mut pending).await;
    assert!(waited.is_err());
    assert_eq!(crate::core::analytics_consent::revision(), revision);
    drop(in_flight);
    pending.await.expect("apply");
    assert!(crate::core::analytics_consent::granted());
}

#[path = "ops_agent_paths_tests.rs"]
mod agent_paths_tests;
#[path = "ops_auto_approve_grants_tests.rs"]
mod auto_approve_grants_tests;
#[path = "ops_files_dir_tests.rs"]
mod files_dir_tests;
#[path = "ops_loader_and_search_tests.rs"]
mod loader_and_search_tests;
#[path = "ops_model_and_local_ai_tests.rs"]
mod model_and_local_ai_tests;
#[path = "ops_provider_ca_tests.rs"]
mod provider_ca_tests;
#[path = "ops_provider_headers_tests.rs"]
mod provider_headers_tests;
#[path = "ops_voice_and_autonomy_tests.rs"]
mod voice_and_autonomy_tests;
