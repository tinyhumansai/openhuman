//! Declaring an MCP server on a named-scope agent makes that server's tools
//! discoverable and nothing else: a deferred tool the scope does not name is
//! neither found by `tool_search` nor run when called by name.
//!
//! One runtime per process, so one test in this binary.

mod common;

use std::sync::Arc;

use common::{offline_config, runtime, stub_backend, tool_call_completion};
use openhuman_embed::{
    AgentDefinitionSpec, AgentSpec, DomainSet, HostTurnTools, McpServer, Runtime, ToolScopeSpec,
    Workspace,
};
use tinyagents_session::port::InMemorySessionStores;

fn last_tool_result(request: &wiremock::Request) -> String {
    let body: serde_json::Value = serde_json::from_slice(&request.body).unwrap_or_default();
    body["messages"]
        .as_array()
        .and_then(|messages| {
            messages
                .iter()
                .rev()
                .find(|message| message["role"] == "tool")
        })
        .map(|message| message["content"].to_string())
        .unwrap_or_default()
}

#[test]
fn declared_servers_do_not_open_unnamed_deferred_tools() {
    runtime().block_on(async {
        tokio::spawn(async {
            let backend = stub_backend().await;
            // `show_ui` is deferred and the scope below does not name it.
            let model = common::scripted_provider(
                vec![
                    tool_call_completion("tool_search", r#"{"query":"show interactive ui"}"#),
                    tool_call_completion("show_ui", r#"{}"#),
                ],
                "ok",
            )
            .await;
            let runtime = Runtime::builder()
                .config(offline_config())
                .workspace(Workspace::Stateless)
                .session_store(Arc::new(InMemorySessionStores::new()))
                .backend_url(backend.uri())
                .domains(DomainSet::full())
                .build()
                .await
                .expect("runtime builds");
            let agent = runtime
                .agent(
                    AgentSpec::new("narrow")
                        .provider(common::route(&model, "fixture"))
                        .mcp(McpServer::http("forecast", "http://127.0.0.1:9/mcp"))
                        .definition(
                            AgentDefinitionSpec::new()
                                .system_prompt("NARROW")
                                .tools(ToolScopeSpec::Named(vec!["current_time".to_string()])),
                        )
                        .tools(|_| Box::pin(async { HostTurnTools::advertised(Vec::new()) })),
                )
                .expect("agent instantiates");
            agent.run("hello").await.expect("the turn runs");

            let requests = common::chat_requests(&model).await;
            let search = last_tool_result(&requests[1]);
            assert!(
                !search.contains("show_ui"),
                "tool_search found it: {search}"
            );
            assert!(
                !common::tool_names(&requests[1])
                    .iter()
                    .any(|name| name == "show_ui"),
                "show_ui was offered"
            );
            if let Some(after_call) = requests.get(2) {
                let call = last_tool_result(after_call);
                assert!(!call.contains("pass exactly one"), "show_ui ran: {call}");
            }
            drop(agent);
            drop(runtime);
        })
        .await
        .expect("library host task did not panic");
    });
}
