use super::*;
use crate::config::Config;
use crate::storage::state_kv::StateKv;
use crate::storage::test_support::memory_backend;
use crate::storage::Scope;
use std::collections::BTreeMap;
use std::sync::Arc;

fn docs_in(storage: &Arc<dyn crate::storage::StorageBackend>, scope: &Scope) -> Docs {
    Docs::over(&storage.for_scope(scope).unwrap())
}

fn local_docs() -> Docs {
    let storage = memory_backend();
    docs_in(&storage, &Scope::local())
}

fn path() -> &'static str {
    "composio_identities.json"
}

#[test]
fn a_missing_file_loads_the_default() {
    let loaded: BTreeMap<String, u32> = local_docs().load(path()).unwrap();
    assert!(loaded.is_empty());
}

#[test]
fn save_then_load_round_trips_by_file_name() {
    let docs = local_docs();
    let mut value = BTreeMap::new();
    value.insert("gmail".to_string(), 3u32);
    docs.save(path(), &value).unwrap();
    let loaded: BTreeMap<String, u32> = docs.load("composio_identities.json").unwrap();
    assert_eq!(loaded, value);
    let other: BTreeMap<String, u32> = docs.load("composio_user_scopes.json").unwrap();
    assert!(other.is_empty());
}

#[test]
fn scopes_do_not_see_each_others_state() {
    let storage = memory_backend();
    let mut value = BTreeMap::new();
    value.insert("gmail".to_string(), 1u32);
    docs_in(&storage, &Scope::tenant("alice").unwrap())
        .save(path(), &value)
        .unwrap();
    let bob: BTreeMap<String, u32> = docs_in(&storage, &Scope::tenant("bob").unwrap())
        .load(path())
        .unwrap();
    assert!(bob.is_empty());
}

#[tokio::test]
async fn the_file_store_dispatches_to_documents_when_a_backend_is_pinned() {
    let storage = memory_backend();
    let docs = docs_in(&storage, &Scope::local());
    let dir = tempfile::tempdir().unwrap();
    let config = Config {
        workspace_dir: dir.path().to_path_buf(),
        ..Config::default()
    };
    let mut value = BTreeMap::new();
    value.insert("gmail".to_string(), 7u32);
    // Pin on this thread for the awaits below (a current-thread runtime).
    super::TEST_OVERRIDE.with(|slot| *slot.borrow_mut() = Some(docs.clone()));
    super::super::file_store::save(
        &crate::core::runtime::DispatchCtx::ambient(),
        &config,
        "composio_identities.json",
        &value,
    )
    .await
    .unwrap();
    let loaded: BTreeMap<String, u32> = super::super::file_store::load(
        &crate::core::runtime::DispatchCtx::ambient(),
        &config,
        "composio_identities.json",
    )
    .await
    .unwrap();
    super::TEST_OVERRIDE.with(|slot| *slot.borrow_mut() = None);
    assert_eq!(loaded, value);
    assert!(!dir.path().join("storage").exists());
}

#[test]
fn update_creates_applies_and_skips_unchanged() {
    let docs = local_docs();
    let added = docs
        .update(path(), |v: &mut BTreeMap<String, u32>| {
            v.insert("gmail".into(), 1);
            (v.len(), true)
        })
        .unwrap();
    assert_eq!(added, 1);
    let unchanged = docs
        .update(path(), |v: &mut BTreeMap<String, u32>| (v.len(), false))
        .unwrap();
    assert_eq!(unchanged, 1);
    let loaded: BTreeMap<String, u32> = docs.load(path()).unwrap();
    assert_eq!(loaded.get("gmail"), Some(&1));
}

#[test]
fn concurrent_updates_do_not_lose_each_other() {
    let docs = local_docs();
    let handles: Vec<_> = (0..8u32)
        .map(|n| {
            let docs = docs.clone();
            std::thread::spawn(move || {
                docs.update(path(), move |v: &mut BTreeMap<String, u32>| {
                    v.insert(format!("k{n}"), n);
                    ((), true)
                })
                .unwrap();
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
    let loaded: BTreeMap<String, u32> = docs.load(path()).unwrap();
    assert_eq!(loaded.len(), 8);
}

#[test]
fn values_are_tsd_kv_entries_that_kv_itself_reads_and_updates_in_place() {
    let storage = memory_backend();
    let docs = docs_in(&storage, &Scope::local());
    let mut value = BTreeMap::new();
    value.insert("gmail".to_string(), 1u32);
    docs.save(path(), &value).unwrap();

    // `update` writes the same document `Kv` reads, so the two never drift.
    let bumped = docs
        .update::<BTreeMap<String, u32>, u32>(path(), |map| {
            let next = map.get("gmail").copied().unwrap_or(0) + 1;
            map.insert("gmail".into(), next);
            (next, true)
        })
        .unwrap();
    assert_eq!(bumped, 2);

    let scoped = storage.for_scope(&Scope::local()).unwrap();
    let kv = StateKv::over(&scoped, "composio", "state");
    let read: Option<BTreeMap<String, u32>> = kv.get(path()).unwrap();
    assert_eq!(read.unwrap()["gmail"], 2);
}

#[test]
fn an_unchanged_update_writes_nothing_and_returns_its_result() {
    let docs = local_docs();
    let seen = docs
        .update::<BTreeMap<String, u32>, usize>(path(), |map| (map.len(), false))
        .unwrap();
    assert_eq!(seen, 0);
    let loaded: BTreeMap<String, u32> = docs.load(path()).unwrap();
    assert!(loaded.is_empty());
}

#[cfg(feature = "storage-sqlite")]
#[test]
fn the_import_marker_is_a_migrations_entry_and_stops_a_second_import() {
    let storage = crate::storage::test_support::sqlite_backend().unwrap();
    let docs = Docs::on_backend(&storage.backend, &Scope::local()).unwrap();
    let workspace = std::path::PathBuf::from("/workspace-a");
    assert!(!docs.legacy_imported(&workspace, path()).unwrap());
    assert!(docs
        .import_if_absent(&workspace, path(), serde_json::json!({ "gmail": 5 }))
        .unwrap());
    assert!(docs.legacy_imported(&workspace, path()).unwrap());
    let loaded: BTreeMap<String, u32> = docs.load(path()).unwrap();
    assert_eq!(loaded["gmail"], 5);
}

#[cfg(feature = "storage-sqlite")]
#[test]
fn a_second_workspace_on_a_shared_backend_still_imports_its_own_file() {
    let storage = crate::storage::test_support::sqlite_backend().unwrap();
    let docs = Docs::on_backend(&storage.backend, &Scope::local()).unwrap();
    let first = std::path::PathBuf::from("/workspace-a");
    let second = std::path::PathBuf::from("/workspace-b");
    docs.finish_legacy(&first, path()).unwrap();
    assert!(docs.legacy_imported(&first, path()).unwrap());
    assert!(!docs.legacy_imported(&second, path()).unwrap());
    assert!(docs
        .import_if_absent(&second, path(), serde_json::json!({ "gmail": 9 }))
        .unwrap());
    let loaded: BTreeMap<String, u32> = docs.load(path()).unwrap();
    assert_eq!(loaded["gmail"], 9);
}

#[cfg(feature = "storage-sqlite")]
#[test]
fn another_spelling_of_the_same_workspace_shares_its_import_marker() {
    let storage = crate::storage::test_support::sqlite_backend().unwrap();
    let docs = Docs::on_backend(&storage.backend, &Scope::local()).unwrap();
    docs.finish_legacy(&std::path::PathBuf::from("/workspace-a"), path())
        .unwrap();
    for spelling in ["/workspace-a/", "/workspace-a/.", "//workspace-a"] {
        assert!(
            docs.legacy_imported(&std::path::PathBuf::from(spelling), path())
                .unwrap(),
            "{spelling}"
        );
    }
    assert!(!docs
        .legacy_imported(&std::path::PathBuf::from("/workspace-ab"), path())
        .unwrap());
}

#[cfg(feature = "storage-sqlite")]
#[test]
fn an_import_after_the_import_finished_writes_nothing() {
    let storage = crate::storage::test_support::sqlite_backend().unwrap();
    let docs = Docs::on_backend(&storage.backend, &Scope::local()).unwrap();
    let workspace = std::path::PathBuf::from("/workspace-a");
    // A load that found no legacy file finished the import first; a racing
    // import that passed the marker check earlier must not land afterwards.
    docs.finish_legacy(&workspace, path()).unwrap();
    assert!(!docs
        .import_if_absent(&workspace, path(), serde_json::json!({ "gmail": 4 }))
        .unwrap());
    let loaded: BTreeMap<String, u32> = docs.load(path()).unwrap();
    assert!(loaded.is_empty(), "{loaded:?}");
}

#[cfg(feature = "storage-sqlite")]
#[test]
fn a_name_only_marker_from_an_earlier_install_still_counts_as_imported() {
    let storage = crate::storage::test_support::sqlite_backend().unwrap();
    let docs = Docs::on_backend(&storage.backend, &Scope::local()).unwrap();
    crate::storage::import_state::set_done(&docs.repo, IMPORT_OWNER, &name_only_step(path()))
        .unwrap();
    assert!(docs
        .legacy_imported(&std::path::PathBuf::from("/workspace-a"), path())
        .unwrap());
}
