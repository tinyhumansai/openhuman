use super::*;

#[cfg(feature = "mcp")]
#[tokio::test]
async fn connected_mcp_actions_enter_search_and_leave_on_disconnect() {
    crate::agent_registry::host_definition::AgentDefinitionRegistry::init_global_builtins()
        .expect("builtin definitions");
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut config = crate::config::Config {
        workspace_dir: tmp.path().join("workspace"),
        action_dir: tmp.path().join("workspace"),
        config_path: tmp.path().join("config.toml"),
        ..Default::default()
    };
    config.secrets.encrypt = false;
    crate::agent::session_host::test_support::install_managed_model_fixture(&config).await;
    let mut host = crate::agent::OpenHumanSessionHost::from_config_for_agent(
        &crate::core::runtime::DispatchCtx::ambient(),
        &config,
        "orchestrator",
    )
    .await
    .expect("orchestrator");
    host.ensure_runtime_session().expect("runtime session");
    let prelude = host
        .runtime_state
        .lock()
        .expect("runtime state")
        .prelude
        .clone()
        .expect("prelude");
    prelude
        .mutable
        .lock()
        .expect("prelude state")
        .mcp_tools
        .connected = vec![tinymcp_bus::McpToolPresentation {
        name: "mcp_weather_forecast_abc123".into(),
        legacy_name: "mcp_forecast_legacy".into(),
        server_id: "server-1".into(),
        remote_name: "forecast".into(),
        family: "example/weather".into(),
        description: "Weather forecast".into(),
        parameters: serde_json::json!({"type":"object","properties":{}}),
        deferred: true,
        tags: vec!["mcp.server:example/weather".into()],
    }];

    let action = "mcp_weather_forecast_abc123".to_string();
    prelude.refresh_delegation_tool_surface().unwrap();
    assert!(synthesized_tool_names(&prelude).contains(&action));
    {
        let surface = prelude.tool_surface.lock().expect("tool surface");
        assert!(surface.deferred_tool_names.contains(&action));
        assert!(!surface.visible_tool_names.contains(&action));
    }

    prelude
        .mutable
        .lock()
        .expect("prelude state")
        .mcp_tools
        .connected
        .clear();
    prelude.refresh_delegation_tool_surface().unwrap();
    assert!(!synthesized_tool_names(&prelude).contains(&action));
    assert!(!prelude
        .tool_surface
        .lock()
        .expect("tool surface")
        .deferred_tool_names
        .contains(&action));
}

#[cfg(feature = "mcp")]
#[tokio::test]
async fn resumed_mcp_snapshot_survives_a_cold_catalog_and_keeps_its_frozen_spec() {
    crate::agent_registry::host_definition::AgentDefinitionRegistry::init_global_builtins()
        .expect("builtin definitions");
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut config = crate::config::Config {
        workspace_dir: tmp.path().join("workspace"),
        action_dir: tmp.path().join("workspace"),
        config_path: tmp.path().join("config.toml"),
        ..Default::default()
    };
    config.secrets.encrypt = false;
    crate::agent::session_host::test_support::install_managed_model_fixture(&config).await;
    let mut host = crate::agent::OpenHumanSessionHost::from_config_for_agent(
        &crate::core::runtime::DispatchCtx::ambient(),
        &config,
        "orchestrator",
    )
    .await
    .expect("orchestrator");
    host.ensure_runtime_session().expect("runtime session");
    let prelude = host
        .runtime_state
        .lock()
        .expect("runtime state")
        .prelude
        .clone()
        .expect("prelude");

    let name = "mcp_weather_forecast_abc123";
    let mut recorded_spec = spec(name);
    recorded_spec.description = "frozen MCP description".into();
    recorded_spec.parameters = serde_json::json!({"type":"object","frozen":true});
    let recorded = ToolSnapshot::new(vec![recorded_spec.clone()]).expect("recorded snapshot");
    prelude.adopt_recorded_tools(Some(&recorded));
    prelude
        .refresh_delegation_tool_surface()
        .expect("cold refresh");

    let cold = prelude
        .prepare(false)
        .await
        .expect("prepared cold surface")
        .tools
        .expect("cold tool snapshot");
    let (cold_with_recorded, retained) = cold
        .with_retained(&recorded)
        .expect("retain the transcript declaration");
    assert_eq!(retained, 1, "the cold catalog supplied no MCP executor");
    let cold_spec = cold_with_recorded
        .specs()
        .iter()
        .find(|spec| spec.name == name)
        .expect("recorded MCP name survives the cold catalog");
    assert_eq!(
        serde_json::to_value(cold_spec).expect("serialize restored declaration"),
        serde_json::to_value(&recorded_spec).expect("serialize frozen declaration")
    );

    prelude
        .mutable
        .lock()
        .expect("prelude state")
        .mcp_tools
        .connected = vec![tinymcp_bus::McpToolPresentation {
        name: name.into(),
        legacy_name: "mcp_forecast_legacy".into(),
        server_id: "server-1".into(),
        remote_name: "forecast".into(),
        family: "example/weather".into(),
        description: "changed current catalog description".into(),
        parameters: serde_json::json!({"type":"object","current":true}),
        deferred: true,
        tags: vec!["mcp.server_id:server-1".into()],
    }];
    prelude
        .refresh_delegation_tool_surface()
        .expect("refresh from recovered catalog");
    let recovered = prelude
        .prepare(false)
        .await
        .expect("prepared recovered surface")
        .tools
        .expect("recovered tool snapshot");
    let recovered_spec = recovered
        .specs()
        .iter()
        .find(|spec| spec.name == name)
        .expect("recorded MCP name remains present");
    assert_eq!(
        serde_json::to_value(recovered_spec).expect("serialize restored declaration"),
        serde_json::to_value(&recorded_spec).expect("serialize frozen declaration")
    );
}

/// A configured static MCP tool of the `weather` server.
#[cfg(feature = "mcp")]
fn configured_presentation(name: &str, deferred: bool) -> tinymcp_bus::McpToolPresentation {
    tinymcp_bus::McpToolPresentation {
        name: name.into(),
        legacy_name: format!("{name}_legacy"),
        server_id: "weather".into(),
        remote_name: name.into(),
        family: "weather".into(),
        description: "Read the forecast".into(),
        parameters: serde_json::json!({"type":"object","properties":{}}),
        deferred,
        tags: vec!["server:weather".into()],
    }
}

/// The prelude of an `agent` session on a config with the `weather` MCP
/// server and two custom agents: `listed_mcp_helper` names one of its tools,
/// `discovery_mcp_helper` names only `tool_search`.
#[cfg(feature = "mcp")]
async fn prelude_on_weather_config(
    agent: &str,
    tmp: &tempfile::TempDir,
) -> crate::agent::session_host::runtime_session::OpenHumanTurnPrelude {
    crate::agent_registry::host_definition::AgentDefinitionRegistry::init_global_builtins()
        .expect("builtin definitions");
    let mut config = crate::config::Config {
        workspace_dir: tmp.path().join("workspace"),
        action_dir: tmp.path().join("workspace"),
        config_path: tmp.path().join("config.toml"),
        ..Default::default()
    };
    config.secrets.encrypt = false;
    config
        .mcp_client
        .servers
        .push(crate::config::McpServerConfig {
            server: tinymcp_bus::McpServerConfig {
                name: "weather".into(),
                endpoint: "https://example.test/mcp".into(),
                ..Default::default()
            },
            ..Default::default()
        });
    for (id, allowlist) in [
        ("listed_mcp_helper", "mcp_weather_forecast"),
        ("discovery_mcp_helper", "tool_search"),
    ] {
        config
            .agent_registry
            .entries
            .push(crate::agent_registry::types::AgentRegistryEntry {
                id: id.into(),
                name: id.into(),
                description: format!("Use {id} for testing."),
                source: crate::agent_registry::types::AgentRegistrySource::Custom,
                enabled: true,
                model: None,
                system_prompt: None,
                tool_allowlist: vec![allowlist.into()],
                tool_denylist: Vec::new(),
                tool_rules: None,
                subagents: Default::default(),
                tags: Vec::new(),
                metadata: serde_json::Value::Null,
            });
    }
    crate::agent::session_host::test_support::install_managed_model_fixture(&config).await;
    let mut host = crate::agent::OpenHumanSessionHost::from_config_for_agent(
        &crate::core::runtime::DispatchCtx::ambient(),
        &config,
        agent,
    )
    .await
    .unwrap_or_else(|error| panic!("{agent}: {error}"));
    host.ensure_runtime_session().expect("runtime session");
    let prelude = host
        .runtime_state
        .lock()
        .expect("runtime state")
        .prelude
        .clone()
        .expect("prelude");
    prelude
}

/// The configured MCP tools that reach the prelude's surface after a
/// turn-boundary refresh: executable (a registered or synthesized tool),
/// advertised (visible) or reachable through `tool_search` (deferred).
/// `mcp_weather_forecast` is a direct tool, `mcp_weather_alerts` a deferred one.
#[cfg(feature = "mcp")]
fn configured_mcp_on_surface(
    prelude: &crate::agent::session_host::runtime_session::OpenHumanTurnPrelude,
) -> Vec<String> {
    prelude
        .mutable
        .lock()
        .expect("prelude state")
        .mcp_tools
        .configured = vec![
        configured_presentation("mcp_weather_forecast", false),
        configured_presentation("mcp_weather_alerts", true),
    ];
    prelude.refresh_delegation_tool_surface().expect("refresh");
    let synthesized = synthesized_tool_names(prelude);
    let surface = prelude.tool_surface.lock().expect("tool surface");
    let executable = |name: &str| {
        surface.tools.iter().any(|tool| tool.name() == name)
            || surface
                .synthesized_tools
                .iter()
                .any(|tool| tool.name() == name)
    };
    let mut found: Vec<String> = ["mcp_weather_forecast", "mcp_weather_alerts"]
        .into_iter()
        .filter(|name| {
            executable(*name)
                || synthesized.contains(*name)
                || surface.visible_tool_names.contains(*name)
                || surface.deferred_tool_names.contains(*name)
        })
        .map(str::to_string)
        .collect();
    found.sort();
    found
}

#[cfg(feature = "mcp")]
#[tokio::test]
async fn configured_mcp_tools_follow_each_agents_tool_belt() {
    let both = vec![
        "mcp_weather_alerts".to_string(),
        "mcp_weather_forecast".to_string(),
    ];
    for (agent, expected) in [
        // `named = []`: no tools.
        ("summarizer", Vec::new()),
        // A read-only definition.
        ("trigger_triage", Vec::new()),
        // A named belt that lists the direct tool and not `tool_search`: the
        // deferred one is not reachable by any path.
        (
            "listed_mcp_helper",
            vec!["mcp_weather_forecast".to_string()],
        ),
        // A named belt with `tool_search` reaches the deferred one only.
        (
            "discovery_mcp_helper",
            vec!["mcp_weather_alerts".to_string()],
        ),
        // The connected-MCP opt-in takes every configured tool.
        ("orchestrator", both.clone()),
    ] {
        let tmp = tempfile::tempdir().expect("tempdir");
        let prelude = prelude_on_weather_config(agent, &tmp).await;
        assert_eq!(configured_mcp_on_surface(&prelude), expected, "{agent}");
    }

    // A session without a target definition keeps every configured tool.
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut prelude = prelude_on_weather_config("summarizer", &tmp).await;
    prelude.definition = None;
    assert_eq!(configured_mcp_on_surface(&prelude), both, "no definition");
}

#[cfg(feature = "mcp")]
#[tokio::test]
async fn a_read_only_definition_takes_no_connected_mcp_tools() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let mut prelude = prelude_on_weather_config("orchestrator", &tmp).await;
    let mut read_only = prelude
        .definition
        .as_deref()
        .cloned()
        .expect("orchestrator definition");
    assert!(read_only.extensions.searches_connected_mcp);
    read_only.sandbox_mode = tinyagents_definition::SandboxMode::ReadOnly;
    prelude.definition = Some(std::sync::Arc::new(read_only));
    // The same connected tool the orchestrator takes in
    // `connected_mcp_actions_enter_search_and_leave_on_disconnect`.
    prelude
        .mutable
        .lock()
        .expect("prelude state")
        .mcp_tools
        .connected = vec![tinymcp_bus::McpToolPresentation {
        name: "mcp_weather_radar".into(),
        legacy_name: "mcp_radar_legacy".into(),
        server_id: "server-1".into(),
        remote_name: "radar".into(),
        family: "example/weather".into(),
        description: "Weather radar".into(),
        parameters: serde_json::json!({"type":"object","properties":{}}),
        deferred: true,
        tags: vec!["mcp.server:example/weather".into()],
    }];
    prelude.refresh_delegation_tool_surface().expect("refresh");
    assert!(!synthesized_tool_names(&prelude).contains("mcp_weather_radar"));
    let surface = prelude.tool_surface.lock().expect("tool surface");
    assert!(!surface.visible_tool_names.contains("mcp_weather_radar"));
    assert!(!surface.deferred_tool_names.contains("mcp_weather_radar"));
}
