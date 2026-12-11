use super::*;
use crate::config::test_env::EnvVarGuard;
use crate::config::{default_root_openhuman_dir, user_openhuman_dir};
use crate::core::runtime::DispatchCtx;
use serde_json::json;
use tempfile::TempDir;

#[tokio::test]
async fn set_credential_refuses_a_user_id_that_is_not_one_path_segment() {
    let _env_guard = crate::config::TEST_ENV_LOCK.lock().await;
    let tmp = TempDir::new().unwrap();
    std::fs::create_dir_all(tmp.path().join("workspace")).unwrap();
    let _home = EnvVarGuard::set("HOME", tmp.path());
    crate::credentials::test_support::seed_plain_profile_configs(tmp.path(), &["alice"]);
    let config = test_config(&tmp);
    let exp = (chrono::Utc::now() + chrono::Duration::hours(1)).timestamp();
    store_session(
        &DispatchCtx::process_default(),
        &config,
        &jwt_with_payload(json!({ "sub": "alice", "exp": exp })),
        None,
        None,
    )
    .await
    .unwrap();
    let alice_config = crate::config::load_config_with_timeout().await.unwrap();
    let root = default_root_openhuman_dir().unwrap();
    let outside = tmp.path().join("outside").display().to_string();

    for id in ["x/../alice", outside.as_str(), ".."] {
        let attempts = [
            (
                jwt_with_payload(json!({ "sub": id, "exp": exp })),
                None,
                None,
            ),
            (
                jwt_with_payload(json!({ "exp": exp })),
                Some(id.to_string()),
                None,
            ),
            (
                jwt_with_payload(json!({ "exp": exp })),
                None,
                Some(json!({ "id": id })),
            ),
        ];
        for (token, user_id, user) in attempts {
            let err = store_session(
                &DispatchCtx::process_default(),
                &alice_config,
                &token,
                user_id,
                user,
            )
            .await
            .unwrap_err();
            assert!(err.contains("userId invalid"), "{id:?}: {err}");
            assert_eq!(
                crate::config::read_active_user_id(&root).as_deref(),
                Some("alice")
            );
            assert_eq!(
                auth_get_state(&alice_config)
                    .await
                    .unwrap()
                    .value
                    .user_id
                    .as_deref(),
                Some("alice"),
                "{id:?} must leave the stored session alone"
            );
        }
    }
    assert!(!user_openhuman_dir(&root, "x").exists());
    assert!(!tmp.path().join("outside").exists());
}
