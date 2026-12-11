use super::super::pending::Pending;
use super::super::BrowserTool;
use super::*;
use crate::core::runtime::turn_origin::AgentTurnOrigin;
use crate::modules::browser::BrowserClient;
use serde_json::json;
use std::sync::Arc;
use tinycomputer_bus::agent::TaskView;

fn web_chat() -> AgentTurnOrigin {
    AgentTurnOrigin::WebChat {
        thread_id: "thread-1".into(),
        client_id: "client-1".into(),
        request_id: None,
    }
}

fn offline_tool(thread_key: Option<&str>) -> BrowserTool {
    offline_tool_in(thread_key, crate::config::Config::default().workspace_dir)
}

fn offline_tool_in(thread_key: Option<&str>, workspace: std::path::PathBuf) -> BrowserTool {
    let mut config = crate::config::Config::default();
    config.workspace_dir = workspace;
    config.modules.enabled = false;
    config.modules.allow_download = false;
    config.browser.unattended_actions = vec!["task".into()];
    let tool = BrowserTool::new(Arc::new(BrowserClient::new(Arc::new(config))), 3);
    *tool.thread_key.lock().unwrap() = thread_key.map(str::to_owned);
    tool
}

fn unique(label: &str) -> String {
    format!("{label}-{}", uuid::Uuid::new_v4())
}

fn follow_ups(id: &TaskId) -> [serde_json::Value; 4] {
    [
        json!({"action": "task_continue", "task_id": id.0}),
        json!({"action": "task_continue", "task_id": id.0, "inputs": {"name": "Asha"}}),
        json!({"action": "task_continue", "task_id": id.0, "answer": "done"}),
        json!({"action": "task_cancel", "task_id": id.0}),
    ]
}

#[tokio::test]
async fn another_conversation_cannot_continue_or_cancel_a_task() {
    let (owner, other) = (unique("thread-a"), unique("thread-b"));
    let id = TaskId::new(unique("t"));
    claim(&id, &owner);
    let tool = offline_tool(Some(&other));
    *tool.pending.lock().await = Some(Pending {
        task: id.clone(),
        action: "Send".into(),
        target: "@e1".into(),
        token: "token-1".into(),
    });
    for args in follow_ups(&id) {
        let error = tool.run(&args, Some(&web_chat())).await.unwrap_err();
        assert!(
            error.to_string().contains("No browser task"),
            "{args}: {error}"
        );
    }
    assert!(owns(&id, &owner));
    assert!(tool.pending.lock().await.is_some());
    release(&id);
}

#[tokio::test]
async fn the_owning_conversation_passes_the_owner_check() {
    let owner = unique("thread-a");
    let id = TaskId::new(unique("t"));
    claim(&id, &owner);
    let tool = offline_tool(Some(&owner));
    for args in follow_ups(&id) {
        let error = tool.run(&args, Some(&web_chat())).await.unwrap_err();
        assert!(
            !error.to_string().contains("No browser task"),
            "{args}: {error}"
        );
    }
    release(&id);
}

#[tokio::test]
async fn threadless_tools_do_not_share_an_owner() {
    let (first, second) = (offline_tool(None), offline_tool(None));
    assert_ne!(first.owner_key(None), second.owner_key(None));
    let id = TaskId::new(unique("t"));
    claim(&id, &first.owner_key(None));
    let args = json!({"action": "task_continue", "task_id": id.0});
    let refused = second.run(&args, Some(&web_chat())).await.unwrap_err();
    assert!(refused.to_string().contains("No browser task"), "{refused}");
    let passed = first.run(&args, Some(&web_chat())).await.unwrap_err();
    assert!(!passed.to_string().contains("No browser task"), "{passed}");
    release(&id);
}

#[tokio::test]
async fn a_finished_task_is_released() {
    let tool = offline_tool(Some(&unique("thread-a")));
    let id = unique("t");
    let view: TaskView = serde_json::from_value(json!({
        "id": id,
        "status": {"state": "done", "answer": "ok", "records": {}},
        "summary": "done",
        "progress": 1.0,
        "next": []
    }))
    .unwrap();
    let id = view.id.clone();
    claim(&id, &tool.owner_key(None));
    tool.report(view).await.unwrap();
    assert!(!owns(&id, &tool.owner_key(None)));
}

#[test]
fn a_full_record_drops_its_oldest_task() {
    let mut owners = Owners::new();
    let start = Instant::now();
    for n in 0..=MAX_OWNED_TASKS {
        let at = start + std::time::Duration::from_millis(n as u64);
        insert_bounded(&mut owners, &TaskId::new(format!("t-{n}")), "thread-a", at);
    }
    assert_eq!(owners.len(), MAX_OWNED_TASKS);
    assert!(!owners.contains_key("t-0"));
    assert!(owners.contains_key(&format!("t-{MAX_OWNED_TASKS}")));
}

fn workflow(job_id: &str) -> AgentTurnOrigin {
    AgentTurnOrigin::TrustedAutomation {
        job_id: job_id.into(),
        source: crate::core::runtime::turn_origin::TrustedAutomationSource::Workflow {
            require_approval: false,
        },
    }
}

#[test]
fn threadless_tools_in_one_workflow_share_an_owner_and_other_workflows_do_not() {
    let (first, second) = (offline_tool(None), offline_tool(None));
    let flow = unique("flow-a");
    let origin = workflow(&flow);
    assert_eq!(
        first.owner_key(Some(&origin)),
        second.owner_key(Some(&origin))
    );
    assert_ne!(
        first.owner_key(Some(&origin)),
        second.owner_key(Some(&workflow(&unique("flow-b"))))
    );
}

#[tokio::test]
async fn a_workflow_continues_and_cancels_only_its_own_tasks() {
    let (flow, other) = (unique("flow-a"), unique("flow-b"));
    let id = TaskId::new(unique("t"));
    let tool = offline_tool(None);
    let owner = tool.owner_key(Some(&workflow(&flow)));
    claim(&id, &owner);
    for args in follow_ups(&id) {
        let own = tool.run(&args, Some(&workflow(&flow))).await.unwrap_err();
        assert!(
            !own.to_string().contains("No browser task"),
            "{args}: {own}"
        );
        let foreign = tool.run(&args, Some(&workflow(&other))).await.unwrap_err();
        assert!(
            foreign.to_string().contains("No browser task"),
            "{args}: {foreign}"
        );
    }
    assert!(owns(&id, &owner));
    release(&id);
}

#[tokio::test]
async fn one_workflow_id_in_two_scopes_does_not_share_an_owner() {
    let flow = unique("flow-a");
    let base = std::env::temp_dir().join(unique("scopes"));
    let first = offline_tool_in(None, base.join("one"));
    let second = offline_tool_in(None, base.join("two"));
    let origin = workflow(&flow);
    assert_ne!(
        first.owner_key(Some(&origin)),
        second.owner_key(Some(&origin))
    );
    let id = TaskId::new(unique("t"));
    claim(&id, &first.owner_key(Some(&origin)));
    for args in follow_ups(&id) {
        let foreign = second.run(&args, Some(&origin)).await.unwrap_err();
        assert!(
            foreign.to_string().contains("No browser task"),
            "{args}: {foreign}"
        );
        let own = first.run(&args, Some(&origin)).await.unwrap_err();
        assert!(
            !own.to_string().contains("No browser task"),
            "{args}: {own}"
        );
    }
    release(&id);
}
