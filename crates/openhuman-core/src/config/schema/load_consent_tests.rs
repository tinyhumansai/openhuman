use super::*;
use crate::config::TEST_ENV_LOCK as ENV_LOCK;

#[tokio::test]
async fn loading_the_config_publishes_its_analytics_setting() {
    let _guard = ENV_LOCK.lock().await;
    let root = tempfile::tempdir().unwrap();
    let mut config = Config {
        config_path: root.path().join("config.toml"),
        workspace_dir: root.path().join("workspace"),
        ..Config::default()
    };
    config.observability.analytics_enabled = true;
    tokio::fs::write(&config.config_path, toml::to_string(&config).unwrap())
        .await
        .unwrap();
    unsafe {
        std::env::set_var("OPENHUMAN_WORKSPACE", root.path());
    }
    crate::core::analytics_consent::publish(false);

    let loaded = Config::load_or_init().await;

    unsafe {
        std::env::remove_var("OPENHUMAN_WORKSPACE");
    }
    assert!(loaded.unwrap().observability.analytics_enabled);
    assert!(crate::core::analytics_consent::granted());
}
