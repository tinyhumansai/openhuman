use super::*;

#[test]
fn host_tool_errors_keep_their_category_and_diagnostic() {
    assert_eq!(
        reply_error(ToolCallError::InvalidParams(
            "argument was empty".to_owned()
        )),
        ServerHostReply::InvalidParams {
            message: "argument was empty".to_owned()
        }
    );
    assert_eq!(
        reply_error(ToolCallError::Internal("provider setup failed".to_owned())),
        ServerHostReply::Internal {
            message: "provider setup failed".to_owned()
        }
    );
    assert_eq!(
        reply_error(ToolCallError::ResourceNotFound("unknown uri".to_owned())),
        ServerHostReply::ResourceNotFound {
            message: "unknown uri".to_owned()
        }
    );
}

async fn listed_tool_names(headers: Map<String, Value>) -> Vec<String> {
    let reply = dispatch(
        DispatchCtx::ambient(),
        ServerHostCall::ListTools {
            source_type: "mcp:test".to_owned(),
            headers,
        },
    )
    .await;
    let ServerHostReply::Success { value } = reply else {
        panic!("tools/list failed: {reply:?}");
    };
    value
        .as_array()
        .expect("tool list")
        .iter()
        .map(|tool| tool["name"].as_str().expect("tool name").to_owned())
        .collect()
}

#[tokio::test]
async fn read_only_caller_is_listed_only_read_only_tools() {
    let _env_lock = crate::config::TEST_ENV_LOCK.lock().await;
    let tmp = tempfile::tempdir().expect("tempdir");
    unsafe {
        std::env::set_var("OPENHUMAN_WORKSPACE", tmp.path());
    }

    let full = listed_tool_names(Map::new()).await;
    let mut headers = Map::new();
    headers.insert(
        HEADER_CALLER.to_owned(),
        Value::String(CALLER_READ_ONLY.to_owned()),
    );
    let read_only = listed_tool_names(headers).await;
    let declared_read_only = tools::list_tool_specs(&DispatchCtx::ambient())
        .await
        .into_iter()
        .filter(tools::McpToolSpec::is_read_only)
        .map(|spec| spec.name)
        .collect::<Vec<_>>();

    unsafe {
        std::env::remove_var("OPENHUMAN_WORKSPACE");
    }

    for name in ["agent.run_subagent", "memory.learn", "memory.forget"] {
        assert!(full.iter().any(|listed| listed == name), "{name}");
        assert!(!read_only.iter().any(|listed| listed == name), "{name}");
    }
    assert!(read_only.iter().any(|listed| listed == "memory.recall"));
    assert_eq!(read_only, declared_read_only);
}
