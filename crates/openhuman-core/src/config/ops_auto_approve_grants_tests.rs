use super::*;
use crate::core::runtime::DispatchCtx;

fn auto_approve_patch(tools: &[&str]) -> AutonomySettingsPatch {
    AutonomySettingsPatch {
        auto_approve: Some(tools.iter().map(|tool| (*tool).to_owned()).collect()),
        ..Default::default()
    }
}

fn granted_tools(gate: &crate::security::approval::ApprovalGate, ctx: &DispatchCtx) -> Vec<String> {
    let mut tools: Vec<String> = gate
        .list_tool_trust(ctx)
        .expect("list grants")
        .into_iter()
        .map(|entry| entry.tool)
        .collect();
    tools.sort();
    tools
}

#[tokio::test]
async fn removing_a_tool_from_auto_approve_revokes_its_grant() {
    let _g = ENV_LOCK.lock().await;
    let tmp = tempdir().unwrap();
    let mut cfg = tmp_config(&tmp);
    let gate = std::sync::Arc::new(crate::security::approval::ApprovalGate::for_test(
        tmp.path(),
    ));
    let ctx = DispatchCtx::process_default();

    apply_autonomy_settings(&mut cfg, auto_approve_patch(&["shell", "curl"]))
        .await
        .expect("list both");
    gate.grant_tools(&ctx, &["shell".to_owned(), "curl".to_owned()]);
    assert_eq!(granted_tools(&gate, &ctx), ["curl", "shell"]);

    agent::apply_autonomy_with_tool_grants(
        Some(gate.clone()),
        &ctx,
        &mut cfg,
        auto_approve_patch(&["curl"]),
    )
    .await
    .expect("remove shell");

    assert_eq!(cfg.autonomy.auto_approve, vec!["curl"]);
    assert_eq!(granted_tools(&gate, &ctx), ["curl"]);
}

#[tokio::test]
async fn a_tool_added_back_to_auto_approve_is_granted_again() {
    let _g = ENV_LOCK.lock().await;
    let tmp = tempdir().unwrap();
    let mut cfg = tmp_config(&tmp);
    let gate = std::sync::Arc::new(crate::security::approval::ApprovalGate::for_test(
        tmp.path(),
    ));
    let ctx = DispatchCtx::process_default();

    for tools in [&["shell"][..], &[], &["shell"]] {
        agent::apply_autonomy_with_tool_grants(
            Some(gate.clone()),
            &ctx,
            &mut cfg,
            auto_approve_patch(tools),
        )
        .await
        .expect("apply");
    }

    assert_eq!(cfg.autonomy.auto_approve, vec!["shell"]);
    assert_eq!(granted_tools(&gate, &ctx), ["shell"]);
}

#[tokio::test]
async fn a_failed_revocation_leaves_the_auto_approve_list_unchanged() {
    let _g = ENV_LOCK.lock().await;
    let tmp = tempdir().unwrap();
    let mut cfg = tmp_config(&tmp);
    let stub = crate::security::approval::engine_stub::StubEngine::new();
    let gate = std::sync::Arc::new(crate::security::approval::ApprovalGate::with_engine(
        Config {
            workspace_dir: tmp.path().to_path_buf(),
            ..Config::default()
        },
        format!("session-{}", uuid::Uuid::new_v4()),
        None,
        stub.clone(),
    ));
    let ctx = DispatchCtx::process_default();
    agent::apply_autonomy_with_tool_grants(
        Some(gate.clone()),
        &ctx,
        &mut cfg,
        auto_approve_patch(&["shell"]),
    )
    .await
    .expect("add");
    stub.refuse_checks(true);

    let result = agent::apply_autonomy_with_tool_grants(
        Some(gate.clone()),
        &ctx,
        &mut cfg,
        auto_approve_patch(&[]),
    )
    .await;

    assert!(result.is_err());
    assert_eq!(cfg.autonomy.auto_approve, vec!["shell"]);
    let on_disk = tokio::fs::read_to_string(&cfg.config_path).await.unwrap();
    assert!(on_disk.contains("shell"), "saved list changed:\n{on_disk}");
    stub.refuse_checks(false);
    assert_eq!(granted_tools(&gate, &ctx), ["shell"]);
}

#[tokio::test]
async fn auto_approve_edits_save_without_an_installed_gate() {
    let _g = ENV_LOCK.lock().await;
    let tmp = tempdir().unwrap();
    let mut cfg = tmp_config(&tmp);
    let ctx = DispatchCtx::process_default();

    for tools in [&["shell"][..], &[]] {
        agent::apply_autonomy_with_tool_grants(None, &ctx, &mut cfg, auto_approve_patch(tools))
            .await
            .expect("apply");
        let on_disk = tokio::fs::read_to_string(&cfg.config_path).await.unwrap();
        let saved: crate::config::Config = toml::from_str(&on_disk).expect("parse saved TOML");
        assert_eq!(saved.autonomy.auto_approve, tools);
    }
}

#[tokio::test]
async fn a_rejected_patch_keeps_the_grant_of_a_tool_it_would_remove() {
    let _g = ENV_LOCK.lock().await;
    let tmp = tempdir().unwrap();
    let mut cfg = tmp_config(&tmp);
    let gate = std::sync::Arc::new(crate::security::approval::ApprovalGate::for_test(
        tmp.path(),
    ));
    let ctx = DispatchCtx::process_default();
    agent::apply_autonomy_with_tool_grants(
        Some(gate.clone()),
        &ctx,
        &mut cfg,
        auto_approve_patch(&["shell"]),
    )
    .await
    .expect("add");
    assert_eq!(granted_tools(&gate, &ctx), ["shell"]);

    let result = agent::apply_autonomy_with_tool_grants(
        Some(gate.clone()),
        &ctx,
        &mut cfg,
        AutonomySettingsPatch {
            max_actions_per_hour: Some(0),
            ..auto_approve_patch(&[])
        },
    )
    .await;

    assert!(result.is_err());
    assert_eq!(cfg.autonomy.auto_approve, vec!["shell"]);
    assert_eq!(granted_tools(&gate, &ctx), ["shell"]);
}

#[tokio::test]
async fn a_dropped_settings_request_still_finishes_its_edit() {
    let _g = ENV_LOCK.lock().await;
    let tmp = tempdir().unwrap();
    unsafe {
        std::env::set_var("OPENHUMAN_WORKSPACE", tmp.path());
    }
    let ctx = DispatchCtx::process_default();

    // Poll the request once, then drop it, as a disconnecting client would.
    let patch = AutonomySettingsPatch {
        max_actions_per_hour: Some(500),
        ..Default::default()
    };
    let _ = tokio::time::timeout(
        std::time::Duration::ZERO,
        load_and_apply_autonomy_settings(&ctx, patch),
    )
    .await;

    // The next edit waits for the dropped one, which still lands.
    load_and_apply_autonomy_settings(&ctx, AutonomySettingsPatch::default())
        .await
        .expect("second edit");
    let reloaded = load_config_with_timeout().await.expect("reload");
    assert_eq!(reloaded.autonomy.max_actions_per_hour, 500);

    unsafe {
        std::env::remove_var("OPENHUMAN_WORKSPACE");
    }
}
