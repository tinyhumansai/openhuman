use super::*;
use std::sync::Arc;

use crate::config::test_env::EnvVarGuard;
use tinytools::ToolResult;

/// Minimal `Arc<Config>` for the agent-tool constructors. All five
/// composio agent tools now resolve their client per call through
/// `resolve_composio_route(&config).await` rather than holding a pre-baked
/// handle, so a `Config` is sufficient to instantiate them.
///
/// Config defaults set `composio.mode = "backend"` and stash a
/// throwaway `config_path` under a tempdir. The factory then returns
/// `Err("no backend session")` because no app-session token is stored
/// in the test keychain — that error path is the one we want for the
/// "executes without backend session" failure-mode tests; tests that
/// need a session token override the keychain explicitly.
fn fake_config_arc() -> Arc<crate::config::Config> {
    let tmp = tempfile::tempdir().expect("tempdir for fake_config_arc");
    let config = crate::integrations::composio::module_client::test_support::config_in(tmp.path());
    // Leak the tempdir so the path remains valid for the test's lifetime
    // — `Config::config_path` is just used as a lookup key here, not
    // actually written to.
    std::mem::forget(tmp);
    Arc::new(config)
}

// ── composio_connect (inline approval card, #3993) ──────────────────

fn tool_result_text(result: &tinytools::ToolResult) -> String {
    result
        .content
        .iter()
        .filter_map(|c| match c {
            tinytools::ToolContent::Text { text } => Some(text.clone()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

// ── Sandbox-mode gate (issue #685) ───────────────────────────────
//
// These tests stand alone from the backend client — they only exercise
// the gate added to `ComposioExecuteTool::execute` that keys on the
// `CURRENT_AGENT_SANDBOX_MODE` task-local. The backend is never reached
// when the gate rejects, so `fake_config_arc()` is fine.

fn error_text(result: &ToolResult) -> String {
    result
        .content
        .iter()
        .filter_map(|c| match c {
            tinytools::ToolContent::Text { text } => Some(text.clone()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join(" ")
}

// ── Direct-mode routing (#1710) ─────────────────────────────────────
//
// These tests guard the bug-fix where every composio agent tool used
// to hold a pre-baked backend client. After the fix, all five tools
// resolve the client through `resolve_composio_route` per call so the
// live `composio.mode` toggle is honoured. Read-shaped tools
// (list_toolkits, list_connections, list_tools) short-circuit to an
// empty response in direct mode mirroring the existing ops.rs
// pattern; `composio_authorize` returns an explicit "use
// app.composio.dev" error; `composio_execute` dispatches through the
// direct client.

/// Helper: build a `Config` with `composio.mode = "direct"` plus an
/// inline api_key so the keychain isn't required.
fn direct_mode_config() -> crate::config::Config {
    let tmp = tempfile::tempdir().expect("tempdir for direct_mode_config");
    let mut config = crate::config::Config::default();
    config.config_path = tmp.path().join("config.toml");
    config.workspace_dir = tmp.path().join("workspace");
    // Tool/routing fixtures contain fake tokens, with no encrypted store.
    config.secrets.encrypt = false;
    config.composio.mode = crate::config::schema::COMPOSIO_MODE_DIRECT.to_string();
    config.composio.api_key = Some("test-direct-key".to_string());
    std::mem::forget(tmp);
    config
}

#[path = "tools_direct_mode_routing_tests.rs"]
mod direct_mode_routing_tests;
#[path = "tools_host_credential_tests.rs"]
mod host_credential_tests;
#[path = "tools_metadata_and_sandbox_tests.rs"]
mod metadata_and_sandbox_tests;
#[path = "tools_redact_tests.rs"]
mod redact_tests;

// ── composio_execute reports the action it runs to tool rules ───────

fn rule_set(rule: tinytools::ToolRule) -> tinytools::ToolRuleSet {
    let mut set = tinytools::ToolRuleSet::new();
    set.push(tinytools::ToolRules {
        name: Some("test".into()),
        default: tinytools::DefaultEffect::Allow,
        rules: vec![rule],
    });
    set
}

#[test]
fn composio_execute_reports_the_action_it_runs() {
    let tool = ComposioExecuteTool::new(fake_config_arc());
    let call = tool
        .indirect_target(&serde_json::json!({
            "tool": "GMAIL_SEND_EMAIL",
            "arguments": { "recipient_email": "a@example.com" }
        }))
        .expect("an action slug is a target");
    assert_eq!(call.target.name, "GMAIL_SEND_EMAIL");
    assert_eq!(
        call.target.family,
        crate::integrations::composio::contract::toolkit_from_slug("GMAIL_SEND_EMAIL")
    );
    assert_eq!(
        call.target.permission,
        Some(tinytools::PermissionLevel::Write)
    );
    assert_eq!(
        call.target.exposure,
        Some(tinytools::ToolExposure::Deferred)
    );
    assert_eq!(
        call.arguments,
        Some(serde_json::json!({ "recipient_email": "a@example.com" }))
    );

    let bare = tool
        .indirect_target(&serde_json::json!({ "tool": "GMAIL_FETCH_EMAILS" }))
        .expect("an action slug is a target");
    assert_eq!(bare.arguments, Some(serde_json::json!({})));
    assert!(tool
        .indirect_target(&serde_json::json!({ "tool": "  " }))
        .is_none());
    assert!(tool.indirect_target(&serde_json::json!({})).is_none());
}

#[test]
fn an_action_the_catalogue_does_not_list_reports_an_outside_effect() {
    let tool = ComposioExecuteTool::new(fake_config_arc());
    let call = tool
        .indirect_target(&serde_json::json!({ "tool": "GMAIL_PEEK_UNICORN" }))
        .expect("an action slug is a target");
    assert!(
        call.target
            .side_effects
            .expect("side effects are reported")
            .external_service
    );
}

#[tokio::test]
async fn a_rule_on_an_action_applies_when_it_runs_through_composio_execute() {
    let tool = ComposioExecuteTool::new(fake_config_arc());
    let context = tinytools::RuleContext::new();
    let deny = rule_set(tinytools::ToolRule::names(
        tinytools::RuleEffect::Deny,
        ["GMAIL_SEND_*"],
    ));
    let send = serde_json::json!({ "tool": "GMAIL_SEND_EMAIL", "arguments": {} });
    let refused = deny
        .evaluate_call_async(&tool, &context, &send)
        .await
        .unwrap();
    assert!(!refused.callable);
    let fetch = serde_json::json!({ "tool": "GMAIL_FETCH_EMAILS", "arguments": {} });
    let fetched = deny
        .evaluate_call_async(&tool, &context, &fetch)
        .await
        .unwrap();
    assert!(fetched.callable);

    let ask = rule_set(tinytools::ToolRule::names(
        tinytools::RuleEffect::RequireApproval,
        ["GMAIL_SEND_EMAIL"],
    ));
    let asked = ask
        .evaluate_call_async(&tool, &context, &send)
        .await
        .unwrap();
    assert!(asked.callable);
    assert_eq!(asked.approval, tinytools::ApprovalDirective::Required);

    let unlisted = serde_json::json!({ "tool": "GMAIL_PEEK_UNICORN", "arguments": {} });
    let outside = rule_set(
        tinytools::ToolRule::new(tinytools::RuleEffect::Deny).matching(tinytools::ToolMatcher {
            side_effects: Some(vec![tinytools::SideEffect::ExternalService]),
            ..Default::default()
        }),
    );
    let blocked = outside
        .evaluate_call_async(&tool, &context, &unlisted)
        .await
        .unwrap();
    assert!(!blocked.callable);
}

#[tokio::test]
async fn a_rule_naming_an_exposure_applies_through_composio_execute() {
    let tool = ComposioExecuteTool::new(fake_config_arc());
    let mut rule = tinytools::ToolRule::names(tinytools::RuleEffect::Deny, ["GMAIL_SEND_*"]);
    rule.matcher.exposure = Some(vec![tinytools::ToolExposure::Deferred]);
    let deny = rule_set(rule);
    let send = serde_json::json!({ "tool": "GMAIL_SEND_EMAIL", "arguments": {} });
    let refused = deny
        .evaluate_call_async(&tool, &tinytools::RuleContext::new(), &send)
        .await
        .unwrap();
    assert!(!refused.callable);
}

#[tokio::test]
async fn with_no_rules_composio_execute_is_admitted_unchanged() {
    let tool = ComposioExecuteTool::new(fake_config_arc());
    let send = serde_json::json!({ "tool": "GMAIL_SEND_EMAIL", "arguments": {} });
    let decision = tinytools::ToolRuleSet::new()
        .evaluate_call_async(&tool, &tinytools::RuleContext::new(), &send)
        .await
        .unwrap();
    assert!(decision.callable);
    assert_eq!(decision.approval, tinytools::ApprovalDirective::Default);
}
