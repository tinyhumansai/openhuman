use super::*;

#[test]
fn explicit_scratch_workspace_cannot_activate_operator_user() {
    let _guard = crate::config::TEST_ENV_LOCK.blocking_lock();
    let previous = std::env::var_os("OPENHUMAN_WORKSPACE");
    let scratch = tempfile::tempdir().unwrap();
    unsafe {
        std::env::set_var("OPENHUMAN_WORKSPACE", scratch.path());
    }
    assert!(!operator_user_activation_allowed());
    match previous {
        Some(value) => unsafe { std::env::set_var("OPENHUMAN_WORKSPACE", value) },
        None => unsafe { std::env::remove_var("OPENHUMAN_WORKSPACE") },
    }
}

#[test]
fn first_user_activation_queues_prelogin_purge_in_the_removed_workspace() {
    use crate::memory::deletion::{pending, PendingDeletion};
    use crate::threads::store::{ensure_thread, list_threads, CreateConversationThread};

    let tmp = tempfile::tempdir().unwrap();
    let env = crate::config::test_env::EnvVarGuard::locked().with("HOME", tmp.path());

    let root = crate::config::default_root_openhuman_dir().unwrap();
    let _env = env.with("OPENHUMAN_WORKSPACE", &root);
    let prelogin_workspace = crate::config::pre_login_user_dir(&root).join("workspace");
    let active_workspace = crate::config::user_openhuman_dir(&root, "new-user").join("workspace");
    crate::storage::local::use_persistent_default_for_test(&prelogin_workspace);
    let ctx = crate::core::runtime::DispatchCtx::unbound();
    assert!(operator_user_activation_allowed());
    assert!(crate::config::read_active_user_id(&root).is_none());
    ensure_thread(
        &ctx,
        prelogin_workspace.clone(),
        CreateConversationThread {
            id: "prelogin-channel-thread".to_string(),
            title: "Pre-login thread".to_string(),
            created_at: "2026-10-18T00:00:00Z".to_string(),
            parent_thread_id: None,
            labels: None,
            personality_id: None,
            working_dir: None,
        },
    )
    .unwrap();
    assert_eq!(
        list_threads(&ctx, prelogin_workspace.clone())
            .unwrap()
            .iter()
            .map(|thread| thread.id.as_str())
            .collect::<Vec<_>>(),
        vec!["prelogin-channel-thread"]
    );

    let activation = activate_user_scope(&ctx, "new-user").unwrap();
    // Activation alone is reversible: nothing is purged before the credential
    // is committed.
    assert_eq!(
        list_threads(&ctx, prelogin_workspace.clone())
            .unwrap()
            .len(),
        1
    );
    complete(&ctx, &activation);

    assert!(list_threads(&ctx, prelogin_workspace.clone())
        .unwrap()
        .is_empty());
    assert_eq!(
        pending(&prelogin_workspace),
        vec![PendingDeletion::Thread {
            thread_id: "prelogin-channel-thread".to_string(),
        }]
    );
    assert!(pending(&active_workspace).is_empty());
}

#[test]
fn a_rolled_back_first_activation_keeps_prelogin_threads_and_leaves_no_profile() {
    use crate::threads::store::{ensure_thread, list_threads, CreateConversationThread};

    let tmp = tempfile::tempdir().unwrap();
    let env = crate::config::test_env::EnvVarGuard::locked().with("HOME", tmp.path());
    let root = crate::config::default_root_openhuman_dir().unwrap();
    let _env = env.with("OPENHUMAN_WORKSPACE", &root);
    let prelogin_workspace = crate::config::pre_login_user_dir(&root).join("workspace");
    let user_dir = crate::config::user_openhuman_dir(&root, "failed-user");
    crate::storage::local::use_persistent_default_for_test(&prelogin_workspace);
    let ctx = crate::core::runtime::DispatchCtx::unbound();
    ensure_thread(
        &ctx,
        prelogin_workspace.clone(),
        CreateConversationThread {
            id: "prelogin-thread".to_string(),
            title: "Pre-login thread".to_string(),
            created_at: "2026-11-04T00:00:00Z".to_string(),
            parent_thread_id: None,
            labels: None,
            personality_id: None,
            working_dir: None,
        },
    )
    .unwrap();

    let activation = activate_user_scope(&ctx, "failed-user").unwrap();
    assert_eq!(
        crate::config::read_active_user_id(&root).as_deref(),
        Some("failed-user")
    );
    std::fs::write(
        user_dir.join("config.toml"),
        "# written by the failed sign-in",
    )
    .unwrap();
    roll_back_user_scope_activation(activation).unwrap();

    assert!(crate::config::read_active_user_id(&root).is_none());
    assert!(
        !user_dir.exists(),
        "the half-created profile must be removed"
    );
    assert_eq!(
        list_threads(&ctx, prelogin_workspace)
            .unwrap()
            .iter()
            .map(|thread| thread.id.as_str())
            .collect::<Vec<_>>(),
        vec!["prelogin-thread"]
    );
}

#[test]
fn a_rolled_back_account_switch_restores_the_previous_user_and_keeps_their_profile() {
    let tmp = tempfile::tempdir().unwrap();
    let env = crate::config::test_env::EnvVarGuard::locked().with("HOME", tmp.path());
    let root = crate::config::default_root_openhuman_dir().unwrap();
    let _env = env.with("OPENHUMAN_WORKSPACE", &root);
    let ctx = crate::core::runtime::DispatchCtx::unbound();
    let user_a = crate::config::user_openhuman_dir(&root, "user-a");
    std::fs::create_dir_all(&user_a).unwrap();
    crate::config::write_active_user_id(&root, "user-a").unwrap();

    let activation = activate_user_scope(&ctx, "user-b").unwrap();
    assert_eq!(
        crate::config::read_active_user_id(&root).as_deref(),
        Some("user-b")
    );
    roll_back_user_scope_activation(activation).unwrap();

    assert_eq!(
        crate::config::read_active_user_id(&root).as_deref(),
        Some("user-a")
    );
    assert!(user_a.is_dir());
    assert!(!crate::config::user_openhuman_dir(&root, "user-b").exists());
}

fn complete(
    ctx: &crate::core::runtime::DispatchCtx,
    activation: &UserScopeActivation,
) -> Vec<String> {
    runtime().block_on(complete_user_scope_activation(ctx, activation))
}

fn test_thread(id: &str) -> crate::threads::store::CreateConversationThread {
    crate::threads::store::CreateConversationThread {
        id: id.to_string(),
        title: id.to_string(),
        created_at: "2026-12-07T00:00:00Z".to_string(),
        parent_thread_id: None,
        labels: None,
        personality_id: None,
        working_dir: None,
    }
}

fn thread_ids(ctx: &crate::core::runtime::DispatchCtx, workspace: &std::path::Path) -> Vec<String> {
    crate::threads::store::list_threads(ctx, workspace.to_path_buf())
        .unwrap()
        .into_iter()
        .map(|thread| thread.id)
        .collect()
}

#[test]
fn completing_a_sign_in_clears_the_prelogin_store_and_keeps_the_installed_backends_threads() {
    use crate::memory::deletion::pending;
    use crate::threads::store::{ensure_thread, ConversationStore};

    let tmp = tempfile::tempdir().unwrap();
    let env = crate::config::test_env::EnvVarGuard::locked().with("HOME", tmp.path());
    let root = crate::config::default_root_openhuman_dir().unwrap();
    let _env = env.with("OPENHUMAN_WORKSPACE", &root);
    let prelogin_workspace = crate::config::pre_login_user_dir(&root).join("workspace");
    let active_workspace = crate::config::user_openhuman_dir(&root, "new-user").join("workspace");
    crate::storage::local::use_persistent_default_for_test(&prelogin_workspace);
    let ctx = crate::core::runtime::DispatchCtx::unbound();
    ensure_thread(&ctx, prelogin_workspace.clone(), test_thread("prelogin")).unwrap();

    let account = crate::storage::test_support::sqlite_backend().unwrap();
    let installed = crate::storage::test_support::install_for_test(
        &account.url,
        std::sync::Arc::clone(&account.backend),
    );
    ensure_thread(
        &ctx,
        active_workspace.clone(),
        test_thread("account-thread"),
    )
    .unwrap();
    let account_store = ConversationStore::new(ctx.clone(), active_workspace.clone());
    account_store
        .record_transcript_key("account-thread", "account-key")
        .unwrap();

    let activation = activate_user_scope(&ctx, "new-user").unwrap();
    complete(&ctx, &activation);

    assert_eq!(thread_ids(&ctx, &active_workspace), vec!["account-thread"]);
    assert_eq!(
        account_store.transcript_key("account-thread").unwrap(),
        Some("account-key".to_string())
    );
    assert!(pending(&active_workspace).is_empty());
    drop(installed);
    assert!(thread_ids(&ctx, &prelogin_workspace).is_empty());
}

#[test]
fn activation_refuses_an_id_that_is_not_one_path_segment_and_touches_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let env = crate::config::test_env::EnvVarGuard::locked().with("HOME", tmp.path());
    let root = crate::config::default_root_openhuman_dir().unwrap();
    let _env = env.with("OPENHUMAN_WORKSPACE", &root);
    let ctx = crate::core::runtime::DispatchCtx::unbound();
    let sibling = crate::config::user_openhuman_dir(&root, "other-user");
    std::fs::create_dir_all(&sibling).unwrap();
    std::fs::write(sibling.join("keep.txt"), "profile").unwrap();
    let outside = tmp.path().join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("keep.txt"), "outside").unwrap();
    crate::config::write_active_user_id(&root, "user-a").unwrap();
    let outside_id = outside.display().to_string();

    for id in [
        "x/../../..",
        "x/../other-user",
        "C:other-user",
        outside_id.as_str(),
        "x/y",
        "x\\y",
        ".",
        "..",
        "",
    ] {
        assert!(
            activate_user_scope(&ctx, id).is_err(),
            "{id:?} must be refused"
        );
        assert_eq!(
            crate::config::read_active_user_id(&root).as_deref(),
            Some("user-a")
        );
        assert!(!crate::config::user_openhuman_dir(&root, "x").exists());
    }
    assert_eq!(
        std::fs::read_to_string(sibling.join("keep.txt")).unwrap(),
        "profile"
    );
    assert_eq!(
        std::fs::read_to_string(outside.join("keep.txt")).unwrap(),
        "outside"
    );
}

#[test]
fn signing_in_again_after_a_sign_out_keeps_the_accounts_threads() {
    use crate::threads::store::ensure_thread;

    let tmp = tempfile::tempdir().unwrap();
    let env = crate::config::test_env::EnvVarGuard::locked().with("HOME", tmp.path());
    let root = crate::config::default_root_openhuman_dir().unwrap();
    let _env = env.with("OPENHUMAN_WORKSPACE", &root);
    let active_workspace = crate::config::user_openhuman_dir(&root, "user-a").join("workspace");
    let ctx = crate::core::runtime::DispatchCtx::unbound();
    let account = crate::storage::test_support::sqlite_backend().unwrap();
    let _installed = crate::storage::test_support::install_for_test(
        &account.url,
        std::sync::Arc::clone(&account.backend),
    );

    let activation = activate_user_scope(&ctx, "user-a").unwrap();
    complete(&ctx, &activation);
    ensure_thread(
        &ctx,
        active_workspace.clone(),
        test_thread("account-thread"),
    )
    .unwrap();
    deactivate_user_scope().unwrap();
    let activation = activate_user_scope(&ctx, "user-a").unwrap();
    complete(&ctx, &activation);

    assert_eq!(thread_ids(&ctx, &active_workspace), vec!["account-thread"]);
}

#[test]
fn completing_a_sign_in_with_no_prelogin_store_creates_none() {
    let tmp = tempfile::tempdir().unwrap();
    let env = crate::config::test_env::EnvVarGuard::locked().with("HOME", tmp.path());
    let root = crate::config::default_root_openhuman_dir().unwrap();
    let _env = env.with("OPENHUMAN_WORKSPACE", &root);
    let prelogin_dir = crate::config::pre_login_user_dir(&root);
    let prelogin_workspace = prelogin_dir.join("workspace");
    crate::storage::local::use_persistent_default_for_test(&prelogin_workspace);
    let ctx = crate::core::runtime::DispatchCtx::unbound();

    let activation = activate_user_scope(&ctx, "new-user").unwrap();
    let logs = complete(&ctx, &activation);

    assert!(logs.is_empty());
    assert!(!prelogin_dir.exists());
}

#[test]
fn a_rolled_back_activation_keeps_a_user_directory_that_already_existed() {
    let tmp = tempfile::tempdir().unwrap();
    let env = crate::config::test_env::EnvVarGuard::locked().with("HOME", tmp.path());
    let root = crate::config::default_root_openhuman_dir().unwrap();
    let _env = env.with("OPENHUMAN_WORKSPACE", &root);
    let ctx = crate::core::runtime::DispatchCtx::unbound();
    let user_dir = crate::config::user_openhuman_dir(&root, "returning-user");
    std::fs::create_dir_all(&user_dir).unwrap();
    std::fs::write(user_dir.join("config.toml"), "# existing profile").unwrap();

    let activation = activate_user_scope(&ctx, "returning-user").unwrap();
    roll_back_user_scope_activation(activation).unwrap();

    assert!(crate::config::read_active_user_id(&root).is_none());
    assert_eq!(
        std::fs::read_to_string(user_dir.join("config.toml")).unwrap(),
        "# existing profile"
    );
}

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}

fn remember_thread(
    workspace: &std::path::Path,
    thread_id: &str,
) -> std::sync::Arc<tinymemory_api::conformance::ReferenceEngine> {
    use tinymemory_api::{MemoryEngine, MemoryMeta, Role, StoreItem, Turn};

    let engine = std::sync::Arc::new(tinymemory_api::conformance::ReferenceEngine::new());
    crate::memory::engine::install_test_engine(workspace, engine.clone());
    runtime()
        .block_on(engine.store(StoreItem::Conversation {
            turns: vec![Turn::new(Role::User, "pre-login message".to_string())],
            meta: MemoryMeta {
                thread_id: Some(thread_id.to_string()),
                ..MemoryMeta::default()
            },
        }))
        .unwrap();
    engine
}

fn remembered(engine: &tinymemory_api::conformance::ReferenceEngine) -> usize {
    runtime()
        .block_on(crate::memory::test_fixtures::stored(
            engine,
            tinymemory_api::MetaFilter::default(),
        ))
        .len()
}

#[test]
fn explicit_storage_keeps_pre_login_threads_out_of_the_account() {
    use crate::threads::store::ensure_thread;

    let tmp = tempfile::tempdir().unwrap();
    let env = crate::config::test_env::EnvVarGuard::locked().with("HOME", tmp.path());
    let root = crate::config::default_root_openhuman_dir().unwrap();
    let _env = env.with("OPENHUMAN_WORKSPACE", &root);
    let prelogin_workspace = crate::config::pre_login_user_dir(&root).join("workspace");
    std::fs::create_dir_all(&prelogin_workspace).unwrap();
    let active_workspace = crate::config::user_openhuman_dir(&root, "new-user").join("workspace");
    let ctx = crate::core::runtime::DispatchCtx::unbound();
    let shared = crate::storage::test_support::sqlite_backend().unwrap();
    let _installed = crate::storage::test_support::install_for_test(
        &shared.url,
        std::sync::Arc::clone(&shared.backend),
    );
    ensure_thread(&ctx, prelogin_workspace.clone(), test_thread("prelogin")).unwrap();
    ensure_thread(
        &ctx,
        active_workspace.clone(),
        test_thread("account-thread"),
    )
    .unwrap();

    assert_eq!(thread_ids(&ctx, &prelogin_workspace), vec!["prelogin"]);
    assert_eq!(thread_ids(&ctx, &active_workspace), vec!["account-thread"]);

    let activation = activate_user_scope(&ctx, "new-user").unwrap();
    complete(&ctx, &activation);

    assert_eq!(thread_ids(&ctx, &active_workspace), vec!["account-thread"]);
    assert!(thread_ids(&ctx, &prelogin_workspace).is_empty());

    deactivate_user_scope().unwrap();
    let activation = activate_user_scope(&ctx, "new-user").unwrap();
    complete(&ctx, &activation);

    assert_eq!(thread_ids(&ctx, &active_workspace), vec!["account-thread"]);
}

#[test]
fn pinned_purge_drains_pre_login_deletions() {
    use crate::memory::deletion::pending;
    use crate::threads::store::ensure_thread;

    let tmp = tempfile::tempdir().unwrap();
    let env = crate::config::test_env::EnvVarGuard::locked().with("HOME", tmp.path());
    let root = crate::config::default_root_openhuman_dir().unwrap();
    let _env = env.with("OPENHUMAN_WORKSPACE", &root);
    let prelogin_workspace = crate::config::pre_login_user_dir(&root).join("workspace");
    crate::storage::local::use_persistent_default_for_test(&prelogin_workspace);
    let ctx = crate::core::runtime::DispatchCtx::unbound();
    ensure_thread(&ctx, prelogin_workspace.clone(), test_thread("prelogin")).unwrap();
    let engine = remember_thread(&prelogin_workspace, "prelogin");

    let account = crate::storage::test_support::sqlite_backend().unwrap();
    let installed = crate::storage::test_support::install_for_test(
        &account.url,
        std::sync::Arc::clone(&account.backend),
    );
    let activation = activate_user_scope(&ctx, "new-user").unwrap();
    complete(&ctx, &activation);
    drop(installed);

    assert_eq!(remembered(&engine), 0);
    assert!(pending(&prelogin_workspace).is_empty());
    crate::memory::engine::remove_test_engine(&prelogin_workspace);
}

#[test]
fn explicit_purge_drains_pre_login_deletions() {
    use crate::memory::deletion::pending;
    use crate::threads::store::ensure_thread;

    let tmp = tempfile::tempdir().unwrap();
    let env = crate::config::test_env::EnvVarGuard::locked().with("HOME", tmp.path());
    let root = crate::config::default_root_openhuman_dir().unwrap();
    let _env = env.with("OPENHUMAN_WORKSPACE", &root);
    let prelogin_workspace = crate::config::pre_login_user_dir(&root).join("workspace");
    std::fs::create_dir_all(&prelogin_workspace).unwrap();
    let ctx = crate::core::runtime::DispatchCtx::unbound();
    let shared = crate::storage::test_support::sqlite_backend().unwrap();
    let _installed = crate::storage::test_support::install_for_test(
        &shared.url,
        std::sync::Arc::clone(&shared.backend),
    );
    ensure_thread(&ctx, prelogin_workspace.clone(), test_thread("prelogin")).unwrap();
    let engine = remember_thread(&prelogin_workspace, "prelogin");

    let activation = activate_user_scope(&ctx, "new-user").unwrap();
    complete(&ctx, &activation);

    assert_eq!(remembered(&engine), 0);
    assert!(pending(&prelogin_workspace).is_empty());
    crate::memory::engine::remove_test_engine(&prelogin_workspace);
}

#[test]
fn an_owed_pre_login_deletion_stays_on_the_pre_login_store() {
    use crate::memory::deletion::{pending, PendingDeletion};
    use crate::threads::store::ensure_thread;

    let tmp = tempfile::tempdir().unwrap();
    let env = crate::config::test_env::EnvVarGuard::locked().with("HOME", tmp.path());
    let root = crate::config::default_root_openhuman_dir().unwrap();
    let _env = env.with("OPENHUMAN_WORKSPACE", &root);
    let prelogin_workspace = crate::config::pre_login_user_dir(&root).join("workspace");
    crate::storage::local::use_persistent_default_for_test(&prelogin_workspace);
    let ctx = crate::core::runtime::DispatchCtx::unbound();
    ensure_thread(&ctx, prelogin_workspace.clone(), test_thread("prelogin")).unwrap();
    crate::memory::test_fixtures::RefusingEngine::out_of_credits().bind(&Config {
        workspace_dir: prelogin_workspace.clone(),
        ..Config::default()
    });

    let account = crate::storage::test_support::sqlite_backend().unwrap();
    let installed = crate::storage::test_support::install_for_test(
        &account.url,
        std::sync::Arc::clone(&account.backend),
    );
    let activation = activate_user_scope(&ctx, "new-user").unwrap();
    complete(&ctx, &activation);

    assert!(pending(&prelogin_workspace).is_empty());
    drop(installed);
    assert_eq!(
        pending(&prelogin_workspace),
        vec![PendingDeletion::Thread {
            thread_id: "prelogin".to_string(),
        }]
    );
    crate::memory::engine::remove_test_engine(&prelogin_workspace);
}
