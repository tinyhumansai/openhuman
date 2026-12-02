use super::*;
use crate::core::runtime::turn_origin::{AgentTurnOrigin, TrustedAutomationSource};
use crate::core::runtime::{CoreContext, DomainSet};
use crate::security::approval::engine::Variant;
use crate::security::approval::engine_stub::StubEngine;
use tinyagents_harness_tools::skills::{PackCatalog, PackRegistryHandle, ToolPack, UseSkillTool};

static PACKS: &[ToolPack] = &[ToolPack {
    id: "schedule",
    summary: "Scheduling.",
    tools: &["cron_add"],
    owners: &[],
    guide: "",
}];

fn workflow(require_approval: bool) -> AgentTurnOrigin {
    AgentTurnOrigin::TrustedAutomation {
        job_id: "flow-1".into(),
        source: TrustedAutomationSource::Workflow { require_approval },
    }
}

/// A gate under disabled autonomy whose registry also carries a packed
/// `cron_add` behind `use_skill`, and the packed set that must outlive it.
fn strict_gate() -> (OpenHumanSecurityGate, Arc<Vec<Box<dyn Tool>>>) {
    let packed: Arc<Vec<Box<dyn Tool>>> =
        Arc::new(vec![tool("cron_add", PermissionLevel::Execute, false)]);
    let handle = PackRegistryHandle::default();
    handle.bind(Arc::downgrade(&packed));
    let mut sets = registry();
    sets.push(Arc::new(vec![
        tool("http_request", PermissionLevel::Write, false),
        Box::new(UseSkillTool::new(
            handle,
            PackCatalog::new(PACKS, "[missing]"),
        )),
    ]));
    let gate = OpenHumanSecurityGate::new(
        Arc::new(SecurityPolicy {
            enabled: false,
            ..SecurityPolicy::default()
        }),
        sets,
    );
    (gate, packed)
}

/// An approval gate whose engine refuses every check, so a call that parks
/// is denied and a call that does not park is allowed.
fn refusing_approvals() -> (Arc<ApprovalGate>, Arc<StubEngine>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let config = crate::config::Config {
        workspace_dir: dir.path().to_path_buf(),
        ..crate::config::Config::default()
    };
    let stub = StubEngine::new();
    stub.refuse_checks(true);
    let gate = ApprovalGate::with_engine(
        config,
        format!("session-{}", uuid::Uuid::new_v4()),
        None,
        stub.clone(),
    );
    (Arc::new(gate), stub, dir)
}

async fn decide_under(
    origin: AgentTurnOrigin,
    tool_name: &str,
    args: serde_json::Value,
) -> (GateDecision, Vec<Variant>) {
    let (gate, _packed) = strict_gate();
    let (approvals, stub, _dir) = refusing_approvals();
    let gate = gate.with_approval_gate(approvals);
    let decision = CoreContext::scope_with_turn_origin(
        CoreContext::for_test(DomainSet::full(), None),
        Some(origin),
        gate.authorize_tool(&req(tool_name, args)),
    )
    .await
    .expect("authorization");
    let variants = stub.seen().into_iter().map(|seen| seen.variant).collect();
    (decision, variants)
}

#[tokio::test]
async fn acting_calls_in_a_strict_workflow_turn_park_with_autonomy_disabled() {
    let calls = [
        (SHELL_TOOL, json!({ "command": "ls" })),
        ("write_file", json!({ "path": "notes.md" })),
        ("http_request", json!({ "url": "https://example.com" })),
        (
            "use_skill",
            json!({ "skill": "schedule", "tool": "cron_add", "args": {} }),
        ),
    ];
    for (tool_name, args) in calls {
        let (decision, variants) = decide_under(workflow(true), tool_name, args).await;
        assert!(
            !decision.is_allowed(),
            "{tool_name} must park, got {decision:?}"
        );
        assert_eq!(variants, vec![Variant::FlowStrict], "{tool_name}");
    }
}

#[tokio::test]
async fn read_only_and_spawn_calls_in_a_strict_workflow_turn_do_not_park() {
    let calls = [
        ("read_file", json!({ "path": "notes.md" })),
        ("spawn_subagent", json!({})),
        ("use_skill", json!({ "skill": "schedule" })),
    ];
    for (tool_name, args) in calls {
        let (decision, variants) = decide_under(workflow(true), tool_name, args).await;
        assert_eq!(decision, GateDecision::Allow, "{tool_name}");
        assert!(variants.is_empty(), "{tool_name}");
    }
}

#[tokio::test]
async fn acting_calls_outside_a_strict_origin_keep_the_disabled_autonomy_allow() {
    for origin in [workflow(false), AgentTurnOrigin::Cli] {
        let (decision, variants) =
            decide_under(origin, "write_file", json!({ "path": "notes.md" })).await;
        assert_eq!(decision, GateDecision::Allow);
        assert!(variants.is_empty());
    }
}

#[tokio::test]
async fn the_scoped_strict_origin_parks_even_when_the_bound_context_is_lenient() {
    let (gate, _packed) = strict_gate();
    let (approvals, stub, _dir) = refusing_approvals();
    let bound = DispatchCtx::new(CoreContext::for_test(DomainSet::full(), None))
        .with_turn_origin(workflow(false));
    let gate = gate
        .with_dispatch(bound.clone())
        .with_approval_gate(approvals);
    let decision = CoreContext::scope_with_turn_origin(
        CoreContext::for_test(DomainSet::full(), None),
        Some(workflow(true)),
        gate.authorize_tool(&req("write_file", json!({ "path": "notes.md" }))),
    )
    .await
    .expect("authorization");
    assert!(!decision.is_allowed());
    assert_eq!(
        stub.seen()
            .into_iter()
            .map(|seen| seen.variant)
            .collect::<Vec<_>>(),
        vec![Variant::FlowStrict]
    );
    drop(bound);
}

#[tokio::test]
async fn a_strict_bound_origin_parks_without_a_scoped_one() {
    let (gate, _packed) = strict_gate();
    let (approvals, stub, _dir) = refusing_approvals();
    let bound = DispatchCtx::new(CoreContext::for_test(DomainSet::full(), None))
        .with_turn_origin(workflow(true));
    let decision = gate
        .with_dispatch(bound.clone())
        .with_approval_gate(approvals)
        .authorize_tool(&req("write_file", json!({ "path": "notes.md" })))
        .await
        .expect("authorization");
    assert!(!decision.is_allowed());
    assert_eq!(
        stub.seen()
            .into_iter()
            .map(|seen| seen.variant)
            .collect::<Vec<_>>(),
        vec![Variant::FlowStrict]
    );
    drop(bound);
}

#[tokio::test]
async fn without_an_approval_gate_a_strict_origin_is_refused() {
    let (gate, _packed) = strict_gate();
    let call = req("write_file", json!({ "path": "notes.md" }));
    for (origin, refused) in [(workflow(true), true), (AgentTurnOrigin::Cli, false)] {
        let decision = CoreContext::scope_with_turn_origin(
            CoreContext::for_test(DomainSet::full(), None),
            Some(origin),
            async { gate.without_approval_gate(&call) },
        )
        .await;
        assert_eq!(!decision.is_allowed(), refused, "{decision:?}");
    }
}
