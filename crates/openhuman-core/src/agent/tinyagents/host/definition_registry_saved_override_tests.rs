//! A saved override of a shipped agent reaches the hosted definitions.

use super::*;

fn saved_default_entry(id: &str) -> AgentRegistryEntry {
    crate::agent_registry::default_agents()
        .into_iter()
        .find(|entry| entry.id == id)
        .expect("shipped agent entry")
}

fn denies(def: &AgentDefinition, tool: &str) -> bool {
    let Some(layer) = def.tool_rules.clone() else {
        return false;
    };
    !tinytools::ToolRuleSet::single(layer).visible(
        &tinytools::ToolSubject::named(tool),
        &tinytools::RuleContext::new(),
        tinytools::Surface::Call,
    )
}

#[tokio::test]
async fn a_saved_denylist_on_a_shipped_agent_reaches_hosted_runs() {
    let mut entry = saved_default_entry("orchestrator");
    entry.tool_denylist.push("file_write".to_string());
    let registry = builtins().with_config(config_with(vec![entry]));

    let resolved = registry
        .resolve("orchestrator")
        .await
        .expect("resolve")
        .expect("shipped agent");
    assert!(denies(&resolved, "file_write"));
    assert!(!denies(&resolved, "file_read"));

    let listed = registry.list().await.expect("list");
    let orchestrator = listed
        .iter()
        .find(|def| def.id == "orchestrator")
        .expect("listed");
    assert!(denies(orchestrator, "file_write"));
}

#[tokio::test]
async fn a_rename_only_override_keeps_the_shipped_tools_on_hosted_runs() {
    let mut entry = saved_default_entry("orchestrator");
    entry.name = "Renamed".to_string();
    let plain = builtins()
        .resolve("orchestrator")
        .await
        .expect("resolve")
        .expect("shipped agent");
    let renamed = builtins()
        .with_config(config_with(vec![entry]))
        .resolve("orchestrator")
        .await
        .expect("resolve")
        .expect("shipped agent");
    assert_eq!(renamed.tools, plain.tools);
    assert_eq!(renamed.tool_rules, plain.tool_rules);
}
