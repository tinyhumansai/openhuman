//! The installed tool an `mcp_registry_tool_call` reaches, as a rule target.

use serde_json::Value;
use tinytools::{IndirectCall, ToolExposure, ToolSideEffects};

use crate::config::Config;
use crate::mcp::module_client::McpConfiguredClient;
use crate::mcp::rule_target::{prepare_one_tool, presentation_subject};

pub(super) async fn installed_tool_target(
    config: &Config,
    server_id: &str,
    tool_name: &str,
    arguments: Option<Value>,
) -> anyhow::Result<Option<IndirectCall>> {
    let server = super::connections::cached_overview_for_config(config)
        .await
        .into_iter()
        .find(|server| server.server_id == server_id)
        .ok_or_else(|| {
            tracing::debug!(
                server_id,
                tool_name,
                "[mcp] call target: server not installed"
            );
            anyhow::anyhow!("MCP server is not installed")
        })?;
    let client = McpConfiguredClient::for_config(config).map_err(|error| {
        tracing::debug!(
            ?error,
            server_id,
            tool_name,
            "[mcp] call target: module unavailable"
        );
        anyhow::anyhow!("MCP module is unavailable")
    })?;
    let presentation = prepare_one_tool(
        &client,
        tinymcp_bus::McpToolSourceSpec {
            server_id: server.server_id,
            label: server.qualified_name.clone(),
            family: server.qualified_name,
            display_name: server.display_name,
            tools: vec![tinymcp_bus::McpTool::new(tool_name)],
            default_exposure: tinymcp_bus::McpToolExposure::Deferred,
            direct_tools: Vec::new(),
        },
    )
    .await
    .inspect_err(|error| {
        tracing::debug!(
            ?error,
            server_id,
            tool_name,
            "[mcp] call target: tool preparation failed"
        );
    })?;
    let mut target = presentation_subject(&presentation);
    target.exposure = Some(if presentation.deferred {
        ToolExposure::Deferred
    } else {
        ToolExposure::Direct
    });
    target.side_effects = Some(ToolSideEffects {
        external_service: true,
        ..ToolSideEffects::default()
    });
    let arguments = client
        .normalize_tool_arguments(arguments)
        .await
        .map_err(|error| {
            tracing::debug!(
                ?error,
                server_id,
                tool_name,
                "[mcp] call target: arguments rejected"
            );
            anyhow::anyhow!("invalid tool arguments")
        })?;
    tracing::debug!(
        server_id,
        tool_name,
        deferred = presentation.deferred,
        "[mcp] call target resolved"
    );
    Ok(Some(
        IndirectCall::new(target).with_arguments(Value::Object(arguments)),
    ))
}

#[cfg(test)]
#[path = "call_target_tests.rs"]
mod tests;
