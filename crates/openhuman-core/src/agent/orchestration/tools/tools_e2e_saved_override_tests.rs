//! A saved tool denylist on a shipped agent reaches the child `spawn_subagent`
//! builds for it.

use super::*;

const TOOL: &str = "ask_user_clarification";

struct ToolNamesModel {
    seen: Mutex<Vec<Vec<String>>>,
}

#[async_trait]
impl ChatModel<()> for ToolNamesModel {
    fn profile(&self) -> Option<&ModelProfile> {
        static PROFILE: std::sync::OnceLock<ModelProfile> = std::sync::OnceLock::new();
        Some(PROFILE.get_or_init(|| {
            let mut profile = ModelProfile::default();
            profile.tool_calling = true;
            profile
        }))
    }

    async fn invoke(
        &self,
        _state: &(),
        request: ModelRequest,
    ) -> tinyinference_llm::Result<ModelResponse> {
        self.seen
            .lock()
            .push(request.tools.iter().map(|tool| tool.name.clone()).collect());
        Ok(ModelResponse::assistant("done"))
    }
}

/// The tool names the spawned task manager's first model call offers, with
/// `denylist` saved for the shipped task manager.
async fn child_tool_names(denylist: &[&str]) -> Vec<String> {
    use crate::agent::orchestration::tools::SpawnSubagentTool;

    let workspace = tempfile::TempDir::new().expect("workspace");
    let provider = Arc::new(ToolNamesModel {
        seen: Mutex::new(Vec::new()),
    });
    let ask_tool: Box<dyn tinytools::Tool> =
        Box::new(tinyagents_harness_tools::AskClarificationTool::new());
    let ask_spec = Arc::new(ask_tool.spec());
    let mut parent = parent_context(workspace.path(), provider.clone(), vec![]);
    parent.all_tools = Arc::new(vec![ask_tool]);
    parent.all_tool_specs = Arc::new(vec![ask_spec.clone()]);
    parent.visible_tool_specs = Arc::new(vec![ask_spec]);
    parent.visible_tool_names.insert(TOOL.into());
    parent.subagent_tool_ceiling_names.insert(TOOL.into());

    let mut config = crate::config::Config::default();
    if !denylist.is_empty() {
        let mut entry = crate::agent_registry::default_agents()
            .into_iter()
            .find(|entry| entry.id == "task_manager_agent")
            .expect("shipped task manager entry");
        entry
            .tool_denylist
            .extend(denylist.iter().map(|name| (*name).to_owned()));
        config.agent_registry.entries.push(entry);
    }
    let (live, core) = continuation_tests::core_backed_live_parent_with_config(
        workspace.path(),
        parent,
        "saved-override-spawn",
        "saved-override-spawn-thread",
        config,
    );
    let result = crate::core::runtime::CoreContext::scope(
        Arc::clone(&core),
        SpawnSubagentTool::new().execute_with_live_parent_context(
            json!({
                "agent_id": "task_manager_agent",
                "prompt": "List the configured task sources",
                "model": "test-model",
                "blocking": true
            }),
            None,
            live.data.child(),
            crate::agent::subagent_host::detached_subagent_parent(&live, "saved-override-child")
                .expect("detached parent"),
        ),
    )
    .await
    .expect("spawn tool executes");
    assert!(!result.is_error, "{}", result.output());
    // The spawn answers with a task reference; the child runs on its own.
    tokio::time::timeout(std::time::Duration::from_secs(5), async {
        loop {
            if let Some(first) = provider.seen.lock().first().cloned() {
                break first;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the child called its model")
}

#[tokio::test]
async fn a_spawned_shipped_agent_keeps_the_saved_tool_denylist() {
    let _lock = crate::config::TEST_ENV_LOCK.lock().await;
    let _ = AgentDefinitionRegistry::init_global_builtins();

    let offered = child_tool_names(&[]).await;
    assert!(offered.iter().any(|name| name == TOOL), "{offered:?}");

    let offered = child_tool_names(&[TOOL]).await;
    assert!(!offered.iter().any(|name| name == TOOL), "{offered:?}");
}
