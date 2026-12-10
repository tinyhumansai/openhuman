//! The cap-hit checkpoint is one more model call of the sub-agent's turn, so
//! it passes the same dispatch admission as the calls of its loop.

use super::*;
use crate::agent::tinyagents::budget::{
    DispatchRefusal, DispatchRefusalReason, PhysicalDispatchAdmission, PhysicalDispatchPermit,
};

struct GrantedCall;

impl PhysicalDispatchPermit for GrantedCall {
    fn mark_dispatched(&self) -> Result<(), DispatchRefusal> {
        Ok(())
    }
}

/// Admits `allowed` calls, then refuses.
struct CallAllowance {
    allowed: usize,
    asked: AtomicUsize,
}

#[async_trait]
impl PhysicalDispatchAdmission for CallAllowance {
    async fn acquire(&self) -> Result<Arc<dyn PhysicalDispatchPermit>, DispatchRefusal> {
        if self.asked.fetch_add(1, Ordering::SeqCst) < self.allowed {
            Ok(Arc::new(GrantedCall))
        } else {
            Err(DispatchRefusal::new(DispatchRefusalReason::CallLimit))
        }
    }
}

/// Loops on `noop`; counts the tool-less summary requests it serves.
struct CountingLoopProvider {
    summaries: Arc<AtomicUsize>,
}

#[async_trait]
impl ChatModel<()> for CountingLoopProvider {
    fn profile(&self) -> Option<&ModelProfile> {
        Some(native_tool_profile())
    }

    async fn invoke(
        &self,
        _state: &(),
        request: ModelRequest,
    ) -> tinyinference_llm::Result<ModelResponse> {
        if !request.tools.is_empty() {
            Ok(tool_response("n", "noop", serde_json::json!({})))
        } else {
            self.summaries.fetch_add(1, Ordering::SeqCst);
            Ok(ModelResponse::assistant("progress: explored two leads"))
        }
    }
}

#[tokio::test]
async fn a_cap_checkpoint_is_refused_once_the_turns_calls_are_used_up() {
    // The budget refusal loads the config; keep it off the developer's workspace.
    let workspace = tempfile::tempdir().unwrap();
    let _env = crate::config::test_env::EnvVarGuard::workspace_async(workspace.path()).await;
    let parent_tools: Arc<Vec<Box<dyn Tool>>> = Arc::new(vec![Box::new(NoopTool)]);
    let mut allowed = HashSet::new();
    allowed.insert("noop".to_string());
    let mut history = vec![TranscriptMessage::user("do a big task")];
    let summaries = Arc::new(AtomicUsize::new(0));
    let admission = Arc::new(CallAllowance {
        allowed: 2,
        asked: AtomicUsize::new(0),
    });
    let mut run_context = crate::agent::tinyagents::host::OpenHumanRunContext::new();
    run_context.dispatch_admission = Some(admission.clone());

    let (output, iterations, _usage, _early_exit, hit_cap, _breaker, _cause) =
        run_subagent_via_graph(
            crate::agent::tinyagents::TurnModelSource::from_model(Arc::new(CountingLoopProvider {
                summaries: summaries.clone(),
            })),
            "mock-model",
            0.0,
            &mut history,
            parent_tools,
            vec![],
            vec![],
            allowed,
            2,
            (None, None),
            None,
            "researcher",
            "task-cap-allowance",
            false,
            None,
            run_context,
            None,
            std::env::temp_dir(),
            None,
            1024,
            false,
            "root-session__cap_allowance",
            "mock-channel",
            AgentTokenjuiceCompression::Off,
            None,
            None,
        )
        .await
        .expect("cap-hit subagent runs");

    assert!(hit_cap);
    assert_eq!(iterations, 2);
    assert_eq!(
        admission.asked.load(Ordering::SeqCst),
        3,
        "the checkpoint call asks for admission"
    );
    assert_eq!(
        summaries.load(Ordering::SeqCst),
        0,
        "the provider was called"
    );
    assert!(
        !output.contains("progress: explored two leads"),
        "{output:?}"
    );
}
