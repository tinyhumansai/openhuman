//! Tests for the shared secrets-file primitives.

use std::collections::VecDeque;
use std::path::Path;

use super::{
    fingerprint, format_quarantine_failed_error_message, format_quarantined_error_message,
    lock_for_write, lock_path_for, quarantine_corrupt, reserve_temp_file, temp_path_for,
    write_atomic,
};

#[test]
fn fingerprint_tracks_the_file_contents_and_missing_files() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("secrets.enc");
    assert_eq!(fingerprint(&path).unwrap(), None);

    write_atomic(&path, b"first ciphertext").unwrap();
    let first = fingerprint(&path).unwrap();
    assert!(first.is_some());

    write_atomic(&path, b"replacement ciphertext").unwrap();
    assert_ne!(fingerprint(&path).unwrap(), first);
}

#[cfg(unix)]
#[test]
fn write_lock_is_private_and_repairs_an_existing_lock() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("secrets.enc");
    let lock_path = lock_path_for(&path);
    std::fs::write(&lock_path, b"").unwrap();
    std::fs::set_permissions(&lock_path, std::fs::Permissions::from_mode(0o644)).unwrap();

    let lock = lock_for_write(&path).unwrap();
    assert_eq!(
        std::fs::metadata(lock_path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    drop(lock);
}

#[cfg(unix)]
#[test]
fn durable_replace_syncs_parent_after_rename_and_propagates_failure() {
    let dir = tempfile::TempDir::new().unwrap();
    let source = dir.path().join("staged");
    let destination = dir.path().join("secrets.enc");
    std::fs::write(&source, b"encrypted").unwrap();

    let error = super::replace_durably_with_sync(&source, &destination, |parent| {
        assert_eq!(parent, dir.path());
        assert_eq!(std::fs::read(&destination).unwrap(), b"encrypted");
        Err(std::io::Error::other("directory sync failed"))
    })
    .unwrap_err();
    assert_eq!(error.to_string(), "directory sync failed");
    assert!(!source.exists());
}

#[cfg(windows)]
#[test]
fn existing_ciphertext_is_republished_and_verified_before_plaintext_cleanup() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("secrets.enc");
    std::fs::write(&path, b"ciphertext").unwrap();

    let destination_lock = lock_for_write(&path).unwrap();
    super::sync_parent_dir_with_republish(&path, &destination_lock, |destination, bytes| {
        assert_eq!(destination, path);
        assert_eq!(bytes, b"ciphertext");
        super::write_atomic(destination, bytes)
    })
    .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"ciphertext");
}

#[test]
fn relative_keyring_paths_sync_the_current_directory() {
    assert_eq!(super::parent_dir(Path::new("keyring")), Path::new("."));
}

#[test]
fn write_atomic_replaces_contents() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("secrets.json");

    write_atomic(&path, b"first").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"first");

    write_atomic(&path, b"second").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), b"second");
}

#[test]
fn write_atomic_creates_missing_parents() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir
        .path()
        .join("nested")
        .join("deeper")
        .join("secrets.json");

    write_atomic(&path, b"value").unwrap();

    assert_eq!(std::fs::read(&path).unwrap(), b"value");
}

/// The regression the unique temp name exists for: a second writer must not be
/// able to collide with the first writer's staging file.
#[test]
fn temp_paths_are_unique_per_call() {
    let path = Path::new("/tmp/openhuman-test/dev-keychain.json");
    let first = temp_path_for(path);
    let second = temp_path_for(path);

    assert_ne!(first, second);
    assert!(first.to_string_lossy().ends_with(".tmp"));
    assert_eq!(first.parent(), path.parent());
}

#[test]
fn write_atomic_leaves_no_temp_files_behind() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("secrets.json");

    write_atomic(&path, b"value").unwrap();

    let leftovers: Vec<_> = std::fs::read_dir(dir.path())
        .unwrap()
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".tmp"))
        .collect();
    assert!(
        leftovers.is_empty(),
        "temp files left behind: {leftovers:?}"
    );
}

#[test]
fn reserve_temp_file_skips_a_stale_path() {
    let dir = tempfile::TempDir::new().unwrap();
    let stale = dir.path().join("stale.tmp");
    let fresh = dir.path().join("fresh.tmp");

    std::fs::write(&stale, b"stale").unwrap();
    let mut paths = VecDeque::from([stale.clone(), fresh.clone()]);
    let (claimed, file) = reserve_temp_file(|| paths.pop_front().unwrap()).unwrap();
    drop(file);

    assert_eq!(claimed, fresh);
    assert_eq!(std::fs::read(&stale).unwrap(), b"stale");
}

#[cfg(unix)]
#[test]
fn reserve_temp_file_creates_an_owner_only_file() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("staged.tmp");
    let (claimed, file) = reserve_temp_file(|| path.clone()).unwrap();
    drop(file);

    let mode = std::fs::metadata(&claimed).unwrap().permissions().mode();
    assert_eq!(mode & 0o077, 0, "unexpected mode {mode:o}");
}

#[cfg(unix)]
#[test]
fn write_atomic_writes_owner_only_permissions() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("secrets.json");

    write_atomic(&path, b"value").unwrap();

    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600, "unexpected mode {mode:o}");
}

#[test]
fn lock_path_is_a_sibling_of_the_secrets_file() {
    let path = Path::new("/tmp/openhuman-test/dev-keychain.json");
    assert_eq!(
        lock_path_for(path),
        Path::new("/tmp/openhuman-test/dev-keychain.json.lock")
    );
}

/// The lock must serialize independent holders, not merely independent
/// processes: a second acquirer waits until the first guard is dropped.
#[test]
fn lock_serializes_concurrent_holders() {
    use std::sync::mpsc;
    use std::time::Duration;

    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("dev-keychain.json");

    let guard = lock_for_write(&path).unwrap();

    let (tx, rx) = mpsc::channel();
    let contender_path = path.clone();
    let contender = std::thread::spawn(move || {
        let _guard = lock_for_write(&contender_path).unwrap();
        tx.send(()).unwrap();
    });

    // Still held here, so the contender must not have gotten through.
    assert!(
        rx.recv_timeout(Duration::from_millis(200)).is_err(),
        "the lock let a second holder in while the first was live"
    );

    drop(guard);
    rx.recv_timeout(Duration::from_secs(5))
        .expect("the contender should acquire the lock once it is released");
    contender.join().unwrap();
}

#[test]
fn lock_survives_the_file_being_replaced() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("dev-keychain.json");
    write_atomic(&path, b"before").unwrap();

    let guard = lock_for_write(&path).unwrap();
    // The rename inside `write_atomic` swaps the secrets file's inode; the lock
    // is on the sidecar, so it is unaffected.
    write_atomic(&path, b"after").unwrap();
    drop(guard);

    assert_eq!(std::fs::read(&path).unwrap(), b"after");
    assert!(lock_path_for(&path).exists());
}

#[test]
fn quarantine_moves_the_file_aside_and_reports_the_path() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("dev-keychain.json");
    std::fs::write(&path, b"{ not json").unwrap();

    let moved = quarantine_corrupt(&path, "json").expect("the file should be moved aside");

    assert!(
        !path.exists(),
        "the corrupt file should no longer be in place"
    );
    assert_eq!(std::fs::read(&moved).unwrap(), b"{ not json");
    assert!(moved.to_string_lossy().contains(".corrupt."));
}

#[test]
fn quarantine_reports_none_when_there_is_nothing_to_move() {
    let dir = tempfile::TempDir::new().unwrap();
    assert!(quarantine_corrupt(&dir.path().join("absent.json"), "json").is_none());
}

#[test]
fn two_quarantines_in_one_second_keep_both_files() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("secrets.enc");
    let mut moved = Vec::new();
    for body in [
        b"first".as_slice(),
        b"second".as_slice(),
        b"third".as_slice(),
    ] {
        std::fs::write(&path, body).unwrap();
        moved.push(quarantine_corrupt(&path, "enc").expect("moved aside"));
    }
    let mut names: Vec<_> = moved.iter().collect();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 3, "no quarantine reused a name: {moved:?}");
    let mut bodies: Vec<_> = moved.iter().map(|p| std::fs::read(p).unwrap()).collect();
    bodies.sort();
    assert_eq!(
        bodies,
        [b"first".to_vec(), b"second".to_vec(), b"third".to_vec()]
    );
}

#[test]
fn quarantine_never_replaces_a_name_another_process_reserved() {
    let dir = tempfile::TempDir::new().unwrap();
    let path = dir.path().join("secrets.enc");
    std::fs::write(&path, b"mine").unwrap();
    // Another process already holds every name this second could pick first.
    // Reserve this second and the next, so a clock tick cannot dodge the test.
    let stamp = chrono::Utc::now().timestamp();
    let taken: Vec<_> = [stamp, stamp + 1]
        .iter()
        .map(|s| path.with_extension(format!("enc.corrupt.{s}")))
        .collect();
    for t in &taken {
        std::fs::write(t, b"theirs").unwrap();
    }
    let moved = quarantine_corrupt(&path, "enc").expect("moved aside");
    assert!(!taken.contains(&moved), "{moved:?} was already taken");
    assert!(!path.exists(), "the corrupt original is gone");
    assert_eq!(std::fs::read(&moved).unwrap(), b"mine");
    for t in &taken {
        assert_eq!(std::fs::read(t).unwrap(), b"theirs");
    }
}

#[test]
fn quarantined_error_messages_are_stable_and_omit_paths_and_timestamps() {
    for suffix in ["json", "enc"] {
        let msg = format_quarantined_error_message(suffix);
        assert_eq!(
            msg,
            format!(
                "[keyring] secret store ({suffix}) could not be parsed; quarantined and treated as empty"
            )
        );
        assert!(!msg.contains('/'), "message must not contain unix paths: {msg}");
        assert!(
            !msg.contains('\\'),
            "message must not contain windows paths: {msg}"
        );
        assert!(
            !msg.contains(".corrupt."),
            "message must not contain quarantine filename suffix: {msg}"
        );
        assert!(
            !msg.chars().any(|c| c.is_ascii_digit()),
            "message must not contain timestamps or numeric paths: {msg}"
        );

        let io_err = std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "C:\\Users\\alice\\AppData\\Roaming\\openhuman\\dev-keychain.json",
        );
        let failed = format_quarantine_failed_error_message(suffix, &io_err);
        assert!(failed.contains(&format!("({suffix})")));
        assert!(failed.contains("PermissionDenied"));
        assert!(
            !failed.contains("alice") && !failed.contains('\\') && !failed.contains('/'),
            "failed quarantine message must not leak raw file paths: {failed}"
        );
    }
}

#[cfg(all(unix, feature = "secret-file"))]
#[test]
fn an_owned_file_left_wider_than_private_is_tightened_by_the_rewrite_not_refused() {
    use std::os::unix::fs::{symlink, PermissionsExt};

    let dir = tempfile::TempDir::new().unwrap();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    let path = dir.path().join("secrets.enc");
    std::fs::write(&path, b"old").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();

    write_atomic(&path, b"new").expect("a loose owned file is repaired, not a reason to fail");
    assert_eq!(std::fs::read(&path).unwrap(), b"new");
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );

    // A symlink is never followed to be tightened: whatever the write does with
    // the link itself, its target stays exactly as it was.
    let target = dir.path().join("target");
    std::fs::write(&target, b"outside").unwrap();
    std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o644)).unwrap();
    let link = dir.path().join("link.enc");
    symlink(&target, &link).unwrap();
    use std::os::unix::fs::MetadataExt;
    match write_atomic(&link, b"new") {
        // Refused: the link is still the link it was.
        Err(_) => assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink(),
            "a refused write must leave the link alone"
        ),
        // Or the link itself was replaced by a regular, private file.
        Ok(()) => {
            let replaced = std::fs::symlink_metadata(&link).unwrap();
            assert!(!replaced.file_type().is_symlink());
            assert!(replaced.file_type().is_file());
            assert_eq!(replaced.mode() & 0o777, 0o600);
            assert_eq!(std::fs::read(&link).unwrap(), b"new");
        }
    }
    assert_eq!(
        std::fs::metadata(&target).unwrap().permissions().mode() & 0o777,
        0o644,
        "a symlink target must not be chmodded"
    );
    assert_eq!(std::fs::read(&target).unwrap(), b"outside");
}

#[cfg(all(unix, feature = "secret-file"))]
#[test]
fn a_group_writable_secrets_directory_the_core_made_is_tightened_not_refused() {
    use std::os::unix::fs::PermissionsExt;

    // What a `0002` umask leaves behind for a directory the core created.
    let dir = tempfile::TempDir::new().unwrap();
    // An ancestor is not the core's to repair, so the fixture's own root is private.
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    let secrets_dir = dir.path().join("workspace");
    std::fs::create_dir(&secrets_dir).unwrap();
    std::fs::set_permissions(&secrets_dir, std::fs::Permissions::from_mode(0o775)).unwrap();
    let path = secrets_dir.join("secrets.enc");

    drop(lock_for_write(&path).expect("the lock admits a repaired directory"));
    write_atomic(&path, b"sealed").expect("the write admits a repaired directory");

    assert_eq!(std::fs::read(&path).unwrap(), b"sealed");
    assert_eq!(
        std::fs::metadata(&secrets_dir)
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o755,
        "only group/other write is removed from the owned leaf directory"
    );
}

/// A secrets file others could write may hold content the core never wrote, so
/// it is never tightened into trust: it keeps its mode and the driver refuses
/// it. Only a file others could merely read (a leaked read, not a forged
/// write) is repaired.
#[cfg(all(unix, feature = "secret-file"))]
#[test]
fn a_secrets_file_others_could_write_is_never_tightened_into_trust() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::TempDir::new().unwrap();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    for mode in [0o666, 0o662, 0o620] {
        let path = dir.path().join(format!("writable-{mode:o}.enc"));
        std::fs::write(&path, b"possibly forged").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
        super::super::file_store_repair::tighten_owned_file(&path);
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            mode,
            "a file writable by others ({mode:o}) must not be repaired"
        );
    }
    let readable = dir.path().join("readable.enc");
    std::fs::write(&readable, b"ours").unwrap();
    std::fs::set_permissions(&readable, std::fs::Permissions::from_mode(0o644)).unwrap();
    super::super::file_store_repair::tighten_owned_file(&readable);
    assert_eq!(
        std::fs::metadata(&readable).unwrap().permissions().mode() & 0o777,
        0o600
    );
}
