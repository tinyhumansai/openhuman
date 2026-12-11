//! A session built without a thread or event context has its own identity and
//! starts from an empty history.

use std::sync::Arc;

use crate::storage::sessions::splice_fixture_tests::memory_locator;
use tinyagents_harness::testkit::ScriptedModel;
use tinyagents_session::transcript::TranscriptLocator;
use tinyinference_llm::model::{ChatModel, ModelProfile};

fn scripted(replies: Vec<&str>) -> Arc<ScriptedModel> {
    Arc::new(ScriptedModel::replies(replies).with_profile(ModelProfile {
        tool_calling: true,
        ..Default::default()
    }))
}

fn host(
    root: &std::path::Path,
    locator: &Arc<dyn TranscriptLocator>,
    model: &Arc<ScriptedModel>,
) -> crate::agent::OpenHumanSessionHost {
    let chat_model: Arc<dyn ChatModel<()>> = model.clone();
    crate::agent::SessionHostBuilder::new()
        .with_session_history_locator(Arc::clone(locator))
        .chat_model(chat_model)
        .model_name("test/session-fixture".to_string())
        .tools(Vec::new())
        .workspace_dir(root.join("workspace"))
        .action_dir(root.to_path_buf())
        .tool_dispatcher(Box::new(tinytools_agent::dialect::NativeDialect))
        .build()
        .expect("session build")
}

fn run_on_agent_stack<F: std::future::Future<Output = ()> + Send + 'static>(future: F) {
    std::thread::Builder::new()
        .stack_size(crate::core::runtime::AGENT_WORKER_STACK_BYTES)
        .spawn(|| {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("test runtime")
                .block_on(future);
        })
        .expect("test thread")
        .join()
        .expect("test thread panicked");
}

#[test]
fn sessions_without_event_context_get_distinct_ids() {
    let root = tempfile::tempdir().expect("tempdir");
    let locator = memory_locator();
    let model = scripted(Vec::new());
    let first = host(root.path(), &locator, &model);
    let second = host(root.path(), &locator, &model);

    assert_ne!(first.event_session_id(), second.event_session_id());
    assert!(first.event_session_id().starts_with("standalone-"));
    assert!(second.event_session_id().starts_with("standalone-"));
}

#[test]
fn sessions_on_one_thread_share_their_parent_identity() {
    let root = tempfile::tempdir().expect("tempdir");
    let locator = memory_locator();
    let model = scripted(Vec::new());
    let mut first = host(root.path(), &locator, &model);
    let mut second = host(root.path(), &locator, &model);
    let mut other = host(root.path(), &locator, &model);
    first.set_thread_id(Some("thread-a"));
    second.set_thread_id(Some("thread-a"));
    other.set_thread_id(Some("thread-b"));

    assert_eq!(first.event_session_id(), second.event_session_id());
    assert_ne!(first.event_session_id(), other.event_session_id());

    first.set_thread_id(None::<&str>);
    second.set_thread_id(None::<&str>);
    assert!(first.event_session_id().starts_with("standalone-"));
    assert_ne!(first.event_session_id(), second.event_session_id());

    let mut explicit = host(root.path(), &locator, &model);
    explicit.set_event_context("web:session-1", "web");
    explicit.set_thread_id(Some("thread-a"));
    assert_eq!(explicit.event_session_id(), "web:session-1");
}

#[test]
fn a_threadless_turn_does_not_replay_another_sessions_transcript() {
    run_on_agent_stack(async {
        const EARLIER: &str = "earlier conversation marker pelican";
        let _ =
            crate::agent_registry::host_definition::AgentDefinitionRegistry::init_global_builtins();
        let root = tempfile::tempdir().expect("tempdir");
        let locator = memory_locator();

        let first_model = scripted(vec!["noted"]);
        let mut first = host(root.path(), &locator, &first_model);
        first.set_thread_id(Some("thread-earlier"));
        assert_eq!(first.turn(EARLIER).await.expect("first turn"), "noted");
        drop(first);

        let next_model = scripted(vec!["fresh reply"]);
        let mut next = host(root.path(), &locator, &next_model);
        assert_eq!(
            next.turn("a new one-shot request")
                .await
                .expect("threadless turn"),
            "fresh reply"
        );

        let requests = serde_json::to_string(&next_model.requests()).expect("requests");
        assert!(
            requests.contains("a new one-shot request"),
            "the request carries this turn's prompt"
        );
        assert!(
            !requests.contains(EARLIER),
            "a threadless turn must not carry another session's history"
        );
    });
}
