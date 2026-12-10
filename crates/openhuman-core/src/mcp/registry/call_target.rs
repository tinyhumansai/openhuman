//! The installed tool an `mcp_registry_tool_call` reaches, described as its
//! per-tool adapter is so tool rules written for it apply through the
//! dispatcher.

use serde_json::Value;
use tinytools::{IndirectCall, PermissionLevel, ToolCategory, ToolSubject};

use crate::config::Config;
use crate::mcp::module_client::McpConfiguredClient;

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
        .ok_or_else(|| anyhow::anyhow!("MCP server is not installed"))?;
    let client = McpConfiguredClient::for_config(config)
        .map_err(|_| anyhow::anyhow!("MCP module is unavailable"))?;
    let presentation = client
        .prepare_agent_tools(tinymcp_bus::PrepareAgentToolsRequest {
            sources: vec![tinymcp_bus::McpToolSourceSpec {
                server_id: server.server_id.clone(),
                label: server.qualified_name.clone(),
                family: server.qualified_name,
                display_name: server.display_name,
                tools: vec![tinymcp_bus::McpTool::new(tool_name)],
                default_exposure: tinymcp_bus::McpToolExposure::Deferred,
                direct_tools: Vec::new(),
            }],
        })
        .await
        .map_err(|_| anyhow::anyhow!("MCP target preparation failed"))?
        .into_iter()
        .find(|presentation| {
            presentation.server_id == server_id && presentation.remote_name == tool_name
        })
        .ok_or_else(|| anyhow::anyhow!("MCP target could not be prepared"))?;
    let mut target = ToolSubject::named(presentation.name)
        .with_family(presentation.family)
        .with_permission(PermissionLevel::Execute);
    for tag in presentation.tags {
        target = target.with_tag(tag);
    }
    target.category = Some(ToolCategory::Workflow);
    let arguments = client
        .normalize_tool_arguments(arguments)
        .await
        .map_err(|_| anyhow::anyhow!("invalid tool arguments"))?;
    tracing::debug!(
        server_id,
        tool_name,
        "[mcp] registry tool call target resolved"
    );
    Ok(Some(
        IndirectCall::new(target).with_arguments(Value::Object(arguments)),
    ))
}

#[cfg(test)]
#[path = "call_target_tests.rs"]
mod tests;
