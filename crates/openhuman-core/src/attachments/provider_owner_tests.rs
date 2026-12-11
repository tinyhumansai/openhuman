use super::*;

#[test]
fn omitted_unsupported_url_is_redacted_without_changing_local_path_detection() {
    let source = "ftp://docs.example.test/old.pdf?signature=private-query";
    let block = history_source_block(InputModality::Document, source);
    let hint = super::super::historical_source_hint(&block, &AttachmentAccessScope::default());
    assert_eq!(hint, "remote or inline media omitted");
    assert!(!hint.contains("private-query"));

    let local = history_source_block(InputModality::Document, r"C:\docs\old.pdf");
    assert!(matches!(
        local,
        ContentBlock::Document(MediaRef::Path { .. })
    ));
}

#[test]
fn the_request_limits_follow_the_saved_privacy_mode() {
    let _standard =
        crate::security::live_policy::test_privacy_scope(crate::config::PrivacyMode::Standard);
    let mut config = Config::default();
    config.multimodal.allow_remote_fetch = true;
    config.multimodal_files.allow_remote_fetch = true;
    let standard = media_request_config(&config);
    assert!(standard.images.allow_remote_fetch && standard.files.allow_remote_fetch);

    config.privacy.mode = crate::config::PrivacyMode::LocalOnly;
    let saved = media_request_config(&config);
    assert!(!saved.images.allow_remote_fetch && !saved.files.allow_remote_fetch);

    config.privacy.mode = crate::config::PrivacyMode::Standard;
    let _live =
        crate::security::live_policy::test_privacy_scope(crate::config::PrivacyMode::LocalOnly);
    let live = media_request_config(&config);
    assert!(live.images.allow_remote_fetch && live.files.allow_remote_fetch);
}
