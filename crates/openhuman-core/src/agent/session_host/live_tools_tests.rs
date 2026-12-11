use super::*;

#[test]
fn exposes_durable_visible_tools_and_policy() {
    let root = tempfile::tempdir().unwrap();
    let model = Arc::new(tinyagents_harness::testkit::ScriptedModel::replies(vec![
        "ok",
    ]));
    let chat_model: Arc<dyn tinyinference_llm::model::ChatModel<()>> = model;
    let mut host = crate::agent::SessionHostBuilder::new()
        .model_name("test-model".to_string())
        .chat_model(chat_model)
        .tools(Vec::new())
        .workspace_dir(root.path().join("workspace"))
        .action_dir(root.path().to_path_buf())
        .tool_dispatcher(Box::new(tinytools_agent::dialect::NativeDialect))
        .build()
        .expect("session build");
    let surface = host.live_tool_surface();
    assert_eq!(surface.tool_sets.len(), 1);
    assert!(surface.allowed.is_empty());
    assert!(surface.tool_policy.is_some());
    assert!(!surface.has_thread);
    host.set_thread_id(Some("t1"));
    assert!(host.live_tool_surface().has_thread);
    let _ = host.live_workspace_descriptor();
}

#[test]
fn a_session_without_a_recorded_policy_rebuilds_it_from_its_settings() {
    let mut config = crate::config::Config::default();
    config.autonomy.enabled = true;
    config.autonomy.level = crate::security::AutonomyLevel::ReadOnly;
    let rebuilt = policy_from_settings(Some(&config));
    assert_eq!(rebuilt.autonomy, crate::security::AutonomyLevel::ReadOnly);
    assert!(rebuilt.enabled);

    let defaults = crate::config::Config::default();
    let from_defaults = policy_from_settings(None);
    assert_eq!(from_defaults.autonomy, defaults.autonomy.level);
    assert_eq!(from_defaults.enabled, defaults.autonomy.enabled);
}

#[test]
fn the_live_surface_carries_the_policy_the_tools_were_built_with() {
    let root = tempfile::tempdir().unwrap();
    let model = Arc::new(tinyagents_harness::testkit::ScriptedModel::replies(vec![
        "ok",
    ]));
    let chat_model: Arc<dyn tinyinference_llm::model::ChatModel<()>> = model;
    let policy = Arc::new(crate::security::SecurityPolicy::default());
    let mut host = crate::agent::SessionHostBuilder::new()
        .model_name("test-model".to_string())
        .chat_model(chat_model)
        .tools(Vec::new())
        .workspace_dir(root.path().join("workspace"))
        .action_dir(root.path().to_path_buf())
        .tool_dispatcher(Box::new(tinytools_agent::dialect::NativeDialect))
        .security_policy(Arc::clone(&policy))
        .build()
        .expect("session build");
    // A host with no hosted base still hands over the tools' own policy.
    host.hosted_base = None;
    assert!(Arc::ptr_eq(
        &host.live_tool_surface().security_policy,
        &policy
    ));
}
