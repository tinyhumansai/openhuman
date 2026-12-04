use super::*;
use crate::hooks::fixture::{install_prompt_hooks, BLOCK, SUBAGENT};

fn hooked_definition() -> AgentDefinition {
    let mut definition = make_def_named_tools(&[]);
    definition.id = SUBAGENT.into();
    definition
}

fn options_with_context(provider: Arc<ScriptedProvider>, context: &str) -> SubagentRunOptions {
    let mut parent = make_parent(provider, vec![stub("file_read")]);
    parent.allowed_subagent_ids.insert(SUBAGENT.into());
    with_parent(
        parent,
        SubagentRunOptions {
            context: Some(context.into()),
            ..SubagentRunOptions::default()
        },
    )
}

#[tokio::test]
async fn subagent_start_hook_sees_the_forwarded_context() {
    install_prompt_hooks().await;
    let provider = ScriptedProvider::new(vec![text_response("ran")]);
    let result = run_host_from_test_options(
        &hooked_definition(),
        "summarise the notes",
        options_with_context(provider.clone(), &format!("{BLOCK} forwarded notes")),
    )
    .await;

    match result {
        Err(SubagentRunError::HookDenied(reason)) => assert_eq!(reason, "hook says no"),
        other => panic!("expected the hook to refuse the spawn, got {other:?}"),
    }
    assert!(
        provider.captured.lock().is_empty(),
        "a refused spawn never reaches the model"
    );
}

#[tokio::test]
async fn subagent_start_hook_allows_ordinary_context() {
    install_prompt_hooks().await;
    let provider = ScriptedProvider::new(vec![text_response("ran")]);
    let outcome = run_host_from_test_options(
        &hooked_definition(),
        "summarise the notes",
        options_with_context(provider, "forwarded notes"),
    )
    .await
    .expect("an ordinary spawn runs");
    assert_eq!(outcome.output, "ran");
}

#[tokio::test]
async fn subagent_start_hook_ignores_context_a_resumed_spawn_never_receives() {
    install_prompt_hooks().await;
    let provider = ScriptedProvider::new(vec![text_response("ran")]);
    let mut options = options_with_context(provider, &format!("{BLOCK} forwarded notes"));
    options.initial_history = Some(vec![
        tinyagents_session::transcript::TranscriptMessage::system("saved"),
        tinyagents_session::transcript::TranscriptMessage::user("saved task"),
    ]);
    let outcome = run_host_from_test_options(&hooked_definition(), "summarise the notes", options)
        .await
        .expect("a resumed spawn runs from its saved history");
    assert_eq!(outcome.output, "ran");
}
