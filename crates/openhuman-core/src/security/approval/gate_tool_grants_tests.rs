use super::*;
use crate::config::Config;
use crate::security::approval::engine_stub::StubEngine;
use crate::security::approval::gate::{ApprovalChatContext, ApprovalTurnContext};
use crate::security::approval::types::GateOutcome;
use std::sync::Arc;

fn gate() -> (ApprovalGate, Arc<StubEngine>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let config = Config {
        workspace_dir: dir.path().to_path_buf(),
        ..Config::default()
    };
    let stub = StubEngine::new();
    let gate = ApprovalGate::with_engine(
        config,
        format!("session-{}", uuid::Uuid::new_v4()),
        None,
        stub.clone(),
    );
    (gate, stub, dir)
}

fn tools(names: &[&str]) -> Vec<String> {
    names.iter().map(|name| (*name).to_owned()).collect()
}

fn granted(gate: &ApprovalGate, ctx: &DispatchCtx) -> Vec<String> {
    let mut granted: Vec<String> = gate
        .list_tool_trust(ctx)
        .unwrap()
        .into_iter()
        .map(|entry| entry.tool)
        .collect();
    granted.sort();
    granted
}

async fn call(gate: &ApprovalGate, tool: &str) -> GateOutcome {
    let chat = ApprovalChatContext {
        thread_id: "t-test".into(),
        client_id: "c-test".into(),
        request_id: None,
    };
    gate.intercept(
        &ApprovalTurnContext::chat(chat),
        tool,
        "noop",
        serde_json::json!({}),
    )
    .await
}

#[tokio::test]
async fn a_revoked_tool_is_no_longer_approved_without_a_prompt() {
    let (gate, _stub, _dir) = gate();
    let ctx = DispatchCtx::process_default();
    let tool = "openhuman_test_revoked_tool";
    gate.grant_tools(&ctx, &tools(&[tool]));
    assert!(matches!(call(&gate, tool).await, GateOutcome::Allow));

    gate.revoke_tool_grants_by_name(&ctx, &tools(&[tool]))
        .unwrap();

    assert!(!granted(&gate, &ctx).iter().any(|granted| granted == tool));
    assert!(!matches!(call(&gate, tool).await, GateOutcome::Allow));
}

#[tokio::test]
async fn revoking_by_name_keeps_the_other_grants_and_allows_a_regrant() {
    let (gate, _stub, _dir) = gate();
    let ctx = DispatchCtx::process_default();
    gate.grant_tools(&ctx, &tools(&["tool_a", "tool_b", "tool_c"]));

    gate.revoke_tool_grants_by_name(&ctx, &tools(&["tool_a", "tool_c", "tool_absent"]))
        .unwrap();
    assert_eq!(granted(&gate, &ctx), ["tool_b"]);

    gate.grant_tools(&ctx, &tools(&["tool_a"]));
    assert_eq!(granted(&gate, &ctx), ["tool_a", "tool_b"]);
    assert!(matches!(call(&gate, "tool_a").await, GateOutcome::Allow));
}

#[tokio::test]
async fn an_engine_that_cannot_answer_fails_the_revocation() {
    let (gate, stub, _dir) = gate();
    let ctx = DispatchCtx::process_default();
    gate.grant_tools(&ctx, &tools(&["tool_a"]));
    stub.refuse_checks(true);

    assert!(gate
        .revoke_tool_grants_by_name(&ctx, &tools(&["tool_a"]))
        .is_err());

    stub.refuse_checks(false);
    assert_eq!(granted(&gate, &ctx), ["tool_a"]);
}

/// Runs against the staged TinySecurity module (`OPENHUMAN_TEST_MODULES_STAGED=1`).
#[cfg(feature = "security-module")]
#[tokio::test(flavor = "multi_thread")]
async fn the_module_revokes_and_regrants_a_tool_by_name() {
    let Some(config) = crate::modules::security::test_host::boot() else {
        assert_ne!(
            std::env::var("OPENHUMAN_TEST_MODULES_STAGED").as_deref(),
            Ok("1"),
            "the staged TinySecurity module did not start"
        );
        eprintln!("skipped: no staged TinySecurity module");
        return;
    };
    let gate = ApprovalGate::for_test_host(config);
    let ctx = DispatchCtx::process_default();
    let tool = format!("openhuman_test_grant_{}", uuid::Uuid::new_v4().simple());
    let kept = format!("{tool}_kept");
    let has = |name: &str| granted(&gate, &ctx).iter().any(|granted| granted == name);

    gate.grant_tools(&ctx, &[tool.clone(), kept.clone()]);
    assert!(has(&tool) && has(&kept));

    gate.revoke_tool_grants_by_name(&ctx, std::slice::from_ref(&tool))
        .unwrap();
    assert!(!has(&tool) && has(&kept));

    gate.grant_tools(&ctx, std::slice::from_ref(&tool));
    assert!(has(&tool));

    gate.revoke_tool_grants_by_name(&ctx, &[tool, kept])
        .unwrap();
}
