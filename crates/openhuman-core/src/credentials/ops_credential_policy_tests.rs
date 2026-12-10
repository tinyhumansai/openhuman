use super::*;
use crate::core::runtime::DispatchCtx;

// The process security policy follows the active profile across credential
// changes.

fn live_session_token(user: &str) -> String {
    let exp = chrono::Utc::now() + chrono::Duration::hours(1);
    jwt_with_payload(json!({ "sub": user, "exp": exp.timestamp() }))
}

/// Signs `user` in on top of `config` and returns the config now in effect.
async fn sign_in_as(config: &Config, user: &str) -> Config {
    store_session(
        &DispatchCtx::process_default(),
        config,
        &live_session_token(user),
        None,
        Some(json!({ "id": user })),
    )
    .await
    .unwrap();
    crate::config::load_config_with_timeout().await.unwrap()
}

/// Seeds the pre-login profile and `user`'s, saving Local-only and autonomy on
/// for `user`, and returns the pre-login config.
async fn seed_restricted_user(home: &std::path::Path, user: &str) -> crate::config::Config {
    crate::credentials::test_support::seed_plain_profile_configs(home, &[user]);
    crate::credentials::test_support::restrict_profile_config(home, user);
    crate::config::load_config_with_timeout().await.unwrap()
}

/// Signs `user` in from a pre-login core whose process policy was installed as
/// at boot, after checking that policy really is the pre-login one. Returns the
/// user's config.
async fn sign_in_with_boot_policy(
    pre_login: &crate::config::Config,
    user: &str,
) -> crate::config::Config {
    assert_eq!(pre_login.privacy.mode, crate::config::PrivacyMode::Standard);
    assert!(
        !pre_login.autonomy.enabled,
        "the pre-login profile has autonomy off"
    );
    crate::credentials::test_support::install_policy_as_at_boot(pre_login);
    crate::credentials::test_support::assert_process_policy_is(pre_login, "before sign-in");

    let user_scoped = sign_in_as(pre_login, user).await;
    assert_ne!(user_scoped.config_path, pre_login.config_path);
    assert_eq!(
        user_scoped.privacy.mode,
        crate::config::PrivacyMode::LocalOnly,
        "the fixture saves Local-only for the user"
    );
    assert!(
        user_scoped.autonomy.enabled,
        "the fixture saves autonomy on for the user"
    );
    user_scoped
}

// Signing in without a restart puts the user's saved Privacy Mode and autonomy
// settings in force for the whole process, not the pre-login ones it booted with.
#[tokio::test]
async fn signing_in_loads_the_users_security_policy() {
    let _inference = crate::inference::inference_test_guard_async().await;
    let _env_guard = crate::config::TEST_ENV_LOCK.lock().await;
    let _policy = crate::credentials::test_support::ProcessPolicyReset::new();
    let tmp = TempDir::new().unwrap();
    let _home = EnvVarGuard::set("HOME", tmp.path());
    let _env = EnvVarGuard::unset_many(&["OPENHUMAN_STORAGE_URL", "OPENHUMAN_WORKSPACE"]);
    let pre_login = seed_restricted_user(tmp.path(), "user-42").await;

    let user_scoped = sign_in_with_boot_policy(&pre_login, "user-42").await;

    crate::credentials::test_support::assert_process_policy_is(&user_scoped, "after sign-in");
}

// Signing out puts the pre-login profile's policy back in force.
#[tokio::test]
async fn signing_out_loads_the_pre_login_security_policy() {
    let _inference = crate::inference::inference_test_guard_async().await;
    let _env_guard = crate::config::TEST_ENV_LOCK.lock().await;
    let _policy = crate::credentials::test_support::ProcessPolicyReset::new();
    let tmp = TempDir::new().unwrap();
    let _home = EnvVarGuard::set("HOME", tmp.path());
    let _env = EnvVarGuard::unset_many(&["OPENHUMAN_STORAGE_URL", "OPENHUMAN_WORKSPACE"]);
    let pre_login = seed_restricted_user(tmp.path(), "user-42").await;
    let user_scoped = sign_in_with_boot_policy(&pre_login, "user-42").await;
    crate::credentials::test_support::assert_process_policy_is(&user_scoped, "after sign-in");

    clear_session(&DispatchCtx::process_default(), &user_scoped)
        .await
        .unwrap();

    crate::credentials::test_support::assert_process_policy_is(&pre_login, "after sign-out");
}

// Refreshing the same user's credential changes no profile, so a policy the
// user changed during the session (here its Privacy Mode) stays as it is.
#[tokio::test]
async fn refreshing_the_same_credential_keeps_the_security_policy() {
    let _inference = crate::inference::inference_test_guard_async().await;
    let _env_guard = crate::config::TEST_ENV_LOCK.lock().await;
    let _policy = crate::credentials::test_support::ProcessPolicyReset::new();
    let tmp = TempDir::new().unwrap();
    let _home = EnvVarGuard::set("HOME", tmp.path());
    let _env = EnvVarGuard::unset_many(&["OPENHUMAN_STORAGE_URL", "OPENHUMAN_WORKSPACE"]);
    crate::credentials::test_support::seed_plain_profile_configs(tmp.path(), &["user-42"]);
    let pre_login = crate::config::load_config_with_timeout().await.unwrap();
    crate::credentials::test_support::install_policy_as_at_boot(&pre_login);
    let token = live_session_token("user-42");
    let store = |config: crate::config::Config| {
        let token = token.clone();
        async move {
            store_session(
                &DispatchCtx::process_default(),
                &config,
                &token,
                None,
                Some(json!({ "id": "user-42" })),
            )
            .await
            .unwrap();
        }
    };
    store(pre_login).await;
    let user_scoped = crate::config::load_config_with_timeout().await.unwrap();
    crate::security::live_policy::reload_privacy(crate::config::PrivacyMode::LocalOnly)
        .expect("a process policy is installed");
    let before = crate::security::live_policy::current().unwrap();
    assert_eq!(before.privacy_mode, crate::config::PrivacyMode::LocalOnly);

    store(user_scoped).await;

    let after = crate::security::live_policy::current().unwrap();
    assert!(
        std::sync::Arc::ptr_eq(&before, &after),
        "a same-user refresh must not rebuild the process policy"
    );
}

// Approvals, "Always allow" grants and their history follow the signed-in profile.
#[tokio::test]
async fn signing_in_moves_the_approval_gate_to_the_users_workspace() {
    let _inference = crate::inference::inference_test_guard_async().await;
    let _env_guard = crate::config::TEST_ENV_LOCK.lock().await;
    let _policy = crate::credentials::test_support::ProcessPolicyReset::new();
    let tmp = TempDir::new().unwrap();
    let _home = EnvVarGuard::set("HOME", tmp.path());
    let _env = EnvVarGuard::unset_many(&["OPENHUMAN_STORAGE_URL", "OPENHUMAN_WORKSPACE"]);
    let pre_login = seed_restricted_user(tmp.path(), "user-42").await;
    let gate = crate::credentials::test_support::ApprovalGateOn::new(&pre_login);

    let user_scoped = sign_in_with_boot_policy(&pre_login, "user-42").await;

    assert_eq!(
        gate.gate.config_snapshot().workspace_dir,
        user_scoped.workspace_dir
    );
}

#[tokio::test]
async fn signing_out_moves_the_approval_gate_back_to_the_pre_login_workspace() {
    let _inference = crate::inference::inference_test_guard_async().await;
    let _env_guard = crate::config::TEST_ENV_LOCK.lock().await;
    let _policy = crate::credentials::test_support::ProcessPolicyReset::new();
    let tmp = TempDir::new().unwrap();
    let _home = EnvVarGuard::set("HOME", tmp.path());
    let _env = EnvVarGuard::unset_many(&["OPENHUMAN_STORAGE_URL", "OPENHUMAN_WORKSPACE"]);
    let pre_login = seed_restricted_user(tmp.path(), "user-42").await;
    let gate = crate::credentials::test_support::ApprovalGateOn::new(&pre_login);
    let user_scoped = sign_in_with_boot_policy(&pre_login, "user-42").await;

    clear_session(&DispatchCtx::process_default(), &user_scoped)
        .await
        .unwrap();

    assert_eq!(
        gate.gate.config_snapshot().workspace_dir,
        pre_login.workspace_dir
    );
}

// A profile's workspace hooks run while that profile is active, and only then.
#[tokio::test]
async fn signing_in_loads_the_users_workspace_hooks() {
    let _inference = crate::inference::inference_test_guard_async().await;
    let _env_guard = crate::config::TEST_ENV_LOCK.lock().await;
    let _policy = crate::credentials::test_support::ProcessPolicyReset::new();
    let tmp = TempDir::new().unwrap();
    let _home = EnvVarGuard::set("HOME", tmp.path());
    let _env = EnvVarGuard::unset_many(&["OPENHUMAN_STORAGE_URL", "OPENHUMAN_WORKSPACE"]);
    let pre_login = seed_restricted_user(tmp.path(), "user-42").await;
    let hooks = crate::credentials::test_support::seed_workspace_hooks(tmp.path(), "user-42");
    crate::hooks::init(&DispatchCtx::process_default(), &pre_login).await;
    assert!(!crate::hooks::host::production_snapshot()
        .await
        .sources
        .contains(&hooks));

    let user_scoped = sign_in_with_boot_policy(&pre_login, "user-42").await;

    assert_eq!(hooks, user_scoped.workspace_dir.join("hooks.json"));
    let loaded = crate::hooks::host::production_snapshot().await;
    assert!(loaded.sources.contains(&hooks), "{:?}", loaded.sources);
    assert_eq!(
        loaded
            .for_event(tinyagents_hooks::command::HookEvent::BeforeSubmitPrompt)
            .len(),
        1
    );
}

#[tokio::test]
async fn signing_out_drops_the_previous_users_workspace_hooks() {
    let _inference = crate::inference::inference_test_guard_async().await;
    let _env_guard = crate::config::TEST_ENV_LOCK.lock().await;
    let _policy = crate::credentials::test_support::ProcessPolicyReset::new();
    let tmp = TempDir::new().unwrap();
    let _home = EnvVarGuard::set("HOME", tmp.path());
    let _env = EnvVarGuard::unset_many(&["OPENHUMAN_STORAGE_URL", "OPENHUMAN_WORKSPACE"]);
    let pre_login = seed_restricted_user(tmp.path(), "user-42").await;
    let hooks = crate::credentials::test_support::seed_workspace_hooks(tmp.path(), "user-42");
    crate::hooks::init(&DispatchCtx::process_default(), &pre_login).await;
    let user_scoped = sign_in_with_boot_policy(&pre_login, "user-42").await;
    assert!(crate::hooks::host::production_snapshot()
        .await
        .sources
        .contains(&hooks));

    clear_session(&DispatchCtx::process_default(), &user_scoped)
        .await
        .unwrap();

    assert!(!crate::hooks::host::production_snapshot()
        .await
        .sources
        .contains(&hooks));
}
