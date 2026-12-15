use super::*;
use async_trait::async_trait;
use std::sync::atomic::{AtomicBool, Ordering};
use tinyagents_definition::{DefinitionSource, ModelSpec, PromptSource, SandboxMode, ToolScope};
use tinyagents_harness::context::RunConfig;
use tinyagents_harness::runtime::AgentHarness;
use tinyinference_llm::message::Message;
use tinyinference_llm::model::{ChatModel, ModelRequest, ModelResponse, ModelStream};

fn dummy_definition() -> AgentDefinition {
    AgentDefinition {
        id: "summarizer".into(),
        when_to_use: "test".into(),
        display_name: Some("Summarizer".into()),
        system_prompt: PromptSource::Inline("test prompt".into()),
        model: ModelSpec::Hint("summarization".into()),
        temperature: 0.2,
        tools: ToolScope::Named(vec![]),
        disallowed_tools: vec![],
        skill_filter: None,
        extra_tools: vec![],
        deferred_tools: Vec::new(),
        tool_rules: None,
        max_iterations: 1,
        iteration_policy: Default::default(),
        max_result_chars: None,
        max_turn_output_tokens: None,
        timeout_secs: None,
        sandbox_mode: SandboxMode::None,
        background: false,
        subagents: vec![],
        delegate_name: None,
        agent_tier: tinyagents_definition::AgentTier::Worker,
        source: DefinitionSource::Builtin,
        extensions: crate::agent_registry::host_definition::AgentExt {
            omit_identity: true,
            omit_memory_context: true,
            omit_safety_preamble: true,
            tokenjuice_compression: tinyjuice_bus::types::AgentTokenjuiceCompression::Auto,
            searches_connected_mcp: false,
            ..Default::default()
        },
        role: None,
    }
}

#[test]
fn unary_summarizer_child_inherits_cancellation_workspace_and_lineage() {
    let cancellation = tinyagents_harness::cancel::CancellationToken::new();
    let workspace = tinytools::WorkspaceDescriptor::new("/work/action");
    let parent = OpenHumanRunContext::new()
        .with_cancellation(cancellation.clone())
        .with_workspace(workspace.clone())
        .into_tinyagents(RunConfig::new("parent").with_thread("thread-a"));

    let child = unary_child_context(&parent, "summarizer", 1, 128).expect("child context");

    assert_eq!(child.workspace, Some(workspace));
    assert_eq!(child.thread_id().map(|id| id.as_str()), Some("thread-a"));
    assert_eq!(child.depth(), 1);
    assert_eq!(child.data.spawn_depth, 1);
    cancellation.cancel();
    assert!(child.cancellation.is_cancelled());
}

#[test]
fn unary_summarizer_child_host_data_uses_the_linked_child_token() {
    let parent = OpenHumanRunContext::new().into_tinyagents(RunConfig::new("parent-link"));
    let child = unary_child_context(&parent, "summarizer", 1, 128).expect("child context");

    child.cancellation.cancel();
    assert!(child.data.cancellation.is_cancelled());
    assert!(!parent.cancellation.is_cancelled());
    assert!(!parent.data.cancellation.is_cancelled());

    let parent = OpenHumanRunContext::new().into_tinyagents(RunConfig::new("parent-link-2"));
    let child = unary_child_context(&parent, "summarizer", 1, 128).expect("child context");
    parent.cancellation.cancel();
    assert!(child.data.cancellation.is_cancelled());
}

struct UnaryOnlyModel(AtomicBool);

#[async_trait]
impl ChatModel<()> for UnaryOnlyModel {
    async fn invoke(
        &self,
        _state: &(),
        _request: ModelRequest,
    ) -> tinyinference_llm::Result<ModelResponse> {
        self.0.store(true, Ordering::SeqCst);
        Ok(ModelResponse::assistant("condensed summary"))
    }

    async fn stream(
        &self,
        _state: &(),
        _request: ModelRequest,
    ) -> tinyinference_llm::Result<ModelStream> {
        panic!("a payload summary must not stream into the user-visible parent turn")
    }
}

#[tokio::test]
async fn unary_summarizer_child_keeps_summary_output_off_the_streaming_path() {
    let parent = OpenHumanRunContext::new().into_tinyagents(RunConfig::new("parent"));
    let child = unary_child_context(&parent, "summarizer", 1, 128).expect("child context");
    let model = Arc::new(UnaryOnlyModel(AtomicBool::new(false)));
    let mut harness: AgentHarness<(), OpenHumanRunContext> = AgentHarness::new();
    harness.with_model(model.clone());

    let run = harness
        .invoke_in_context(&(), child, vec![Message::user("summarize this")])
        .await
        .expect("unary summary run");

    assert!(model.0.load(Ordering::SeqCst));
    assert_eq!(run.text().as_deref(), Some("condensed summary"));
}

#[test]
fn preparing_without_a_parent_turn_is_an_error() {
    let parent = OpenHumanRunContext::new().into_tinyagents(RunConfig::new("parent"));
    let summarizer = SubagentPayloadSummarizer::new(dummy_definition());
    let error = summarizer
        .prepare(&parent)
        .err()
        .expect("no ParentExecutionContext");
    assert!(error.to_string().contains("ParentExecutionContext"));
}

#[test]
fn summarizer_output_cap_defaults_to_the_bounded_summary_budget() {
    // Without an authored cap the summary ran at the full turn output budget
    // and generated 2-4k tokens per oversized tool result (#6801); it now
    // defaults to a bounded budget the next step can act on.
    assert_eq!(summarizer_output_cap(&dummy_definition()), 1024);

    let mut authored = dummy_definition();
    authored.max_turn_output_tokens = Some(2048);
    assert_eq!(summarizer_output_cap(&authored), 2048);
}

#[tokio::test]
async fn reasoning_off_model_stamps_the_no_reasoning_metadata_on_every_request() {
    use tinyinference_llm::model::WITHOUT_REASONING_METADATA_KEY;

    struct CapturingModel(std::sync::Mutex<Option<ModelRequest>>);

    #[async_trait]
    impl ChatModel<()> for CapturingModel {
        async fn invoke(
            &self,
            _state: &(),
            request: ModelRequest,
        ) -> tinyinference_llm::Result<ModelResponse> {
            *self.0.lock().unwrap() = Some(request);
            Ok(ModelResponse::assistant("summary"))
        }

        async fn stream(
            &self,
            _state: &(),
            _request: ModelRequest,
        ) -> tinyinference_llm::Result<ModelStream> {
            panic!("the payload summarizer is unary")
        }
    }

    let captured = Arc::new(CapturingModel(std::sync::Mutex::new(None)));
    let wrapped = ReasoningOffModel {
        inner: captured.clone(),
    };
    wrapped
        .invoke(&(), ModelRequest::new(vec![Message::user("payload")]))
        .await
        .expect("invoke");

    let request = captured.0.lock().unwrap().take().expect("request captured");
    assert_eq!(
        request.metadata.get(WITHOUT_REASONING_METADATA_KEY),
        Some(&serde_json::json!(true)),
        "the summarizer's requests must ask the adapter to skip reasoning (#6801)"
    );
}
