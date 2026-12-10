use std::sync::Arc;

use super::*;
use crate::core::runtime::{ContextOverlay, CoreContext, DomainSet};
use crate::threads::store::CreateConversationThread;
use crate::tools::toolpacks::ToolGroups;

async fn profile_ctx(tmp: &tempfile::TempDir, profile: &str) -> DispatchCtx {
    let mut config = crate::config::Config {
        workspace_dir: tmp.path().join("workspace"),
        action_dir: tmp.path().join("workspace"),
        config_path: tmp.path().join("config.toml"),
        ..crate::config::Config::default()
    };
    config.secrets.encrypt = false;
    std::fs::create_dir_all(&config.workspace_dir).unwrap();
    let root = CoreContext::for_test(DomainSet::full(), None);
    let ctx: Arc<CoreContext> = root.derive_with(
        ContextOverlay::new(config, DomainSet::full(), ToolGroups::advertised()).profile(profile),
    );
    DispatchCtx::new(ctx)
}

#[tokio::test]
async fn a_profile_records_reasoning_effort_only_for_its_own_threads() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = profile_ctx(&tmp, "effort-profile").await;
    let workspace_dir = ctx.load_config().await.unwrap().workspace_dir;
    crate::threads::store::blocking::ensure_thread(
        ctx.clone(),
        workspace_dir,
        CreateConversationThread {
            id: "known-thread".to_string(),
            title: "Known".to_string(),
            created_at: "2026-12-01T00:00:00Z".to_string(),
            parent_thread_id: None,
            labels: None,
            personality_id: None,
            working_dir: None,
        },
    )
    .await
    .unwrap();

    assert!(apply_thread_effort(&ctx, "unknown-thread", Some("high"))
        .await
        .is_err());
    assert_eq!(
        crate::agent::tinyagents::thread_reasoning::thread_effort(&ctx, "unknown-thread"),
        None
    );

    apply_thread_effort(&ctx, "known-thread", Some("high"))
        .await
        .unwrap();
    assert!(
        crate::agent::tinyagents::thread_reasoning::thread_effort(&ctx, "known-thread").is_some()
    );
}

#[tokio::test]
async fn no_effort_requested_needs_no_thread() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = profile_ctx(&tmp, "effort-profile-none").await;
    apply_thread_effort(&ctx, "unknown-thread", None)
        .await
        .unwrap();
}
