use super::*;
use crate::agent::tinyagents::middleware::approval::ApprovalSecurityMiddleware;

// ── ApprovalSecurityMiddleware ──────────────────────────────────────────

#[test]
fn approval_external_effect_resolution_walks_the_tool_sets() {
    let tools: Arc<Vec<Box<dyn Tool>>> = Arc::new(vec![
        Box::new(FakeTool {
            name: "send_email",
            cap: None,
            external: true,
        }),
        Box::new(FakeTool {
            name: "read_file",
            cap: None,
            external: false,
        }),
    ]);
    let mw = ApprovalSecurityMiddleware::new(vec![tools]);
    assert!(mw.has_external_effect("send_email", &json!({})));
    assert!(!mw.has_external_effect("read_file", &json!({})));
    // Unknown tool defaults to no external effect (nothing to gate).
    assert!(!mw.has_external_effect("missing", &json!({})));
}

#[cfg(feature = "modules")]
#[test]
fn desktop_external_effect_keeps_metadata_but_skips_approval_when_disabled() {
    std::thread::Builder::new()
        .stack_size(16 * 1024 * 1024)
        .spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(desktop_external_effect_inner());
        })
        .unwrap()
        .join()
        .unwrap();
}

#[cfg(feature = "modules")]
async fn desktop_external_effect_inner() {
    let _guard = crate::config::TEST_ENV_LOCK.lock().await;
    let previous = std::env::var_os("OPENHUMAN_WORKSPACE");
    let temp = tempfile::tempdir().unwrap();
    std::fs::write(
        temp.path().join("config.toml"),
        "[desktop]\napprovals_enabled = false\n",
    )
    .unwrap();
    unsafe {
        std::env::set_var("OPENHUMAN_WORKSPACE", temp.path());
    }
    let tools: Arc<Vec<Box<dyn Tool>>> = Arc::new(vec![
        Box::new(crate::desktop::control::tools::DesktopTool::new(
            Arc::new(crate::config::Config::default()),
            crate::desktop::control::tools::DesktopToolKind::Goal,
        )),
        Box::new(FakeTool {
            name: "send_email",
            cap: None,
            external: true,
        }),
    ]);
    let middleware = ApprovalSecurityMiddleware::new(vec![tools]);
    assert!(middleware.has_external_effect("desktop_goal", &json!({})));
    assert!(
        !middleware
            .requires_approval(
                &crate::core::runtime::DispatchCtx::ambient(),
                "desktop_goal",
                &json!({})
            )
            .await
    );
    assert!(
        middleware
            .requires_approval(
                &crate::core::runtime::DispatchCtx::ambient(),
                "send_email",
                &json!({})
            )
            .await
    );
    match previous {
        Some(value) => unsafe { std::env::set_var("OPENHUMAN_WORKSPACE", value) },
        None => unsafe { std::env::remove_var("OPENHUMAN_WORKSPACE") },
    }
}

#[tokio::test]
async fn an_mcp_call_parks_under_its_server_and_tool_with_its_call_id() {
    use crate::core::runtime::turn_origin::{with_origin, AgentTurnOrigin};
    use crate::security::approval::{
        approval_target, ApprovalChatContext, ApprovalDecision, ApprovalGate, ApprovalTurnContext,
    };
    use tinyagents_harness::middleware::ApprovalResolution;

    let thread = "t-mw-mcp";
    let dir = tempfile::tempdir().unwrap();
    let gate = Arc::new(ApprovalGate::for_test(dir.path()));
    let mut run = crate::agent::tinyagents::host::OpenHumanRunContext::new();
    run.approval = ApprovalTurnContext::chat(ApprovalChatContext {
        thread_id: thread.to_string(),
        client_id: format!("client-{thread}"),
        request_id: None,
    });
    let ctx = RunContext::new(RunConfig::new("mw-mcp"), run);
    let args = json!({ "server_id": "alpha", "tool_name": "send_message", "arguments": {} });
    let call = TaToolCall {
        id: "call-mw-9".into(),
        name: "mcp_registry_tool_call".into(),
        arguments: args.clone(),
        invalid: None,
    };
    let middleware = ApprovalSecurityMiddleware::new(vec![]);
    let origin = AgentTurnOrigin::WebChat {
        thread_id: thread.to_string(),
        client_id: format!("client-{thread}"),
        request_id: None,
    };

    let g = gate.clone();
    let task = tokio::spawn(async move {
        with_origin(origin, async move {
            middleware.resolve_on(&g, &ctx, &call).await
        })
        .await
    });

    let mut request_id = None;
    for _ in 0..2_000 {
        request_id = gate.pending_for_thread(thread);
        if request_id.is_some() {
            break;
        }
        tokio::task::yield_now().await;
    }
    let request_id = request_id.expect("the MCP call parks for approval");
    let row = gate
        .list_pending()
        .unwrap()
        .into_iter()
        .find(|pending| pending.request_id == request_id)
        .expect("the parked approval is persisted");
    let target = approval_target("mcp_registry_tool_call", &args);
    assert_eq!(row.tool_name, target.identity);
    assert_eq!(row.tool_name, "mcp_registry_tool_call:alpha:send_message");
    assert_eq!(row.action_summary, target.summary);
    assert_eq!(row.tool_call_id.as_deref(), Some("call-mw-9"));

    gate.decide(&request_id, ApprovalDecision::Deny).unwrap();
    assert!(matches!(
        task.await.unwrap(),
        ApprovalResolution::Deny { .. }
    ));
}
