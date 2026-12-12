use super::*;
use crate::agent::tinyagents::middleware::approval::ApprovalSecurityMiddleware;

// ── ApprovalSecurityMiddleware ──────────────────────────────────────────

#[tokio::test]
async fn approval_external_effect_resolution_walks_the_tool_sets() {
    let tools: Arc<Vec<Box<dyn Tool>>> = Arc::new(vec![
        Box::new(FakeTool {
            name: "send_email",
            cap: None,
            external: true,
            permission: tinytools::PermissionLevel::ReadOnly,
        }),
        Box::new(FakeTool {
            name: "read_file",
            cap: None,
            external: false,
            permission: tinytools::PermissionLevel::ReadOnly,
        }),
    ]);
    let mw = ApprovalSecurityMiddleware::new(vec![tools]);
    let dispatch = crate::core::runtime::DispatchCtx::ambient();
    assert!(
        mw.requires_approval(&dispatch, "send_email", &json!({}))
            .await
    );
    assert!(
        !mw.requires_approval(&dispatch, "read_file", &json!({}))
            .await
    );
    // Unknown tool: nothing to gate.
    assert!(!mw.requires_approval(&dispatch, "missing", &json!({})).await);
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
            permission: tinytools::PermissionLevel::ReadOnly,
        }),
    ]);
    let middleware = ApprovalSecurityMiddleware::new(vec![tools]);
    assert!(
        crate::core::runtime::CoreContext::scope_with_turn_origin(
            crate::core::runtime::CoreContext::for_test(
                crate::core::runtime::DomainSet::full(),
                None
            ),
            Some(
                crate::core::runtime::turn_origin::AgentTurnOrigin::TrustedAutomation {
                    job_id: "flow-1".into(),
                    source: crate::core::runtime::turn_origin::TrustedAutomationSource::Workflow {
                        require_approval: true,
                    },
                }
            ),
            middleware.requires_approval(
                &crate::core::runtime::DispatchCtx::ambient_turn(),
                "desktop_goal",
                &json!({})
            ),
        )
        .await,
        "a flow that requires approval parks even with desktop approvals off"
    );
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

#[tokio::test]
async fn a_strict_origin_routes_acting_calls_through_approval() {
    use crate::core::runtime::turn_origin::{AgentTurnOrigin, TrustedAutomationSource};
    use crate::core::runtime::{CoreContext, DispatchCtx, DomainSet};

    let tools: Arc<Vec<Box<dyn Tool>>> = Arc::new(vec![
        Box::new(FakeTool {
            name: "write_file",
            cap: None,
            external: false,
            permission: tinytools::PermissionLevel::Write,
        }),
        Box::new(FakeTool {
            name: "read_file",
            cap: None,
            external: false,
            permission: tinytools::PermissionLevel::ReadOnly,
        }),
    ]);
    let mw = ApprovalSecurityMiddleware::new(vec![tools]);
    let ask = |origin: AgentTurnOrigin, name: &'static str| {
        let mw = &mw;
        async move {
            CoreContext::scope_with_turn_origin(
                CoreContext::for_test(DomainSet::full(), None),
                Some(origin),
                async {
                    mw.requires_approval(&DispatchCtx::ambient_turn(), name, &json!({}))
                        .await
                },
            )
            .await
        }
    };
    let workflow = |require_approval| AgentTurnOrigin::TrustedAutomation {
        job_id: "flow-1".into(),
        source: TrustedAutomationSource::Workflow { require_approval },
    };

    assert!(ask(workflow(true), "write_file").await);
    assert!(!ask(workflow(true), "read_file").await);
    assert!(!ask(workflow(false), "write_file").await);
    assert!(!ask(AgentTurnOrigin::Cli, "write_file").await);
}
