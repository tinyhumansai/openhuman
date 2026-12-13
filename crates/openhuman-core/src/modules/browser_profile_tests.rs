use super::*;
use crate::config::Config;
use crate::modules::browser::BrowserClient;
use std::sync::Arc;

fn persistent() -> BrowserConfig {
    BrowserConfig {
        profile_mode: "persistent".into(),
        profile_path: Some("/home/host/.config/teeny-chrome".into()),
        ..BrowserConfig::default()
    }
}

#[test]
fn a_normal_session_uses_the_configured_persistent_profile() {
    assert_eq!(
        session_profile(&persistent(), false).as_deref(),
        Some("/home/host/.config/teeny-chrome")
    );
}

#[test]
fn a_fresh_profile_session_never_uses_the_persistent_profile() {
    assert_eq!(session_profile(&persistent(), true), None);
}

#[test]
fn a_fresh_profile_mode_uses_no_profile_either_way() {
    let fresh = BrowserConfig {
        profile_mode: "fresh".into(),
        profile_path: Some("/home/host/.config/teeny-chrome".into()),
        ..BrowserConfig::default()
    };
    assert_eq!(session_profile(&fresh, false), None);
    assert_eq!(session_profile(&fresh, true), None);
}

/// The client a view-only run uses resolves to a fresh profile under the same
/// configuration that gives every other session the persistent one.
#[test]
fn a_fresh_profile_client_drops_the_persistent_profile_and_keeps_the_rest() {
    let mut config = Config::default();
    config.browser = persistent();
    let client = BrowserClient::new(Arc::new(config));
    assert_eq!(
        client.session_profile().as_deref(),
        Some("/home/host/.config/teeny-chrome")
    );
    let fresh = client.with_fresh_profile();
    assert_eq!(fresh.session_profile(), None);
    assert_eq!(fresh.config().browser.profile_mode, "persistent");
    assert_eq!(
        client.session_profile().as_deref(),
        Some("/home/host/.config/teeny-chrome"),
        "the original client is untouched"
    );
}

#[cfg(unix)]
mod private {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn mode(path: &Path) -> u32 {
        std::fs::metadata(path).unwrap().permissions().mode() & 0o777
    }

    fn set_mode(path: &Path, mode: u32) {
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
    }

    #[test]
    fn a_missing_folder_is_created_owner_only() {
        let root = tempfile::tempdir().unwrap();
        let profile = root.path().join("a").join("chrome");
        ensure_private(profile.to_str()).unwrap();
        assert!(profile.is_dir());
        assert_eq!(mode(&profile), 0o700);
    }

    #[test]
    fn new_ancestors_are_owner_only_and_existing_ones_are_left_alone() {
        let root = tempfile::tempdir().unwrap();
        set_mode(root.path(), 0o755);
        let parent = root.path().join("a");
        let profile = parent.join("chrome");
        ensure_private(profile.to_str()).unwrap();
        assert_eq!(mode(&parent), 0o700);
        assert_eq!(mode(&profile), 0o700);
        assert_eq!(mode(root.path()), 0o755);
    }

    #[test]
    fn a_folder_open_to_the_group_or_others_is_narrowed() {
        let root = tempfile::tempdir().unwrap();
        let profile = root.path().join("chrome");
        std::fs::create_dir(&profile).unwrap();
        set_mode(&profile, 0o755);
        ensure_private(profile.to_str()).unwrap();
        assert_eq!(mode(&profile), 0o700);
    }

    #[test]
    fn a_folder_the_owner_cannot_use_is_repaired() {
        let root = tempfile::tempdir().unwrap();
        let profile = root.path().join("chrome");
        std::fs::create_dir(&profile).unwrap();
        set_mode(&profile, 0o000);
        ensure_private(profile.to_str()).unwrap();
        assert_eq!(mode(&profile), 0o700);
    }

    #[test]
    fn a_relative_path_is_refused_before_anything_is_created() {
        let relative = "profile-folder-that-must-not-appear";
        assert_eq!(ensure_private(Some(relative)), Err(RELATIVE_REFUSAL));
        assert_eq!(ensure_private(Some(".")), Err(RELATIVE_REFUSAL));
        assert!(!Path::new(relative).exists());
    }

    #[test]
    fn a_path_that_is_a_file_is_refused() {
        let root = tempfile::tempdir().unwrap();
        let file = root.path().join("chrome");
        std::fs::write(&file, b"x").unwrap();
        assert!(ensure_private(file.to_str()).is_err());
    }
}
