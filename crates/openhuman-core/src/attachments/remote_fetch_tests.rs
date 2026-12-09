use super::*;
use crate::config::PrivacyMode;
use tinyagents_harness::multimodal::error::MultimodalError;

/// A remote image reference. Past the remote-fetch switch, the fetcher's own
/// host check refuses this literal address before any lookup or connection,
/// so the error kind shows which way the request went with no network: a
/// download the fetcher refused, or a fetch the config turned off.
const MARKER: &str = "look [IMAGE:http://127.0.0.1:9/picture.png]";

fn fetching_config(temp: &Path) -> Config {
    let mut config = Config {
        action_dir: temp.join("acting"),
        workspace_dir: temp.join("internal"),
        ..crate::credentials::test_support::plaintext_fixture_config(temp)
    };
    config.multimodal.allow_remote_fetch = true;
    config.multimodal_files.allow_remote_fetch = true;
    config
}

async fn staging_error(config: &Config) -> anyhow::Error {
    stage(MARKER, "thread", config, &AttachmentAccessScope::default())
        .await
        .unwrap_err()
}

fn fetch_was_attempted(error: &anyhow::Error) -> bool {
    matches!(
        error.downcast_ref::<MultimodalError>(),
        Some(MultimodalError::RemoteFileFetchFailed { .. })
    )
}

fn fetch_was_off(error: &anyhow::Error) -> bool {
    matches!(
        error.downcast_ref::<MultimodalError>(),
        Some(MultimodalError::RemoteFileFetchDisabled { .. })
    )
}

#[tokio::test]
async fn standard_mode_hands_a_remote_image_to_the_fetcher() {
    let _standard = crate::security::live_policy::test_privacy_scope(PrivacyMode::Standard);
    let temp = tempfile::tempdir().unwrap();
    let error = staging_error(&fetching_config(temp.path())).await;
    assert!(fetch_was_attempted(&error), "{error:#}");
}

#[tokio::test]
async fn no_url_is_fetched_when_the_saved_mode_is_local_only() {
    let temp = tempfile::tempdir().unwrap();
    let mut config = fetching_config(temp.path());
    config.privacy.mode = PrivacyMode::LocalOnly;
    let error = staging_error(&config).await;
    assert!(fetch_was_off(&error), "{error:#}");
}

#[tokio::test]
async fn no_url_is_fetched_when_the_live_mode_is_local_only() {
    let temp = tempfile::tempdir().unwrap();
    let config = fetching_config(temp.path());
    let _live = crate::security::live_policy::test_privacy_scope(PrivacyMode::LocalOnly);
    let error = staging_error(&config).await;
    assert!(fetch_was_off(&error), "{error:#}");
}
