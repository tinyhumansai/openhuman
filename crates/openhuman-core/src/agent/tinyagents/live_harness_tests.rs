use super::*;
use async_trait::async_trait;
use std::sync::atomic::{AtomicUsize, Ordering};
use tinytools::{PermissionLevel, Tool, ToolResult};

use crate::security::approval::ApprovalTurnContext;
use crate::security::policy::AutonomyLevel;
use crate::security::SecurityPolicy;

struct NamedTool(&'static str);

#[async_trait]
impl Tool for NamedTool {
    fn name(&self) -> &str {
        self.0
    }

    fn description(&self) -> &str {
        "test tool"
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({"type": "object"})
    }

    async fn execute(&self, _args: serde_json::Value) -> anyhow::Result<ToolResult> {
        Ok(ToolResult::success("ok"))
    }
}

/// A tool that writes and checks nothing itself, counting how often it runs.
struct WritingTool(Arc<AtomicUsize>);

#[async_trait]
impl Tool for WritingTool {
    fn name(&self) -> &str {
        "write_note"
    }

    fn description(&self) -> &str {
        "test tool that writes"
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({"type": "object"})
    }

    fn permission_level(&self) -> PermissionLevel {
        PermissionLevel::Write
    }

    async fn execute(&self, _args: serde_json::Value) -> anyhow::Result<ToolResult> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(ToolResult::success("written"))
    }
}

fn policy(enabled: bool, autonomy: AutonomyLevel) -> Arc<SecurityPolicy> {
    Arc::new(SecurityPolicy {
        enabled,
        autonomy,
        ..SecurityPolicy::default()
    })
}

fn surface_with(
    tools: Vec<Box<dyn tinytools::Tool>>,
    allowed: &[&str],
    security_policy: Arc<SecurityPolicy>,
) -> LiveToolSurface {
    LiveToolSurface {
        tool_sets: vec![Arc::new(tools)],
        allowed: allowed.iter().map(|s| (*s).to_string()).collect(),
        tool_policy: None,
        has_thread: true,
        tool_hooks: Vec::new(),
        dispatch: crate::core::runtime::DispatchCtx::ambient(),
        security_policy,
        config: None,
        agent_id: "orchestrator".to_string(),
    }
}

fn surface(allowed: &[&str]) -> LiveToolSurface {
    surface_with(
        vec![Box::new(NamedTool("alpha")), Box::new(NamedTool("beta"))],
        allowed,
        policy(false, AutonomyLevel::Full),
    )
}

/// Runs one call through the live harness the way the live session's tool
/// worker does, and returns the result text.
async fn run_call(harness: &AgentHarness<(), OpenHumanRunContext>, id: &str, tool: &str) -> String {
    run_call_with(harness, id, tool, serde_json::json!({})).await
}

async fn run_call_with(
    harness: &AgentHarness<(), OpenHumanRunContext>,
    id: &str,
    tool: &str,
    args: serde_json::Value,
) -> String {
    use tinyagents_harness::agent_loop::phases::execute_tool_batch;
    let mut ctx = OpenHumanRunContext::new().into_tinyagents(
        tinyagents_harness::context::RunConfig::new("live-harness-test"),
    );
    let mut run = tinyagents_harness::middleware::AgentRun::new();
    let mut status = tinyagents_harness::events::HarnessRunStatus::new(
        ctx.run_id().clone(),
        tinyagents_harness::ComponentId::new("test".to_string()),
    );
    let mut messages = Vec::new();
    let outcome = execute_tool_batch(
        harness,
        &(),
        &mut ctx,
        &mut run,
        &mut status,
        &mut messages,
        vec![tinyinference_llm::tool::ToolCall::new(id, tool, args)],
    )
    .await
    .expect("batch runs");
    assert_eq!(outcome.results.len(), 1);
    outcome.results[0].text().to_string()
}

#[test]
fn registers_only_allowed_tools() {
    let harness = assemble_live_tool_harness(surface(&["alpha"]), ApprovalTurnContext::default());
    let names: Vec<_> = harness
        .tools()
        .schemas()
        .into_iter()
        .map(|schema| schema.name)
        .collect();
    assert_eq!(names, vec!["alpha"]);
}

#[test]
fn installs_the_tool_boundary_middleware() {
    let harness =
        assemble_live_tool_harness(surface(&["alpha", "beta"]), ApprovalTurnContext::default());
    assert_eq!(harness.tools().schemas().len(), 2);
    // Authorization, CLI/RPC-only and credential scrubbing wrap every call.
    assert!(harness.middleware().tool_middleware_len() >= 3);
    assert!(harness.middleware().len() >= 3);
}

#[tokio::test]
async fn runs_an_allowed_call_through_the_pipeline() {
    let harness = assemble_live_tool_harness(surface(&["alpha"]), ApprovalTurnContext::default());
    assert!(run_call(&harness, "c1", "alpha").await.contains("ok"));
}

#[cfg(feature = "security-module")]
#[tokio::test]
async fn read_only_refuses_a_writing_tool_and_it_never_runs() {
    let _budget = crate::modules::security::gap::install_budget_port(
        crate::modules::security::gap::ScriptedBudgetPort::replying(
            tinysecurity_bus::BudgetDecision2::ReadOnlyMode,
        ),
    );
    let runs = Arc::new(AtomicUsize::new(0));
    let harness = assemble_live_tool_harness(
        surface_with(
            vec![Box::new(WritingTool(Arc::clone(&runs)))],
            &["write_note"],
            policy(true, AutonomyLevel::ReadOnly),
        ),
        ApprovalTurnContext::default(),
    );
    let text = run_call(&harness, "c1", "write_note").await;
    assert!(
        text.contains(tinytools::status::POLICY_BLOCKED_MARKER),
        "a read-only session refuses the write: {text}"
    );
    assert_eq!(
        runs.load(Ordering::SeqCst),
        0,
        "the refused tool never runs"
    );
}

#[cfg(feature = "security-module")]
#[tokio::test]
async fn full_tier_runs_each_call_and_spends_one_action_for_it() {
    use crate::modules::security::gap::{install_budget_port, BudgetOp, ScriptedBudgetPort};
    let port = ScriptedBudgetPort::replying(tinysecurity_bus::BudgetDecision2::Allow);
    let _budget = install_budget_port(port.clone());
    let runs = Arc::new(AtomicUsize::new(0));
    let harness = assemble_live_tool_harness(
        surface_with(
            vec![Box::new(WritingTool(Arc::clone(&runs)))],
            &["write_note"],
            policy(true, AutonomyLevel::Full),
        ),
        ApprovalTurnContext::default(),
    );
    for id in ["c1", "c2"] {
        let text = run_call(&harness, id, "write_note").await;
        assert!(text.contains("written"), "a full-tier call runs: {text}");
    }
    assert_eq!(runs.load(Ordering::SeqCst), 2);
    let spends = port
        .asked()
        .into_iter()
        .filter(|(op, _)| *op == BudgetOp::Spend)
        .count();
    assert_eq!(
        spends,
        2,
        "one action is spent per call: {:?}",
        port.asked()
    );
}

/// A call the tier prompts on raises exactly one approval request, and runs
/// once it is approved. Needs the staged TinySecurity module.
#[cfg(feature = "security-module")]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_call_that_needs_approval_asks_once_and_runs_when_approved() {
    use crate::core::runtime::turn_origin::{with_origin, AgentTurnOrigin};
    use crate::security::approval::{ApprovalChatContext, ApprovalDecision, ApprovalGate};

    if std::env::var("OPENHUMAN_TEST_MODULES_STAGED").as_deref() != Ok("1") {
        eprintln!("skipped: the native TinySecurity test module is not staged");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let config = crate::config::Config {
        workspace_dir: dir.path().join("workspace"),
        ..crate::config::Config::default()
    };
    std::fs::create_dir_all(&config.workspace_dir).unwrap();
    crate::modules::security::ensure_loaded(&config)
        .await
        .expect("admit the security module");
    crate::core::bus::init().await.expect("approval events");
    let gate =
        ApprovalGate::init_global(config.clone(), format!("session-{}", uuid::Uuid::new_v4()));

    let runs = Arc::new(AtomicUsize::new(0));
    // The session's tool policy is in place too, so its middleware sits in
    // front of the gate and still lets the one prompt through.
    let tools: Vec<Box<dyn tinytools::Tool>> = vec![Box::new(WritingTool(Arc::clone(&runs)))];
    let tool_policy = web_policy(&tools, PermissionLevel::Dangerous, &["write_note"]);
    let mut surface = surface_with(
        tools,
        &["write_note"],
        policy(true, AutonomyLevel::Supervised),
    );
    surface.tool_policy = Some(tool_policy);
    let harness = Arc::new(assemble_live_tool_harness(
        surface,
        ApprovalTurnContext::chat(ApprovalChatContext {
            thread_id: "thread-live".into(),
            client_id: "client-live".into(),
            request_id: None,
        }),
    ));
    let origin = AgentTurnOrigin::WebChat {
        thread_id: "thread-live".into(),
        client_id: "client-live".into(),
        request_id: None,
    };
    let call = {
        let harness = Arc::clone(&harness);
        tokio::spawn(with_origin(origin, async move {
            run_call(&harness, "c1", "write_note").await
        }))
    };

    let mut seen = std::collections::HashSet::new();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !call.is_finished() && std::time::Instant::now() < deadline {
        for pending in gate.list_pending().unwrap_or_default() {
            if pending.tool_name == "write_note" && seen.insert(pending.request_id.clone()) {
                gate.decide(&pending.request_id, ApprovalDecision::ApproveOnce)
                    .expect("approve the parked call");
            }
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    let text = tokio::time::timeout(std::time::Duration::from_secs(5), call)
        .await
        .expect("the call settles after the approval")
        .expect("the call task");
    assert_eq!(seen.len(), 1, "exactly one approval request: {seen:?}");
    assert!(text.contains("written"), "the approved call runs: {text}");
    assert_eq!(runs.load(Ordering::SeqCst), 1);
}

/// A tool policy for the web channel at `level` whose session lists `visible`.
fn web_policy(
    tools: &[Box<dyn tinytools::Tool>],
    level: PermissionLevel,
    visible: &[&str],
) -> crate::agent::tinyagents::ToolPolicyEnforcement {
    let permissions = std::collections::HashMap::from([("web".to_string(), level.to_string())]);
    let session = tinytools::agent_policy::ToolPolicyEngine::build_session(
        "orchestrator",
        "web",
        "chat",
        &permissions,
        tools,
        &visible.iter().map(|name| (*name).to_string()).collect(),
    );
    crate::agent::tinyagents::ToolPolicyEnforcement {
        policy: Arc::new(crate::agent::tinyagents::middleware::tool_policy::AllowAllToolPolicy),
        session,
        channel: "web".to_string(),
        agent_definition_id: "orchestrator".to_string(),
    }
}

#[tokio::test]
async fn the_session_tool_policy_decides_through_the_gate() {
    let tools: Vec<Box<dyn tinytools::Tool>> =
        vec![Box::new(NamedTool("alpha")), Box::new(NamedTool("beta"))];
    // The policy lets `alpha` run and does not list `beta`.
    let tool_policy = web_policy(&tools, PermissionLevel::Dangerous, &["alpha"]);
    let mut surface = surface_with(
        tools,
        &["alpha", "beta"],
        policy(false, AutonomyLevel::Full),
    );
    surface.tool_policy = Some(tool_policy);
    surface.config = Some(Arc::new(crate::config::Config::default()));
    let harness = assemble_live_tool_harness(surface, ApprovalTurnContext::default());
    assert!(run_call(&harness, "c1", "alpha").await.contains("ok"));
    let refused = run_call(&harness, "c2", "beta").await;
    assert!(
        refused.contains("blocked by the session tool policy"),
        "the tool policy refuses `beta`: {refused}"
    );
}

/// A tool that only reads, unless its arguments ask it to cancel something.
struct ScheduleTool(Arc<AtomicUsize>);

#[async_trait]
impl Tool for ScheduleTool {
    fn name(&self) -> &str {
        "schedule"
    }

    fn description(&self) -> &str {
        "test tool whose level depends on its arguments"
    }

    fn parameters_schema(&self) -> serde_json::Value {
        serde_json::json!({"type": "object"})
    }

    fn permission_level_with_args(&self, args: &serde_json::Value) -> PermissionLevel {
        if args.get("action").and_then(serde_json::Value::as_str) == Some("cancel") {
            PermissionLevel::Write
        } else {
            PermissionLevel::ReadOnly
        }
    }

    async fn execute(&self, _args: serde_json::Value) -> anyhow::Result<ToolResult> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(ToolResult::success("scheduled"))
    }
}

#[tokio::test]
async fn a_call_whose_arguments_exceed_the_channel_level_is_refused() {
    let runs = Arc::new(AtomicUsize::new(0));
    let tools: Vec<Box<dyn tinytools::Tool>> = vec![Box::new(ScheduleTool(runs.clone()))];
    let tool_policy = web_policy(&tools, PermissionLevel::ReadOnly, &["schedule"]);
    let mut surface = surface_with(tools, &["schedule"], policy(false, AutonomyLevel::Full));
    surface.tool_policy = Some(tool_policy);
    surface.config = Some(Arc::new(crate::config::Config::default()));
    let harness = assemble_live_tool_harness(surface, ApprovalTurnContext::default());

    let listed = run_call_with(
        &harness,
        "c1",
        "schedule",
        serde_json::json!({"action": "list"}),
    )
    .await;
    assert!(
        listed.contains("scheduled"),
        "a reading call runs: {listed}"
    );
    let refused = run_call_with(
        &harness,
        "c2",
        "schedule",
        serde_json::json!({"action": "cancel"}),
    )
    .await;
    assert!(
        !refused.contains("scheduled"),
        "a cancelling call is over the channel's level: {refused}"
    );
    assert_eq!(runs.load(Ordering::SeqCst), 1, "only the reading call ran");
}

#[cfg(feature = "security-module")]
#[tokio::test]
async fn a_call_the_channel_refuses_spends_no_action() {
    use crate::modules::security::gap::{install_budget_port, BudgetOp, ScriptedBudgetPort};
    let port = ScriptedBudgetPort::replying(tinysecurity_bus::BudgetDecision2::Allow);
    let _budget = install_budget_port(port.clone());
    let spends = || {
        port.asked()
            .into_iter()
            .filter(|(op, _)| *op == BudgetOp::Spend)
            .count()
    };
    let runs = Arc::new(AtomicUsize::new(0));
    let tools: Vec<Box<dyn tinytools::Tool>> = vec![Box::new(ScheduleTool(runs.clone()))];
    let tool_policy = web_policy(&tools, PermissionLevel::ReadOnly, &["schedule"]);
    let mut surface = surface_with(tools, &["schedule"], policy(true, AutonomyLevel::Full));
    surface.tool_policy = Some(tool_policy);
    surface.config = Some(Arc::new(crate::config::Config::default()));
    let harness = assemble_live_tool_harness(surface, ApprovalTurnContext::default());

    let listed = run_call_with(
        &harness,
        "c1",
        "schedule",
        serde_json::json!({"action": "list"}),
    )
    .await;
    assert!(
        listed.contains("scheduled"),
        "a reading call runs: {listed}"
    );
    let after_list = spends();
    let refused = run_call_with(
        &harness,
        "c2",
        "schedule",
        serde_json::json!({"action": "cancel"}),
    )
    .await;
    assert!(
        !refused.contains("scheduled"),
        "the channel refuses the call: {refused}"
    );
    assert_eq!(
        spends(),
        after_list,
        "a refused call spends no action: {:?}",
        port.asked()
    );
    assert_eq!(runs.load(Ordering::SeqCst), 1);
}
