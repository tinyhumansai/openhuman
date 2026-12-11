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
async fn subagent_start_hook_sees_the_context_a_reused_session_receives() {
    install_prompt_hooks().await;
    let provider = ScriptedProvider::new(vec![text_response("ran")]);
    let context = format!("{BLOCK} forwarded notes");
    let mut options = options_with_context(provider.clone(), &context);
    // A reused idle session gets the context in the follow-up appended to its
    // saved history.
    options.initial_history = Some(vec![
        tinyagents_session::transcript::TranscriptMessage::system("saved"),
        tinyagents_session::transcript::TranscriptMessage::user("saved task"),
        tinyagents_session::transcript::TranscriptMessage::assistant("saved answer"),
        tinyagents_session::transcript::TranscriptMessage::user(format!(
            "[Follow-up instruction for reusable sub-agent]\n[Context]\n{context}\n\n[Task]\nsummarise the notes"
        )),
    ]);
    let result =
        run_host_from_test_options(&hooked_definition(), "summarise the notes", options).await;

    match result {
        Err(SubagentRunError::HookDenied(reason)) => assert_eq!(reason, "hook says no"),
        other => panic!("expected the hook to refuse the reused spawn, got {other:?}"),
    }
    assert!(
        provider.captured.lock().is_empty(),
        "a refused spawn never reaches the model"
    );
}

#[tokio::test]
async fn subagent_start_hook_sees_padded_context_a_reused_session_receives() {
    install_prompt_hooks().await;
    let provider = ScriptedProvider::new(vec![text_response("ran")]);
    let context = format!("{BLOCK} forwarded notes");
    let mut options = options_with_context(provider.clone(), &format!("  {context}  "));
    // The follow-up carries the trimmed context.
    options.initial_history = Some(vec![
        tinyagents_session::transcript::TranscriptMessage::system("saved"),
        tinyagents_session::transcript::TranscriptMessage::user("saved task"),
        tinyagents_session::transcript::TranscriptMessage::assistant("saved answer"),
        tinyagents_session::transcript::TranscriptMessage::user(format!(
            "[Follow-up instruction for reusable sub-agent]\n[Context]\n{context}\n\n[Task]\nsummarise the notes"
        )),
    ]);
    let result =
        run_host_from_test_options(&hooked_definition(), "summarise the notes", options).await;

    match result {
        Err(SubagentRunError::HookDenied(reason)) => assert_eq!(reason, "hook says no"),
        other => panic!("expected the hook to refuse the reused spawn, got {other:?}"),
    }
    assert!(
        provider.captured.lock().is_empty(),
        "a refused spawn never reaches the model"
    );
}

#[tokio::test]
async fn subagent_start_hook_ignores_context_a_checkpoint_resume_never_receives() {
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
