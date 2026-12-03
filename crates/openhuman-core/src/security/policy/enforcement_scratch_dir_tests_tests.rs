use super::{
    ensure_openhuman_scratch_dir, openhuman_scratch_dir, openhuman_scratch_dir_is_private,
};

#[test]
fn scratch_dir_is_namespaced_on_every_platform() {
    // Always the dedicated `openhuman` scratch namespace — never a bare
    // temp root, so only this subdir is ever granted as a trusted root.
    let dir = openhuman_scratch_dir();
    assert_eq!(dir.file_name().and_then(|s| s.to_str()), Some("openhuman"));
    #[cfg(not(windows))]
    assert_eq!(dir, std::path::PathBuf::from("/tmp/openhuman"));
}

#[test]
fn ensure_scratch_dir_creates_and_returns_it() {
    // Idempotent: creates the dir, returns its path, and it exists after.
    let ensured = ensure_openhuman_scratch_dir();
    let expected = openhuman_scratch_dir();
    assert_eq!(ensured.as_deref(), Some(expected.as_path()));
    assert!(expected.is_dir());
}

fn roots(saas: bool) -> Vec<String> {
    let tmp = tempfile::tempdir().unwrap();
    let policy = crate::security::SecurityPolicy::from_config_with(
        saas,
        &crate::config::AutonomyConfig::default(),
        &tmp.path().join("ws"),
        &tmp.path().join("act"),
    );
    policy
        .trusted_roots
        .iter()
        .map(|r| r.path.clone())
        .collect()
}

#[test]
fn saas_policy_skips_the_shared_projects_and_scratch_grants() {
    // `OPENHUMAN_PROJECTS_DIR` is replaced by other tests under this lock.
    let _env = crate::config::TEST_ENV_LOCK.blocking_lock();
    let projects = crate::config::default_projects_dir()
        .to_string_lossy()
        .to_string();
    let scratch = openhuman_scratch_dir().to_string_lossy().to_string();
    let saas = roots(true);
    assert!(
        !saas.contains(&projects),
        "projects home must not be granted in SaaS"
    );
    assert!(
        !saas.contains(&scratch),
        "/tmp/openhuman must not be granted in SaaS"
    );

    let scratch_available = ensure_openhuman_scratch_dir().is_some();
    let single = roots(false);
    assert!(single.contains(&projects));
    // Granted exactly when the dir can be created safely (not a symlink,
    // hardenable permissions): an unsafe path must not be granted.
    assert_eq!(single.contains(&scratch), scratch_available);
}

#[test]
fn ensured_scratch_dir_matches_the_private_check() {
    assert_eq!(
        ensure_openhuman_scratch_dir().is_some(),
        openhuman_scratch_dir_is_private()
    );
}

#[cfg(unix)]
mod unix {
    use std::os::unix::fs::PermissionsExt;
    use std::path::Path;

    use super::super::{ensure_scratch_dir_at, scratch_dir_is_private_to};

    fn euid() -> u32 {
        // SAFETY: `geteuid` takes no arguments and mutates no process state.
        unsafe { libc::geteuid() }
    }

    fn mode_of(path: &Path) -> u32 {
        std::fs::symlink_metadata(path)
            .unwrap()
            .permissions()
            .mode()
            & 0o777
    }

    #[test]
    fn a_new_scratch_dir_is_created_owner_only() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("openhuman");
        assert_eq!(ensure_scratch_dir_at(&dir, euid()), Some(dir.clone()));
        assert_eq!(mode_of(&dir), 0o700);
        assert!(scratch_dir_is_private_to(&dir, euid()));
    }

    #[test]
    fn an_existing_own_dir_is_tightened_and_accepted() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("openhuman");
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(!scratch_dir_is_private_to(&dir, euid()));
        assert_eq!(ensure_scratch_dir_at(&dir, euid()), Some(dir.clone()));
        assert_eq!(mode_of(&dir), 0o700);
    }

    #[test]
    fn a_dir_owned_by_another_user_is_refused_without_a_mode_change() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("openhuman");
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
        let other = euid().wrapping_add(1);
        assert_eq!(ensure_scratch_dir_at(&dir, other), None);
        assert_eq!(mode_of(&dir), 0o755);
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(!scratch_dir_is_private_to(&dir, other));
    }

    #[test]
    fn a_symlinked_scratch_path_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let target = tmp.path().join("target");
        std::fs::create_dir(&target).unwrap();
        std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o700)).unwrap();
        let link = tmp.path().join("openhuman");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert_eq!(ensure_scratch_dir_at(&link, euid()), None);
        assert!(!scratch_dir_is_private_to(&link, euid()));
    }

    #[test]
    fn a_regular_file_at_the_scratch_path_is_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("openhuman");
        std::fs::write(&path, b"").unwrap();
        assert_eq!(ensure_scratch_dir_at(&path, euid()), None);
        assert!(!scratch_dir_is_private_to(&path, euid()));
    }

    #[test]
    fn group_or_other_access_fails_the_private_check() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("openhuman");
        std::fs::create_dir(&dir).unwrap();
        for mode in [0o750, 0o705, 0o777] {
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
            assert!(!scratch_dir_is_private_to(&dir, euid()), "mode {mode:o}");
        }
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert!(scratch_dir_is_private_to(&dir, euid()));
    }

    #[test]
    fn as_root_a_dir_chowned_to_another_user_is_refused() {
        if euid() != 0 {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("openhuman");
        std::fs::create_dir(&dir).unwrap();
        std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o777)).unwrap();
        std::os::unix::fs::chown(&dir, Some(65534), Some(65534)).unwrap();
        assert_eq!(ensure_scratch_dir_at(&dir, 0), None);
        assert_eq!(mode_of(&dir), 0o777);
    }
}
