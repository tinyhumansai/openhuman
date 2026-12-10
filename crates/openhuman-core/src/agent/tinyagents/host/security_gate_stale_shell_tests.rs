//! A shell call answered against a live policy that no longer decides like the
//! session's own.

use super::*;

fn gated_policy(enabled: bool) -> Arc<SecurityPolicy> {
    let mut policy = SecurityPolicy {
        enabled,
        autonomy: AutonomyLevel::Supervised,
        ..SecurityPolicy::default()
    };
    policy.command_gateway = Some(Arc::new(ScriptedCommandGateway::default()));
    Arc::new(policy)
}

async fn shell_decision_with_live(live: Arc<SecurityPolicy>) -> GateDecision {
    let workspace = live.workspace_dir.clone();
    let _live = crate::security::live_policy::install_scoped(live, workspace.clone(), workspace);
    OpenHumanSecurityGate::new(gated_policy(true), registry())
        .authorize_tool(&req(SHELL_TOOL, json!({ "command": "touch x" })))
        .await
        .expect("authorization")
}

#[tokio::test]
async fn shell_is_refused_when_the_live_policy_no_longer_decides_like_the_session() {
    let decision = shell_decision_with_live(gated_policy(false)).await;
    assert!(!decision.is_allowed(), "{decision:?}");
    assert!(
        decision
            .denial_reason()
            .is_some_and(|reason| reason.contains("settings changed during this conversation")),
        "{decision:?}"
    );
}

#[tokio::test]
async fn shell_is_answered_when_the_live_policy_decides_like_the_session() {
    let decision = shell_decision_with_live(gated_policy(true)).await;
    assert_eq!(decision, GateDecision::Allow);
}
