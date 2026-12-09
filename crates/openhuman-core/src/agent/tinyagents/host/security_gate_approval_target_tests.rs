use super::*;

const MCP_DISPATCHER: &str = "mcp_registry_tool_call";

fn approval_gate_allowing(dir: &std::path::Path, auto_approve: &[&str]) -> ApprovalGate {
    let mut config = crate::config::Config {
        workspace_dir: dir.to_path_buf(),
        ..crate::config::Config::default()
    };
    config.autonomy.auto_approve = auto_approve.iter().map(|name| name.to_string()).collect();
    ApprovalGate::with_engine(
        config,
        format!("session-{}", uuid::Uuid::new_v4()),
        None,
        crate::security::approval::engine_stub::StubEngine::new(),
    )
}

fn chat_gate(thread: &str) -> OpenHumanSecurityGate {
    gate(AutonomyLevel::Supervised).with_approval(ApprovalTurnContext::chat(
        crate::security::approval::ApprovalChatContext {
            thread_id: thread.to_string(),
            client_id: format!("client-{thread}"),
            request_id: None,
        },
    ))
}

fn mcp_call(server: &str, tool: &str, call_id: &str) -> ToolCallRequest {
    req(
        MCP_DISPATCHER,
        json!({ "server_id": server, "tool_name": tool, "arguments": {} }),
    )
    .with_call_id(call_id)
}

async fn park_in_chat(
    approval: Arc<ApprovalGate>,
    thread: &'static str,
    call: ToolCallRequest,
) -> GateDecision {
    let origin = crate::core::runtime::turn_origin::AgentTurnOrigin::WebChat {
        thread_id: thread.to_string(),
        client_id: format!("client-{thread}"),
        request_id: None,
    };
    crate::core::runtime::turn_origin::with_origin(origin, async move {
        chat_gate(thread)
            .park_for_approval_on(&approval, &call)
            .await
    })
    .await
}

async fn parked_row(
    approval: &ApprovalGate,
    thread: &str,
) -> crate::security::approval::PendingApproval {
    for _ in 0..2_000 {
        if let Some(request_id) = approval.pending_for_thread(thread) {
            return approval
                .list_pending()
                .unwrap()
                .into_iter()
                .find(|pending| pending.request_id == request_id)
                .expect("the parked approval is persisted");
        }
        tokio::task::yield_now().await;
    }
    panic!("no approval parked for thread {thread}");
}

#[tokio::test]
async fn a_dispatched_mcp_call_parks_under_its_server_and_tool_with_its_call_id() {
    let dir = tempfile::tempdir().unwrap();
    let approval = Arc::new(approval_gate_allowing(dir.path(), &[]));
    let task = tokio::spawn(park_in_chat(
        approval.clone(),
        "t-mcp-row",
        mcp_call("alpha", "send_message", "call-7"),
    ));

    let row = parked_row(&approval, "t-mcp-row").await;
    assert_eq!(row.tool_name, "mcp_registry_tool_call:alpha:send_message");
    assert!(row.action_summary.contains("server=alpha"));
    assert!(row.action_summary.contains("tool=send_message"));
    assert_eq!(row.tool_call_id.as_deref(), Some("call-7"));

    approval
        .decide(
            &row.request_id,
            crate::security::approval::ApprovalDecision::ApproveOnce,
        )
        .unwrap();
    assert!(matches!(
        task.await.unwrap(),
        GateDecision::Prompted { approved: true }
    ));
}

#[tokio::test]
async fn a_stored_grant_for_one_mcp_tool_does_not_cover_another_server_or_tool() {
    let dir = tempfile::tempdir().unwrap();
    let approval = Arc::new(approval_gate_allowing(
        dir.path(),
        &[MCP_DISPATCHER, "mcp_registry_tool_call:alpha:send_message"],
    ));

    for (thread, server, tool) in [
        ("t-mcp-other-server", "beta", "send_message"),
        ("t-mcp-other-tool", "alpha", "delete_message"),
    ] {
        let task = tokio::spawn(park_in_chat(
            approval.clone(),
            thread,
            mcp_call(server, tool, "call-other"),
        ));
        let row = parked_row(&approval, thread).await;
        assert_eq!(
            row.tool_name,
            format!("mcp_registry_tool_call:{server}:{tool}")
        );
        approval
            .decide(
                &row.request_id,
                crate::security::approval::ApprovalDecision::Deny,
            )
            .unwrap();
        assert!(matches!(task.await.unwrap(), GateDecision::Deny { .. }));
    }

    let granted = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        park_in_chat(
            approval.clone(),
            "t-mcp-granted",
            mcp_call("alpha", "send_message", "call-granted"),
        ),
    )
    .await
    .expect("the granted server and tool does not wait for a decision");
    assert!(matches!(granted, GateDecision::Prompted { approved: true }));
}

#[tokio::test]
async fn a_saved_placeholder_identity_never_allows_an_unreadable_call() {
    let dir = tempfile::tempdir().unwrap();
    let approval = Arc::new(approval_gate_allowing(
        dir.path(),
        &["mcp_registry_tool_call:<invalid-target>"],
    ));
    let call = req(MCP_DISPATCHER, json!({ "arguments": {} })).with_call_id("call-unreadable");
    let task = tokio::spawn(park_in_chat(approval.clone(), "t-mcp-unreadable", call));

    let row = parked_row(&approval, "t-mcp-unreadable").await;
    assert_eq!(row.tool_name, "mcp_registry_tool_call:<invalid-target>");
    approval
        .decide(
            &row.request_id,
            crate::security::approval::ApprovalDecision::Deny,
        )
        .unwrap();
    assert!(matches!(task.await.unwrap(), GateDecision::Deny { .. }));
}
