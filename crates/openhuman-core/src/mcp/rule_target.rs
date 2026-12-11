//! The module-prepared tool a dispatcher call reaches, as a tool-rule subject.

use tinymcp_bus::{McpToolPresentation, McpToolSourceSpec};
use tinytools::{PermissionLevel, ToolCategory, ToolSubject};

use crate::mcp::module_client::McpConfiguredClient;

/// Prepares `source`, which names one tool, and returns that tool's
/// presentation.
pub(crate) async fn prepare_one_tool(
    client: &McpConfiguredClient,
    source: McpToolSourceSpec,
) -> anyhow::Result<McpToolPresentation> {
    let server_id = source.server_id.clone();
    let tool = source.tools.first().map(|tool| tool.name.clone());
    client
        .prepare_agent_tools(tinymcp_bus::PrepareAgentToolsRequest {
            sources: vec![source],
        })
        .await
        .map_err(|_| anyhow::anyhow!("TinyMCP target preparation failed"))?
        .into_iter()
        .find(|presentation| {
            presentation.server_id == server_id && Some(&presentation.remote_name) == tool.as_ref()
        })
        .ok_or_else(|| anyhow::anyhow!("TinyMCP target could not be prepared"))
}

/// The rule subject of a module-prepared MCP tool.
pub(crate) fn presentation_subject(presentation: &McpToolPresentation) -> ToolSubject {
    let mut subject = ToolSubject::named(&presentation.name)
        .with_family(&presentation.family)
        .with_permission(PermissionLevel::Execute);
    for tag in &presentation.tags {
        subject = subject.with_tag(tag);
    }
    subject.category = Some(ToolCategory::Workflow);
    subject
}
