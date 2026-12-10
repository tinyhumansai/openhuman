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

// The session-expiry teardown runs through these operations: a sign-in loads
// the user's saved security policy and the sign-out puts the pre-login one back.
#[tokio::test]
async fn signing_in_and_out_loads_each_profiles_security_policy() {
    use crate::credentials::test_support as fixture;
    let _inference = crate::inference::inference_test_guard_async().await;
    let _env_guard = crate::config::TEST_ENV_LOCK.lock().await;
    let _policy = fixture::ProcessPolicyReset::new();
    let tmp = TempDir::new().unwrap();
    let _home = EnvVarGuard::set("HOME", tmp.path());
    let _env = EnvVarGuard::unset_many(&["OPENHUMAN_STORAGE_URL", "OPENHUMAN_WORKSPACE"]);
    fixture::seed_plain_profile_configs(tmp.path(), &["user-42"]);
    fixture::restrict_profile_config(tmp.path(), "user-42");
    let pre_login = crate::config::load_config_with_timeout().await.unwrap();
    assert_eq!(pre_login.privacy.mode, crate::config::PrivacyMode::Standard);
    assert!(
        !pre_login.autonomy.enabled,
        "the pre-login profile has autonomy off"
    );
    fixture::install_policy_as_at_boot(&pre_login);
    fixture::assert_process_policy_is(&pre_login, "before sign-in");

    let user_scoped = sign_in_as(&pre_login, "user-42").await;
    assert_eq!(
        user_scoped.privacy.mode,
        crate::config::PrivacyMode::LocalOnly
    );
    assert!(
        user_scoped.autonomy.enabled,
        "the fixture saves autonomy on for the user"
    );
    fixture::assert_process_policy_is(&user_scoped, "after sign-in");

    clear_session(&DispatchCtx::process_default(), &user_scoped)
        .await
        .unwrap();
    fixture::assert_process_policy_is(&pre_login, "after sign-out");
}

#[tokio::test]
async fn signing_in_moves_the_approval_gate_to_the_users_workspace() {
    use crate::credentials::test_support as fixture;
    let _inference = crate::inference::inference_test_guard_async().await;
    let _env_guard = crate::config::TEST_ENV_LOCK.lock().await;
    let _policy = fixture::ProcessPolicyReset::new();
    let tmp = TempDir::new().unwrap();
    let _home = EnvVarGuard::set("HOME", tmp.path());
    let _env = EnvVarGuard::unset_many(&["OPENHUMAN_STORAGE_URL", "OPENHUMAN_WORKSPACE"]);
    fixture::seed_plain_profile_configs(tmp.path(), &["user-42"]);
    let pre_login = crate::config::load_config_with_timeout().await.unwrap();
    let gate = fixture::ApprovalGateOn::new(&pre_login);

    let user_scoped = sign_in_as(&pre_login, "user-42").await;

    assert_ne!(user_scoped.workspace_dir, pre_login.workspace_dir);
    assert_eq!(
        gate.gate.config_snapshot().workspace_dir,
        user_scoped.workspace_dir
    );
}
