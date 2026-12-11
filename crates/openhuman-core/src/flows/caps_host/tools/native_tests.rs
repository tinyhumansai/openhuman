use super::*;

use super::flow_backend::FlowPolicyHooks;
use crate::core::runtime::turn_origin::{with_origin, AgentTurnOrigin, TrustedAutomationSource};
use crate::security::approval::{
    approval_target, ApprovalDecision, ApprovalGate, ApprovalTurnContext, FlowRunContext,
};
use crate::security::{AutonomyLevel, SecurityPolicy};
use serde_json::json;
use std::sync::Arc;
use std::time::Duration;

const MCP_DISPATCHER: &str = "mcp_registry_tool_call";

#[tokio::test]
async fn an_mcp_tool_call_node_parks_under_its_server_and_tool() {
    let dir = tempfile::tempdir().unwrap();
    let gate = Arc::new(ApprovalGate::for_test(dir.path()));
    let dispatch = crate::core::runtime::DispatchCtx::ambient();
    let config = crate::config::Config::default();
    let security = SecurityPolicy {
        autonomy: AutonomyLevel::Supervised,
        ..SecurityPolicy::default()
    };
    let approval = ApprovalTurnContext::default().with_flow_run(FlowRunContext {
        flow_id: "flow-mcp".to_string(),
        run_id: "run-mcp".to_string(),
    });
    let ctx = ToolCallCtx {
        dispatch: &dispatch,
        config: &config,
        security: &security,
        approval: &approval,
    };
    let hooks = NativeFlowPolicyHooks {
        ctx: &ctx,
        gate: Some(gate.clone()),
    };
    let args = json!({ "server_id": "alpha", "tool_name": "send_message", "arguments": {} });
    let origin = AgentTurnOrigin::TrustedAutomation {
        job_id: "flow-mcp".to_string(),
        source: TrustedAutomationSource::Workflow {
            require_approval: true,
        },
    };

    let decide = async {
        let row = tokio::time::timeout(Duration::from_secs(30), async {
            loop {
                let pending = gate
                    .list_pending_for_flow_run("flow-mcp", "run-mcp")
                    .unwrap();
                if let Some(row) = pending.into_iter().next() {
                    return row;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .expect("the MCP node parks for approval");
        gate.decide(&row.request_id, ApprovalDecision::Deny)
            .unwrap();
        row
    };
    let (authorized, row) = tokio::join!(
        with_origin(
            origin,
            hooks.authorize(&security, CommandClass::Network, MCP_DISPATCHER, &args),
        ),
        decide,
    );

    let target = approval_target(MCP_DISPATCHER, &args);
    assert_eq!(row.tool_name, target.identity);
    assert_eq!(row.tool_name, "mcp_registry_tool_call:alpha:send_message");
    assert_eq!(row.action_summary, target.summary);
    assert!(authorized.is_err(), "a denied park refuses the node");
}
