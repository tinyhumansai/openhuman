use super::*;
use std::path::PathBuf;

#[test]
fn skips_only_files_named_after_a_disabled_library() {
    let skip = vec!["libtinysearch".to_string(), "tinysearch".to_string()];
    assert!(is_skipped(&PathBuf::from("/x/libtinysearch.so"), &skip));
    assert!(is_skipped(&PathBuf::from("/x/tinysearch.dll"), &skip));
    assert!(!is_skipped(&PathBuf::from("/x/libtinydocs.so"), &skip));
}

#[test]
fn recognizes_source_and_release_artifacts_for_configured_modules() {
    let stems = callback_bound_module_lib_stems();
    for artifact in [
        "/modules/libtinymcp.so",
        "/modules/libtinymcp_module.so",
        "/modules/tinymcp_module.dll",
    ] {
        let path = PathBuf::from(artifact);
        assert!(is_skipped(&path, &stems));
        assert_eq!(module_id_for_artifact(&path), Some("tinymcp"));
    }
    for artifact in [
        "/modules/libtinyeventqueues.so",
        "/modules/libtinyeventqueues_module.so",
        "/modules/tinyeventqueues_module.dll",
    ] {
        let path = PathBuf::from(artifact);
        assert!(is_skipped(&path, &stems));
        assert_eq!(module_id_for_artifact(&path), Some("tinyeventqueues"));
    }
}

#[test]
fn defers_tinysecurity_artifacts_until_host_callback_admission() {
    for artifact in [
        "/modules/libtinysecurity_module.so",
        "/modules/libtinysecurity_module_module.so",
        "/modules/tinysecurity_module_module.dll",
    ] {
        assert!(
            is_skipped(&PathBuf::from(artifact), &callback_bound_module_lib_stems()),
            "{artifact} must wait for TinySecurity's host callback binding"
        );
    }
    assert!(!should_defer_to_host_callback(&PathBuf::from(
        "/modules/libtinydocs.so"
    )));
}

/// A module that takes a host callback must not be admitted by the generic
/// search-path loader: it would be initialized with no binding and every later
/// callback-bound load would be refused as "already loaded without a callback
/// binding" (the `todo_list_*`, `thread_goal_*` and background-subagent
/// failures, which all reach `tinychannels`).
#[test]
fn defers_every_callback_bound_module_artifact_to_the_callback_load() {
    // The released library names (each module's `modules.toml` / archive).
    // Named here rather than derived from `CALLBACK_BOUND_MODULES`, so a
    // module dropped from that list fails this test.
    for lib in [
        "tinysecurity_module",
        "tinymcp",
        "tinyeventqueues",
        "tinychannels_module",
    ] {
        for artifact in [
            format!("/modules/lib{lib}.so"),
            format!("/modules/lib{lib}.dylib"),
            format!("/modules/{lib}.dll"),
        ] {
            let path = PathBuf::from(&artifact);
            assert!(
                should_defer_to_host_callback(&path),
                "{artifact} must wait for its host callback binding"
            );
        }
    }
}

const ISOLATED: &str = "OPENHUMAN_TEST_ISOLATED_MODULE_SEARCH_PATH";
const MODULE_PATH: &str = "OPENHUMAN_MODULE_PATH";

fn is_isolated() -> bool {
    std::env::var_os(ISOLATED).is_some()
}

/// Reruns `test` in a fresh process: the search path is process environment
/// and the module host is process-wide.
fn rerun_isolated(test: &str, set: &[(&str, &std::path::Path)], unset: &[&str]) {
    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--exact",
            &format!("modules::search_path::tests::{test}"),
            "--test-threads=1",
        ])
        .env(ISOLATED, "1");
    for (key, value) in set {
        command.env(key, value);
    }
    for key in unset {
        command.env_remove(key);
    }
    let output = command.output().expect("run the test in a fresh process");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success() && stdout.contains("test result: ok. 1 passed"),
        "isolated search-path test did not run and pass once\nstdout:\n{stdout}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn stand_in(dir: &std::path::Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, b"not a module").unwrap();
    path
}

async fn boot_outcomes() -> Vec<Result<ModuleInfo, tinybus::Error>> {
    let runtime = super::super::runtime::runtime().await.unwrap();
    load_enabled(runtime.host(), &[])
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_library_in_the_per_user_data_directory_is_not_considered() {
    if !is_isolated() {
        let data = tempfile::tempdir().unwrap();
        let modules = data.path().join("openhuman/modules");
        std::fs::create_dir_all(&modules).unwrap();
        stand_in(&modules, "libstray.so");
        stand_in(&modules, "libtinysearch_module.so");
        rerun_isolated(
            "a_library_in_the_per_user_data_directory_is_not_considered",
            &[("XDG_DATA_HOME", data.path())],
            &[MODULE_PATH],
        );
        return;
    }
    let runtime = super::super::runtime::runtime().await.unwrap();
    assert!(runtime.host().search_paths().is_empty());
    assert!(boot_outcomes().await.is_empty());
}

#[tokio::test]
async fn an_unregistered_library_on_the_module_path_is_not_considered() {
    if !is_isolated() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["libstray.so", "libstray.dylib", "stray.dll", "notes.txt"] {
            stand_in(dir.path(), name);
        }
        rerun_isolated(
            "an_unregistered_library_on_the_module_path_is_not_considered",
            &[(MODULE_PATH, dir.path())],
            &[],
        );
        return;
    }
    assert!(boot_outcomes().await.is_empty());
}

#[tokio::test]
async fn a_registered_module_on_the_module_path_is_still_considered() {
    if !is_isolated() {
        let dir = tempfile::tempdir().unwrap();
        let ext = std::env::consts::DLL_EXTENSION;
        stand_in(dir.path(), &format!("libstray.{ext}"));
        stand_in(dir.path(), &format!("libtinysearch_module.{ext}"));
        rerun_isolated(
            "a_registered_module_on_the_module_path_is_still_considered",
            &[(MODULE_PATH, dir.path())],
            &[],
        );
        return;
    }
    let outcomes = boot_outcomes().await;
    assert_eq!(outcomes.len(), 1, "{outcomes:?}");
}

#[test]
fn staged_artifact_matches_only_registered_names() {
    let ext = std::env::consts::DLL_EXTENSION;
    // Another platform's extension, chosen to sort before this one where it can.
    let foreign = if ext == "dylib" { "dll" } else { "dylib" };
    if !is_isolated() {
        let source = tempfile::tempdir().unwrap();
        let released = tempfile::tempdir().unwrap();
        stand_in(source.path(), &format!("libstray.{ext}"));
        stand_in(source.path(), &format!("libtinysearch.{foreign}"));
        std::fs::create_dir(source.path().join(format!("libtinysearch.{ext}"))).unwrap();
        stand_in(source.path(), "tinydocs_module.txt");
        stand_in(released.path(), &format!("libtinysearch_module.{ext}"));
        stand_in(released.path(), &format!("tinybox_module.{ext}"));
        let joined = std::env::join_paths([source.path(), released.path()]).unwrap();
        rerun_isolated(
            "staged_artifact_matches_only_registered_names",
            &[(MODULE_PATH, std::path::Path::new(&joined))],
            &[],
        );
        return;
    }
    let name = |id| staged_artifact(id).map(|path| path.file_name().unwrap().to_owned());
    assert_eq!(
        name("tinysearch"),
        Some(format!("libtinysearch_module.{ext}").into()),
        "a directory or another platform's library was taken"
    );
    assert_eq!(
        name("tinybox"),
        Some(format!("tinybox_module.{ext}").into())
    );
    assert_eq!(name("tinydocs"), None);
    assert_eq!(name("stray"), None);
}
