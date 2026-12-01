use super::*;

fn tool(name: &str) -> ModuleTool {
    ModuleTool::web3(
        tinywallet_bus::tools::find_web3_tool_declaration(name)
            .expect("a shipped web3 declaration"),
    )
}

#[test]
fn web3_execute_tools_are_external_effects_that_need_write_permission() {
    for name in [
        "web3_swap_execute",
        "web3_bridge_execute",
        "web3_dapp_execute",
    ] {
        let tool = tool(name);
        assert!(
            tool.external_effect_with_args(&serde_json::json!({"quoteId": "q", "confirmed": true})),
            "{name} broadcasts a transaction and must reach the approval gate"
        );
        assert_eq!(
            tool.permission_level_with_args(&serde_json::json!({})),
            PermissionLevel::Write,
            "{name}"
        );
    }
}

#[test]
fn web3_quote_and_route_tools_stay_read_only() {
    for name in [
        "web3_swap_quote",
        "web3_swap_routes",
        "web3_bridge_quote",
        "web3_dapp_call",
    ] {
        let tool = tool(name);
        assert!(
            !tool.external_effect_with_args(&serde_json::json!({})),
            "{name}"
        );
        assert_eq!(tool.permission_level(), PermissionLevel::ReadOnly, "{name}");
    }
}

fn external_channel() -> crate::core::runtime::turn_origin::AgentTurnOrigin {
    crate::core::runtime::turn_origin::AgentTurnOrigin::ExternalChannel {
        channel: "telegram".into(),
        sender: Some("u".into()),
        sender_name: None,
        reply_target: "r".into(),
        message_id: "m".into(),
        history_key: None,
        channel_session: None,
    }
}

fn automation(
    source: crate::core::runtime::turn_origin::TrustedAutomationSource,
) -> crate::core::runtime::turn_origin::AgentTurnOrigin {
    crate::core::runtime::turn_origin::AgentTurnOrigin::TrustedAutomation {
        job_id: "job".into(),
        source,
    }
}

#[tokio::test]
async fn web3_execute_tools_refuse_channel_and_automation_turns_before_touching_the_wallet() {
    use crate::core::runtime::turn_origin::{with_origin, TrustedAutomationSource};
    for name in [
        "web3_swap_execute",
        "web3_bridge_execute",
        "web3_dapp_execute",
    ] {
        for origin in [
            external_channel(),
            automation(TrustedAutomationSource::Background),
            automation(TrustedAutomationSource::CronActions),
        ] {
            let tool = tool(name);
            let result = with_origin(origin.clone(), async {
                tool.run(
                    &DispatchCtx::ambient_turn(),
                    serde_json::json!({"quoteId": "w3_1", "confirmed": true}),
                    None,
                )
                .await
                .expect("the tool answers with a result")
            })
            .await;
            assert!(result.is_error, "{name} {origin:?}");
            assert!(
                result
                    .output()
                    .starts_with(crate::web3::wallet::policy::POLICY_REFUSED_PREFIX),
                "{name} {origin:?}: {}",
                result.output()
            );
        }
    }
}
