use super::*;
use crate::tools::{filter_tools_by_user_preference, ToolSelection};

fn switched_on(names: &[&str]) -> ToolSelection {
    ToolSelection {
        enabled: names.iter().map(|n| n.to_string()).collect(),
        disabled: Vec::new(),
    }
}

/// Every acting tool gates on `can_act()` and returns its own read-only refusal
/// string. Each of those must carry [`POLICY_BLOCKED_MARKER`] so the agent
/// harness recognizes the block as a hard reject and halts on a verbatim repeat
/// (see the marker detection in
/// `tinyagents::middleware::RepeatedToolFailureMiddleware`). This pins every tool's
/// literal to the marker const — drift between them fails here rather than
/// silently letting the agent grind on a doomed call. Args are the minimum
/// needed to reach the `can_act()` check in each tool.
///
/// Needs the module: a build without it has security disabled, so `can_act()`
/// is always true and no tool refuses (`crate::security::switch`).
///
/// `browser_open` is not listed: it no longer gates itself (f8a08f11f8 moved
/// that to the host authorization stage), so a tool-level marker is not its
/// contract.
#[cfg(feature = "security-module")]
#[tokio::test]
async fn readonly_acting_tools_carry_policy_blocked_marker() {
    use crate::security::AutonomyLevel;
    use crate::tools::http_request_tool;
    use tinyagents_harness_tools::fs::filesystem::{ApplyPatchTool, CsvExportTool};
    use tinytools::status::POLICY_BLOCKED_MARKER;

    let tmp = TempDir::new().unwrap();
    let sec = Arc::new(SecurityPolicy {
        autonomy: AutonomyLevel::ReadOnly,
        workspace_dir: tmp.path().to_path_buf(),
        action_dir: tmp.path().to_path_buf(),
        ..SecurityPolicy::default()
    });

    let cases: Vec<(Box<dyn Tool>, serde_json::Value)> = vec![
        (
            Box::new(ApplyPatchTool::new(sec.clone())),
            serde_json::json!({ "edits": [{ "path": "a.txt", "old_string": "x", "new_string": "y" }] }),
        ),
        (
            Box::new(CsvExportTool::new(sec.clone())),
            serde_json::json!({ "data": "col1\nval1", "filename": "x.csv" }),
        ),
        (
            Box::new(http_request_tool(
                &crate::core::runtime::DispatchCtx::ambient(),
                sec.clone(),
                vec![],
                0,
                0,
            )),
            serde_json::json!({ "url": "https://example.com" }),
        ),
    ];

    for (tool, args) in cases {
        let name = tool.name().to_string();
        let out = tool.execute(args).await.unwrap();
        assert!(out.is_error, "{name} should error under read-only autonomy");
        assert!(
            out.output().contains(POLICY_BLOCKED_MARKER),
            "{name} read-only block must carry {POLICY_BLOCKED_MARKER}, got: {}",
            out.output()
        );
    }
}

#[tokio::test]
async fn productivity_tools_are_registered() {
    let tmp = TempDir::new().unwrap();
    let names = tool_names(&expansion_tools_for(&tmp).await);
    assert_contains_all(&names, PRODUCTIVITY_TOOLS);
}

#[tokio::test]
async fn productivity_default_off_tools_are_filtered_when_not_opted_in() {
    let tmp = TempDir::new().unwrap();
    let mut tools = expansion_tools_for(&tmp).await;
    filter_tools_by_user_preference(&mut tools, &switched_on(&["file_read"]));
    let names = tool_names(&tools);
    for off in PRODUCTIVITY_DEFAULT_OFF {
        assert!(
            !names.iter().any(|n| n == off),
            "default-off tool `{off}` must be filtered out when not opted in; got: {names:?}"
        );
    }
    for on in PRODUCTIVITY_ALWAYS_ON {
        assert!(
            names.iter().any(|n| n == on),
            "always-on tool `{on}` must be retained regardless of preferences"
        );
    }
}

#[tokio::test]
async fn productivity_default_off_tools_retained_when_opted_in() {
    let tmp = TempDir::new().unwrap();
    let mut tools = expansion_tools_for(&tmp).await;
    filter_tools_by_user_preference(
        &mut tools,
        &switched_on(&["todo_destructive", "task_source_manage", "artifact_delete"]),
    );
    let names = tool_names(&tools);
    for on in PRODUCTIVITY_DEFAULT_OFF {
        assert!(
            names.iter().any(|n| n == on),
            "opted-in tool `{on}` must be retained; got: {names:?}"
        );
    }
}

#[tokio::test]
async fn artifacts_created_through_the_registry_are_listed() {
    let tmp = TempDir::new().unwrap();
    let tools = expansion_tools_for(&tmp).await;
    let created = find_tool(&tools, "create_artifact")
        .execute(serde_json::json!({ "kind": "markdown", "title": "Notes", "body": "# hi" }))
        .await
        .expect("create_artifact execute");
    assert!(!created.is_error, "{}", created.output_for_llm(false));

    let out = find_tool(&tools, "list_artifacts")
        .execute(serde_json::json!({}))
        .await
        .expect("list_artifacts execute");
    let body = out.output_for_llm(false);
    assert!(
        body.contains("\"title\":\"Notes\""),
        "listing missing the artifact: {body}"
    );
}

#[tokio::test]
async fn knowledge_tools_are_registered() {
    let tmp = TempDir::new().unwrap();
    let names = tool_names(&expansion_tools_for(&tmp).await);

    let mut expected_tools: Vec<&str> = Vec::new();

    // Add gated tools only when their feature is enabled. All of these —
    // list/describe/read_resource/recent_runs/read_run_log,
    // install_workflow_from_url, uninstall_workflow, and create_skill — are
    // registered under `#[cfg(feature = "skills")]` in ops.rs (skill/workflow
    // metadata + registry tools), not `flows`.
    if cfg!(feature = "skills") {
        expected_tools.extend(&[
            "list_workflows",
            "describe_workflow",
            "read_workflow_resource",
            "list_workflow_runs",
            "read_workflow_run_log",
            "install_workflow_from_url",
            "uninstall_workflow",
            "create_skill",
        ]);
    }

    assert_contains_all(&names, &expected_tools);

    // Verify that gated tools are absent when their feature is off
    if !cfg!(feature = "skills") {
        let skill_tools = [
            "create_skill",
            "list_workflows",
            "describe_workflow",
            "read_workflow_resource",
            "list_workflow_runs",
            "read_workflow_run_log",
            "install_workflow_from_url",
            "uninstall_workflow",
        ];
        for tool in &skill_tools {
            assert!(
                !names.iter().any(|n| n == tool),
                "{} should be absent when skills feature is off",
                tool
            );
        }
    }
}

#[tokio::test]
async fn knowledge_default_off_tools_are_filtered_when_not_opted_in() {
    let tmp = TempDir::new().unwrap();
    let mut tools = expansion_tools_for(&tmp).await;
    filter_tools_by_user_preference(&mut tools, &switched_on(&["file_read"]));
    let names = tool_names(&tools);
    let off_tools = knowledge_default_off();
    for off in &off_tools {
        assert!(
            !names.iter().any(|n| n == off),
            "default-off tool `{off}` must be filtered out when not opted in; got: {names:?}"
        );
    }
    let on_tools = knowledge_always_on();
    for on in &on_tools {
        assert!(
            names.iter().any(|n| n == on),
            "always-on tool `{on}` must be retained regardless of preferences"
        );
    }
}

#[tokio::test]
async fn knowledge_default_off_tools_retained_when_opted_in() {
    let tmp = TempDir::new().unwrap();
    let mut tools = expansion_tools_for(&tmp).await;
    filter_tools_by_user_preference(&mut tools, &switched_on(&["workflow_manage"]));
    let names = tool_names(&tools);
    let off_tools = knowledge_default_off();
    for on in &off_tools {
        assert!(
            names.iter().any(|n| n == on),
            "opted-in tool `{on}` must be retained; got: {names:?}"
        );
    }
}

#[tokio::test]
async fn system_tools_are_registered() {
    let tmp = TempDir::new().unwrap();
    let names = tool_names(&expansion_tools_for(&tmp).await);
    assert_contains_all(&names, SYSTEM_TOOLS);
}

#[tokio::test]
async fn system_default_off_tools_are_filtered_when_not_opted_in() {
    let tmp = TempDir::new().unwrap();
    let mut tools = expansion_tools_for(&tmp).await;
    filter_tools_by_user_preference(&mut tools, &switched_on(&["file_read"]));
    let names = tool_names(&tools);
    for off in SYSTEM_DEFAULT_OFF {
        assert!(
            !names.iter().any(|n| n == off),
            "default-off tool `{off}` must be filtered out when not opted in; got: {names:?}"
        );
    }
    for on in SYSTEM_ALWAYS_ON {
        assert!(
            names.iter().any(|n| n == on),
            "always-on tool `{on}` must be retained regardless of preferences"
        );
    }
}

#[tokio::test]
async fn system_default_off_tools_retained_when_opted_in() {
    let tmp = TempDir::new().unwrap();
    let mut tools = expansion_tools_for(&tmp).await;
    filter_tools_by_user_preference(&mut tools, &switched_on(&["service_lifecycle"]));
    let names = tool_names(&tools);
    for on in SYSTEM_DEFAULT_OFF {
        assert!(
            names.iter().any(|n| n == on),
            "opted-in tool `{on}` must be retained; got: {names:?}"
        );
    }
}

#[tokio::test]
async fn health_system_info_through_registry() {
    let tmp = TempDir::new().unwrap();
    let tools = expansion_tools_for(&tmp).await;
    let out = find_tool(&tools, "health_system_info")
        .execute(serde_json::json!({}))
        .await
        .expect("health_system_info");
    assert!(out.output_for_llm(false).contains("os"));
}

#[tokio::test]
async fn account_tools_are_registered() {
    let tmp = TempDir::new().unwrap();
    let names = tool_names(&expansion_tools_for(&tmp).await);
    assert_contains_all(&names, ACCOUNT_TOOLS);
}

#[tokio::test]
async fn account_tools_survive_a_narrow_user_preference_set() {
    // None of these is a user-toggleable family, so a preference snapshot that
    // names only `file_read` must leave every one of them advertised. This is
    // the assertion that would catch one of them being quietly added to
    // `TOOL_FAMILIES` as default-OFF.
    let tmp = TempDir::new().unwrap();
    let mut tools = expansion_tools_for(&tmp).await;
    filter_tools_by_user_preference(&mut tools, &switched_on(&["file_read"]));
    let names = tool_names(&tools);
    for on in ACCOUNT_TOOLS {
        assert!(
            names.iter().any(|n| n == on),
            "always-on tool `{on}` must be retained regardless of preferences; got: {names:?}"
        );
    }
}

#[tokio::test]
async fn desktop_tools_are_registered() {
    let tmp = TempDir::new().unwrap();
    let names = tool_names(&expansion_tools_for(&tmp).await);
    if !cfg!(feature = "modules") {
        assert!(!names.iter().any(|name| name.starts_with("desktop_")));
        return;
    }
    assert_contains_all(&names, DESKTOP_TOOLS);
    assert!(names.iter().any(|name| name == "desktop_goal"));
    assert!(names.iter().any(|name| name == "desktop_launch"));
    assert!(names.iter().any(|name| name == "desktop_snapshot"));
    assert!(
        !names.iter().any(|name| name == "desktop_act"),
        "raw ref actions must not enter the agent/tool_search registry"
    );
}

#[tokio::test]
async fn desktop_default_off_tools_are_filtered_when_not_opted_in() {
    let tmp = TempDir::new().unwrap();
    let mut tools = expansion_tools_for(&tmp).await;
    filter_tools_by_user_preference(&mut tools, &switched_on(&["file_read"]));
    let names = tool_names(&tools);
    for off in DESKTOP_DEFAULT_OFF {
        assert!(
            !names.iter().any(|n| n == off),
            "default-off tool `{off}` must be filtered out when not opted in; got: {names:?}"
        );
    }
    for on in DESKTOP_ALWAYS_ON {
        assert!(
            names.iter().any(|n| n == on),
            "always-on tool `{on}` must be retained regardless of preferences"
        );
    }
}

#[tokio::test]
async fn desktop_default_off_tools_retained_when_opted_in() {
    let tmp = TempDir::new().unwrap();
    let mut tools = expansion_tools_for(&tmp).await;
    filter_tools_by_user_preference(
        &mut tools,
        &switched_on(&["screen_permissions", "mcp_manage", "workspace_manage"]),
    );
    let names = tool_names(&tools);
    for on in DESKTOP_DEFAULT_OFF {
        assert!(
            names.iter().any(|n| n == on),
            "opted-in tool `{on}` must be retained; got: {names:?}"
        );
    }
}

/// No provider can fetch tasks today (senamakel/openhuman#324), so the full
/// registry must not offer the model a `task_source_*` tool: a source added
/// through one would never ingest anything.
#[tokio::test]
async fn task_source_tools_are_not_offered_while_no_provider_can_fetch() {
    let tmp = TempDir::new().unwrap();
    let names = tool_names(&expansion_tools_for(&tmp).await);
    let offered: Vec<&String> = names
        .iter()
        .filter(|n| n.starts_with("task_source_"))
        .collect();
    assert!(
        offered.is_empty(),
        "task_source tools offered with no fetch-capable provider: {offered:?}"
    );
}
