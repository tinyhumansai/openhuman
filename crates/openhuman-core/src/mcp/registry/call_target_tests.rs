use super::*;

use std::sync::Arc;

use async_trait::async_trait;
use serde_json::{json, Value};
use tinybus::module::ModuleCallError;
use tinymcp_bus::{
    ConnectedServerOverview, McpToolPresentation, OpenConfiguredResponse, PrepareAgentToolsRequest,
    ServerArgumentsValidation, TransitionStatus, ValidateServerArgumentsRequest,
};
use tinytools::Tool;

use crate::config::Config;
use crate::mcp::module_client::{McpConfiguredClient, McpModulePort};
use crate::mcp::registry::tools::McpRegistryToolCallTool;

struct InstalledPort;

#[async_trait]
impl McpModulePort for InstalledPort {
    async fn open_configured(
        &self,
        _: &str,
        _: &tinymcp_bus::McpClientConfig,
    ) -> Result<OpenConfiguredResponse, ModuleCallError> {
        Ok(OpenConfiguredResponse {
            object_path: "/test/mcp".to_owned(),
            transition_id: "open-test".to_owned(),
        })
    }

    async fn close(&self, _: &str) -> Result<Option<String>, ModuleCallError> {
        Ok(None)
    }

    async fn transition_status(&self, _: &str) -> Result<TransitionStatus, ModuleCallError> {
        Ok(TransitionStatus::Complete)
    }

    async fn call_object(
        &self,
        _: &str,
        member: &str,
        _: Value,
        _: bool,
    ) -> Result<Value, ModuleCallError> {
        if member != tinymcp_bus::names::methods::CACHED_OVERVIEW {
            return Err(ModuleCallError::IncompatibleContract);
        }
        serde_json::to_value(vec![ConnectedServerOverview {
            server_id: "srv-1".to_owned(),
            qualified_name: "acme/docs".to_owned(),
            display_name: "Docs".to_owned(),
            description: None,
            instructions: None,
            tools: vec![tinymcp_bus::McpTool::new("whoami")],
        }])
        .map_err(|_| ModuleCallError::ModuleFault)
    }

    async fn prepare_agent_tools(
        &self,
        request: PrepareAgentToolsRequest,
    ) -> Result<Vec<McpToolPresentation>, ModuleCallError> {
        Ok(request
            .sources
            .into_iter()
            .flat_map(|source| {
                source
                    .tools
                    .into_iter()
                    .map(move |tool| McpToolPresentation {
                        name: format!(
                            "mcp_{}_{}_{}",
                            source.label.replace('/', "_"),
                            tool.name,
                            source.server_id
                        ),
                        legacy_name: format!("legacy_{}", tool.name),
                        server_id: source.server_id.clone(),
                        remote_name: tool.name.clone(),
                        family: source.family.clone(),
                        description: String::new(),
                        parameters: Value::Null,
                        deferred: !source.direct_tools.contains(&tool.name)
                            && source.default_exposure != tinymcp_bus::McpToolExposure::Direct,
                        tags: vec![
                            format!("mcp.server:{}", source.family),
                            format!("mcp.server_id:{}", source.server_id),
                            format!("mcp.tool:{}", tool.name),
                        ],
                    })
            })
            .collect())
    }

    async fn validate_server_arguments(
        &self,
        _: ValidateServerArgumentsRequest,
    ) -> Result<ServerArgumentsValidation, ModuleCallError> {
        Err(ModuleCallError::IncompatibleContract)
    }

    async fn normalize_tool_arguments(
        &self,
        arguments: Option<Value>,
    ) -> Result<serde_json::Map<String, Value>, ModuleCallError> {
        match arguments.unwrap_or(Value::Null) {
            Value::Null => Ok(serde_json::Map::new()),
            Value::Object(arguments) => Ok(arguments),
            _ => Err(ModuleCallError::ModuleFault),
        }
    }
}

fn registry_call_tool(workspace: &tempfile::TempDir) -> McpRegistryToolCallTool {
    let mut config = Config::default();
    config.workspace_dir = workspace.path().to_path_buf();
    config.modules.enabled = true;
    McpConfiguredClient::install_test_port(&config, Box::new(InstalledPort)).unwrap();
    McpRegistryToolCallTool::new(Arc::new(config))
}

#[tokio::test]
async fn registry_tool_call_reports_the_installed_tool_it_reaches() {
    let workspace = tempfile::tempdir().unwrap();
    let tool = registry_call_tool(&workspace);
    let args = json!({
        "server_id": "srv-1",
        "tool_name": "whoami",
        "arguments": { "query": "status" }
    });

    let call = tool
        .indirect_target_async(&args)
        .await
        .unwrap()
        .expect("the installed tool is the target");
    assert_eq!(call.target.name, "mcp_acme_docs_whoami_srv-1");
    assert_eq!(
        call.target.exposure,
        Some(tinytools::ToolExposure::Deferred)
    );
    assert!(
        call.target
            .side_effects
            .expect("side effects are reported")
            .external_service
    );
    assert_eq!(call.target.family.as_deref(), Some("acme/docs"));
    assert_eq!(
        call.target.tags,
        vec![
            "mcp.server:acme/docs".to_string(),
            "mcp.server_id:srv-1".to_string(),
            "mcp.tool:whoami".to_string(),
        ]
    );
    assert_eq!(call.arguments, Some(json!({ "query": "status" })));

    for matcher in [
        tinytools::ToolMatcher {
            tags: Some(tinytools::Patterns::one("mcp.tool:whoami")),
            ..Default::default()
        },
        tinytools::ToolMatcher {
            exposure: Some(vec![tinytools::ToolExposure::Deferred]),
            side_effects: Some(vec![tinytools::SideEffect::ExternalService]),
            ..Default::default()
        },
    ] {
        let deny = crate::tools::rules::single_rule_set(
            tinytools::ToolRule::new(tinytools::RuleEffect::Deny).matching(matcher),
        );
        let decision = deny
            .evaluate_call_async(&tool, &tinytools::RuleContext::new(), &args)
            .await
            .unwrap();
        assert!(!decision.callable);
    }
}

#[tokio::test]
async fn registry_tool_call_target_fails_closed_for_an_unknown_server() {
    let workspace = tempfile::tempdir().unwrap();
    let tool = registry_call_tool(&workspace);
    let target = tool
        .indirect_target_async(&json!({
            "server_id": "srv-missing",
            "tool_name": "whoami",
            "arguments": {}
        }))
        .await;
    assert_eq!(
        target.unwrap_err().to_string(),
        "MCP server is not installed"
    );
}
