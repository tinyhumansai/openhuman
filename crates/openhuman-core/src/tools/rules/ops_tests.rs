use super::*;

use std::sync::Arc;

use crate::agent_registry::host_definition::AgentDefinition;
use crate::config::Config;
use tinytools::ToolRuleSet;

use tinytools::{PermissionLevel, Surface, ToolSubject};

use crate::agent::tinyagents::host::run_context::{
    sandbox_mode_for_tool, shell_sandbox_mode_for_tool,
};
use crate::agent::tinyagents::host::OpenHumanRunContext;
use crate::agent_registry::types::{AgentRegistryEntry, AgentRegistrySource, AgentSubagentPolicy};
use tinyagents_definition::SandboxMode;

fn definition(id: &str) -> AgentDefinition {
    crate::agent_registry::agents::load_builtins()
        .expect("built-ins load")
        .into_iter()
        .next()
        .map(|mut def| {
            def.id = id.to_string();
            def.disallowed_tools.clear();
            def.tool_rules = None;
            def
        })
        .expect("a built-in definition")
}

fn visible(set: &ToolRuleSet, name: &str, context: &tinytools::RuleContext) -> bool {
    set.visible(&ToolSubject::named(name), context, Surface::Catalog)
}

#[test]
fn glob_list_keeps_the_legacy_exact_and_prefix_forms() {
    let patterns = vec!["shell".to_string(), "spawn_*".to_string()];
    assert!(glob_list_matches(&patterns, "shell"));
    assert!(glob_list_matches(&patterns, "spawn_subagent"));
    assert!(!glob_list_matches(&patterns, "shell_exec"));
    assert!(!glob_list_matches(&patterns, "file_read"));
    assert!(!glob_list_matches(&[], "shell"));
}

#[test]
fn glob_list_now_also_takes_inner_wildcards_and_any_case() {
    let patterns = vec!["mcp_*_delete_*".to_string(), "gmail_*".to_string()];
    assert!(glob_list_matches(
        &patterns,
        "mcp_github_delete_repo_abc123"
    ));
    assert!(glob_list_matches(&patterns, "GMAIL_SEND_EMAIL"));
}

#[test]
fn an_unrestricted_definition_contributes_no_layer() {
    assert!(agent_rule_layer(&definition("plain")).is_none());
}

#[test]
fn disallowed_tools_become_a_deny_rule_on_every_surface() {
    let mut def = definition("researcher");
    def.disallowed_tools = vec!["shell".into(), "web_*".into()];
    let layer = agent_rule_layer(&def).expect("a layer");
    assert_eq!(layer.name.as_deref(), Some("agent:researcher"));
    let set = ToolRuleSet::single(layer);
    let context = rule_context(None, None, None);
    assert!(!visible(&set, "shell", &context));
    assert!(!set.visible(&ToolSubject::named("web_fetch"), &context, Surface::Search));
    let call = set.evaluate(
        &ToolSubject::named("web_fetch"),
        &context,
        Surface::Call,
        None,
    );
    assert!(!call.callable);
    assert!(call.refusal("web_fetch").contains("disallowed_tools"));
    assert!(visible(&set, "file_read", &context));
}

#[test]
fn a_definition_rule_layer_keeps_its_own_name_and_adds_the_denylist() {
    let mut def = definition("writer");
    def.tool_rules = Some(
        tinytools::ToolRules::from_allow_deny(["file_*"], Vec::<String>::new()).named("custom"),
    );
    def.disallowed_tools = vec!["file_delete".into()];
    let layer = agent_rule_layer(&def).expect("a layer");
    assert_eq!(layer.name.as_deref(), Some("agent:writer/custom"));
    let set = ToolRuleSet::single(layer);
    let context = rule_context(None, None, None);
    assert!(visible(&set, "file_read", &context));
    assert!(!visible(&set, "file_delete", &context));
    assert!(!visible(&set, "shell", &context));
}

#[test]
fn the_session_set_stacks_config_then_agent() {
    let mut config = Config::default();
    config.tool_rules = tinytools::ToolRules::from_allow_deny(Vec::<String>::new(), ["shell"]);
    let mut def = definition("helper");
    def.disallowed_tools = vec!["web_*".into()];
    let set = session_rule_set(Some(&config), Some(&def));
    assert_eq!(set.layers.len(), 2);
    assert_eq!(set.layers[0].name.as_deref(), Some("config"));
    assert_eq!(set.layers[1].name.as_deref(), Some("agent:helper"));
    let context = rule_context(None, None, None);
    assert!(!visible(&set, "shell", &context));
    assert!(!visible(&set, "web_fetch", &context));
    assert!(visible(&set, "file_read", &context));
}

#[test]
fn an_empty_config_and_definition_yield_a_permissive_set() {
    let set = session_rule_set(Some(&Config::default()), Some(&definition("x")));
    assert!(set.is_permissive());
    assert!(session_rule_set(None, None).is_permissive());
}

#[test]
fn the_rule_context_drops_blank_values() {
    let context = rule_context(Some("telegram"), Some(" "), None);
    assert_eq!(context.get("channel"), Some("telegram"));
    assert_eq!(context.get("agent"), None);
    assert_eq!(context.get("origin"), None);
}

#[test]
fn turn_policy_evaluates_when_conditions_in_its_context() {
    let mut config = Config::default();
    config.tool_rules = serde_json::from_value(serde_json::json!({ "rules": [
        { "effect": "deny", "match": { "name": "shell" }, "when": { "channel": "telegram" } },
    ] }))
    .expect("rules");
    let set = Arc::new(session_rule_set(Some(&config), None));
    let telegram = turn_rule_policy(set.clone(), rule_context(Some("telegram"), None, None));
    let web = turn_rule_policy(set, rule_context(Some("web"), None, None));
    assert!(!visible(&telegram.rules, "shell", &telegram.context));
    assert!(visible(&web.rules, "shell", &web.context));
}

#[test]
fn config_parses_a_tool_rules_table_from_toml() {
    let config: Config = toml::from_str(
        r#"
[tool_rules]
default = "allow"

[[tool_rules.rules]]
id = "no-mcp"
effect = "deny"
match = { name = "mcp_*" }
except = { family = "github" }
"#,
    )
    .expect("config parses");
    assert_eq!(config.tool_rules.rules.len(), 1);
    assert_eq!(config.tool_rules.rules[0].id.as_deref(), Some("no-mcp"));
}

#[test]
fn a_child_inherits_operator_layers_but_not_its_parents_agent_layer() {
    let mut config = Config::default();
    config.tool_rules = tinytools::ToolRules::from_allow_deny(Vec::<String>::new(), ["shell"]);
    let mut orchestrator = definition("orchestrator");
    orchestrator.disallowed_tools = vec!["file_*".into()];
    let parent = turn_rule_policy(
        Arc::new(session_rule_set(Some(&config), Some(&orchestrator))),
        rule_context(
            Some("telegram"),
            Some("orchestrator"),
            Some("ExternalChannel(telegram)"),
        ),
    )
    .with_permission_ceiling(PermissionLevel::ReadOnly);
    let mut worker = definition("code_executor");
    worker.disallowed_tools = vec!["web_*".into()];

    let child = child_rule_policy(Some(&parent), None, &worker).expect("child rules");
    assert_eq!(child.permission_ceiling, Some(PermissionLevel::ReadOnly));
    assert_eq!(child.context.get("agent"), Some("code_executor"));
    assert_eq!(child.context.get("channel"), Some("telegram"));
    assert!(
        !visible(&child.rules, "shell", &child.context),
        "operator layer inherited"
    );
    assert!(
        visible(&child.rules, "file_write", &child.context),
        "parent agent layer dropped"
    );
    assert!(
        !visible(&child.rules, "web_fetch", &child.context),
        "own layer added"
    );
}

#[test]
fn a_child_without_parent_rules_takes_the_operator_layer() {
    let mut config = Config::default();
    config.tool_rules = tinytools::ToolRules::from_allow_deny(Vec::<String>::new(), ["shell"]);
    let child = child_rule_policy(None, Some(&config), &definition("worker")).expect("rules");
    assert!(!visible(&child.rules, "shell", &child.context));
    assert!(child_rule_policy(None, None, &definition("worker")).is_none());
}

#[test]
fn an_operator_layer_cannot_be_named_into_an_agent_layer() {
    let mut config = Config::default();
    config.tool_rules = tinytools::ToolRules::from_allow_deny(Vec::<String>::new(), ["shell"])
        .named("agent:baseline");
    let set = session_rule_set(Some(&config), None);
    assert_eq!(set.layers[0].name.as_deref(), Some("config:agent:baseline"));
    let parent = turn_rule_policy(
        Arc::new(set),
        rule_context(None, Some("orchestrator"), None),
    );

    let child = child_rule_policy(Some(&parent), None, &definition("worker")).expect("rules");
    assert!(
        !visible(&child.rules, "shell", &child.context),
        "the operator layer is still inherited whatever its author named it"
    );
}

/// A parent whose rules are permissive can still carry a permission ceiling
/// (the pack ceiling of a `use_skill` run). The child must keep it: dropping
/// the policy because the rules alone are permissive lifted the ceiling.
#[test]
fn a_child_keeps_the_parents_ceiling_when_no_rules_restrict_it() {
    let parent = turn_rule_policy(
        Arc::new(session_rule_set(None, None)),
        rule_context(None, Some("orchestrator"), None),
    )
    .with_permission_ceiling(PermissionLevel::ReadOnly);
    assert!(
        parent.rules.is_permissive(),
        "precondition: no rule restricts"
    );

    let child = child_rule_policy(Some(&parent), None, &definition("worker"))
        .expect("the parent's ceiling still restricts the child");
    assert_eq!(child.permission_ceiling, Some(PermissionLevel::ReadOnly));
    assert_eq!(child.context.get("agent"), Some("worker"));
}

// ── A sub-agent's shell under a sandboxed run ──────────────────────────

/// A run whose own definition has `mode`.
fn root_run(mode: SandboxMode) -> OpenHumanRunContext {
    let mut run = OpenHumanRunContext::new();
    run.set_definition_sandbox_mode(mode);
    run
}

/// What tools read from `run`: the mode the shell runs a command under, and
/// the run's own mode (Composio's read-only check reads that one).
fn modes_seen_by_tools(run: OpenHumanRunContext) -> (Option<SandboxMode>, Option<SandboxMode>) {
    let run = run.into_tinyagents(tinyagents_harness::context::RunConfig::new(
        "sandbox-inheritance",
    ));
    let context = tinyagents_harness::tool::ToolExecutionContext::from_run_context(
        &run,
        tinyagents_harness::ids::CallId::new("shell"),
    );
    (
        shell_sandbox_mode_for_tool(Some(&context)),
        sandbox_mode_for_tool(Some(&context)),
    )
}

/// A user-authored agent with every tool, as the custom registry builds it.
fn custom_agent(id: &str) -> AgentDefinition {
    crate::agent_registry::definition_from_registry_entry(&AgentRegistryEntry {
        id: id.to_string(),
        name: id.to_string(),
        description: format!("Use {id} for testing."),
        source: AgentRegistrySource::Custom,
        enabled: true,
        model: None,
        system_prompt: None,
        tool_allowlist: vec!["*".to_string()],
        tool_denylist: Vec::new(),
        tool_rules: None,
        subagents: AgentSubagentPolicy::default(),
        tags: Vec::new(),
        metadata: serde_json::Value::Null,
    })
}

/// A skill's agent, read from a `skill.toml` that names no sandbox mode.
#[cfg(feature = "skills")]
fn skill_agent(id: &str) -> AgentDefinition {
    let toml = format!("id = \"{id}\"\nwhen_to_use = \"Use {id} for testing.\"\n");
    toml::from_str::<crate::skills::registry::WorkflowDefinition>(&toml)
        .expect("skill.toml parses")
        .definition
}

#[tokio::test]
async fn a_custom_agent_under_a_sandboxed_run_keeps_the_jailed_shell() {
    let def = custom_agent("custom_helper");
    assert_eq!(
        def.sandbox_mode,
        SandboxMode::None,
        "a custom agent has no mode"
    );

    let child = root_run(SandboxMode::Sandboxed)
        .child()
        .for_subagent(&def, None);
    assert_eq!(
        child.sandbox_mode,
        Some(SandboxMode::None),
        "its own mode stays"
    );
    assert!(
        child.shell_jailed(),
        "the child's shell is jailed like its parent's"
    );

    // And every level below it.
    let grandchild = child
        .child()
        .for_subagent(&custom_agent("custom_helper_2"), None);
    assert!(grandchild.shell_jailed());
    assert_eq!(
        modes_seen_by_tools(grandchild),
        (Some(SandboxMode::Sandboxed), Some(SandboxMode::None))
    );
}

#[cfg(feature = "skills")]
#[tokio::test]
async fn a_skill_agent_under_a_sandboxed_run_keeps_the_jailed_shell() {
    let def = skill_agent("skill_helper");
    assert_eq!(def.sandbox_mode, SandboxMode::None, "a skill names no mode");

    let child = root_run(SandboxMode::Sandboxed)
        .child()
        .for_subagent(&def, None);
    assert!(child.shell_jailed());
    assert_eq!(
        modes_seen_by_tools(child),
        (Some(SandboxMode::Sandboxed), Some(SandboxMode::None))
    );
}

#[tokio::test]
async fn a_read_only_child_of_a_sandboxed_run_is_both_read_only_and_jailed() {
    let mut def = custom_agent("read_only_helper");
    def.sandbox_mode = SandboxMode::ReadOnly;

    let child = root_run(SandboxMode::Sandboxed)
        .child()
        .for_subagent(&def, None);
    assert!(child.shell_jailed());
    assert_eq!(
        modes_seen_by_tools(child),
        (Some(SandboxMode::Sandboxed), Some(SandboxMode::ReadOnly)),
        "the shell is jailed and the run's own read-only mode still reaches tools"
    );
}

#[tokio::test]
async fn a_child_of_an_unsandboxed_run_takes_only_its_own_mode() {
    for (own, jailed) in [
        (SandboxMode::None, false),
        (SandboxMode::ReadOnly, false),
        (SandboxMode::Sandboxed, true),
    ] {
        let mut def = custom_agent("helper");
        def.sandbox_mode = own;
        let child = root_run(SandboxMode::None).child().for_subagent(&def, None);
        assert_eq!(child.shell_jailed(), jailed, "own mode {own:?}");
        let expected = if jailed {
            Some(SandboxMode::Sandboxed)
        } else {
            Some(own)
        };
        assert_eq!(
            modes_seen_by_tools(child),
            (expected, Some(own)),
            "own mode {own:?}"
        );
    }
}

#[tokio::test]
async fn the_shell_plans_a_childs_command_for_the_jail_under_a_sandboxed_run() {
    // A trusted local turn on the default sandbox backend, so the sandbox mode
    // the shell reads for the call is what decides whether it plans for the jail.
    let core = crate::core::runtime::CoreContext::for_test_with_config(
        crate::core::runtime::DomainSet::full(),
        Config::default(),
    );
    let ctx = crate::core::runtime::DispatchCtx::new(core)
        .with_turn_origin(crate::core::runtime::turn_origin::AgentTurnOrigin::Cli);
    for (parent, planned) in [(SandboxMode::Sandboxed, true), (SandboxMode::None, false)] {
        let child = root_run(parent)
            .child()
            .for_subagent(&custom_agent("custom_helper"), None);
        let (shell_mode, _) = modes_seen_by_tools(child);
        assert_eq!(
            crate::sandbox::policy::should_plan_command(&ctx, shell_mode)
                .await
                .expect("the test config loads"),
            planned,
            "parent {parent:?}"
        );
    }
}
