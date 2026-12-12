//! A saved override of a shipped agent narrows the session built for it.

use super::*;
use crate::agent::session_host::types::OpenHumanSessionHost;
use crate::agent_registry::host_definition::AgentDefinitionRegistry;

fn saved_default_entry(id: &str) -> crate::agent_registry::AgentRegistryEntry {
    crate::agent_registry::default_agents()
        .into_iter()
        .find(|entry| entry.id == id)
        .expect("shipped agent entry")
}

#[tokio::test]
async fn a_saved_denylist_hides_the_tool_from_the_shipped_agents_session() {
    let _ = AgentDefinitionRegistry::init_global_builtins();
    let tmp = tempfile::TempDir::new().unwrap();
    let mut config = test_config(&tmp).await;
    let mut entry = saved_default_entry("orchestrator");
    entry.tool_denylist.push("file_write".to_string());
    config.agent_registry.entries.push(entry);

    let agent = OpenHumanSessionHost::from_config_for_agent(
        &crate::core::runtime::DispatchCtx::ambient(),
        &config,
        "orchestrator",
    )
    .await
    .expect("orchestrator session");

    let resolved = agent.resolved_definition().expect("session definition");
    assert!(resolved
        .disallowed_tools
        .iter()
        .any(|name| name == "file_write"));
    assert!(!agent.visible_tool_names.contains("file_write"));
}

#[test]
fn a_rename_only_override_resolves_to_the_shipped_definition() {
    let _ = AgentDefinitionRegistry::init_global_builtins();
    let shipped = AgentDefinitionRegistry::current()
        .and_then(|registry| registry.get("orchestrator").cloned())
        .expect("shipped orchestrator");
    let mut config = crate::config::Config::default();
    let mut entry = saved_default_entry("orchestrator");
    entry.name = "Renamed".to_string();
    config.agent_registry.entries.push(entry);

    let resolved = super::super::factory::resolve_target_definition(&config, "orchestrator")
        .expect("resolves")
        .expect("shipped definition");
    assert_eq!(resolved.tools, shipped.tools);
    assert_eq!(resolved.disallowed_tools, shipped.disallowed_tools);
}
