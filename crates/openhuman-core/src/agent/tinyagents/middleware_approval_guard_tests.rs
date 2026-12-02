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

#[test]
fn approval_identity_scopes_composio_dispatcher_grants_to_one_action() {
    assert_eq!(
        approval_tool_name(
            "composio_execute",
            &json!({ "tool": "  GMAIL_SEND_EMAIL  " })
        ),
        "composio_execute:GMAIL_SEND_EMAIL"
    );
    assert_eq!(
        approval_tool_name("composio_execute", &json!({ "tool": "GMAIL_DELETE_EMAIL" })),
        "composio_execute:GMAIL_DELETE_EMAIL"
    );
    assert_eq!(
        approval_tool_name("composio_execute", &json!({})),
        "composio_execute:<invalid-action>"
    );
    assert_eq!(
        approval_tool_name("send_email", &json!({ "tool": "ignored" })),
        "send_email"
    );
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
