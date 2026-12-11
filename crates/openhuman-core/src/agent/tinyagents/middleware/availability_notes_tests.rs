use super::*;
use tinyagents_harness::context::{RunConfig, RunContext};
use tinyagents_harness::middleware::Middleware;
use tinyinference_llm::message::Message;
use tinyinference_llm::model::{ModelProfile, ModelRequest};

use crate::integrations::announcement_notes::{
    integration_announcement_note, mcp_announcement_note,
};

fn context(notes: Vec<String>) -> RunContext<OpenHumanRunContext> {
    let mut data = OpenHumanRunContext::new();
    data.availability_notes = notes;
    RunContext::new(RunConfig::new("availability-notes-test"), data)
}

#[tokio::test]
async fn notes_ride_as_separate_context_message_leaving_user_message_untouched() {
    let integration = integration_announcement_note(&["gmail".into(), "slack".into()]).unwrap();
    let mcp = mcp_announcement_note(&["github".into()]).unwrap();
    let mut ctx = context(vec![integration.clone(), mcp.clone()]);
    let history = vec![
        Message::system("You are helpful."),
        Message::user("whats the status?"),
    ];

    for _ in 0..2 {
        let mut request = ModelRequest::new(history.clone());
        availability_notes_middleware()
            .before_model(&mut ctx, &(), &mut request)
            .await
            .unwrap();
        assert_eq!(request.messages.len(), 3, "added after the transcript");
        assert_eq!(
            &request.messages[..2],
            &history[..],
            "user message and system prompt stay verbatim"
        );
        let tail = request.messages.last().unwrap();
        assert!(
            matches!(tail, Message::System(_)),
            "standard models receive availability notes as a separate system message"
        );
        let text = tail.text();
        assert!(text.contains(&integration), "{text}");
        assert!(text.contains(&mcp), "{text}");
    }
}

#[tokio::test]
async fn a_turn_without_notes_is_left_alone_and_children_do_not_inherit_notes() {
    let mut empty_ctx = context(Vec::new());
    let mut request = ModelRequest::new(vec![Message::user("whats the status?")]);
    availability_notes_middleware()
        .before_model(&mut empty_ctx, &(), &mut request)
        .await
        .unwrap();
    assert_eq!(request.messages.len(), 1);
    assert_eq!(request.messages[0].text(), "whats the status?");

    let note = integration_announcement_note(&["gmail".into()]).unwrap();
    let parent_ctx = context(vec![note]);
    assert!(parent_ctx.data.child().availability_notes.is_empty());
}

#[tokio::test]
async fn on_a_hoisting_model_notes_do_not_add_a_system_message_to_the_prefix() {
    let note = integration_announcement_note(&["gmail".into()]).unwrap();
    let mut ctx = context(vec![note.clone()]);
    ctx.model_profile = Some(ModelProfile {
        hoists_system_messages: true,
        ..Default::default()
    });
    let history = vec![
        Message::system("You are helpful."),
        Message::user("whats the status?"),
    ];
    let mut request = ModelRequest::new(history.clone());
    availability_notes_middleware()
        .before_model(&mut ctx, &(), &mut request)
        .await
        .unwrap();

    assert_eq!(request.messages.len(), history.len());
    assert_eq!(request.messages[0], history[0]);
    let tail = request.messages.last().unwrap().text();
    assert!(tail.contains("whats the status?"), "{tail}");
    assert!(tail.contains(&note), "{tail}");
}

#[test]
fn close_and_repair_prompt_helper_appends_availability_notes_ephemerally() {
    use crate::integrations::announcement_notes::skill_retraction_note;

    let retracted = skill_retraction_note(&["deploy".into()]).unwrap();
    let durable = vec![
        Message::system("You are helpful."),
        Message::user("whats the status?"),
    ];

    let mut prompt_with_notes = durable.clone();
    append_ephemeral_availability_notes(&mut prompt_with_notes, &[retracted.clone()]);
    assert_eq!(durable.len(), 2, "durable history must remain unchanged");
    assert_eq!(prompt_with_notes.len(), 3);
    assert!(matches!(prompt_with_notes.last(), Some(Message::System(_))));
    assert_eq!(prompt_with_notes.last().unwrap().text(), retracted);

    let mut prompt_without_notes = durable.clone();
    append_ephemeral_availability_notes(&mut prompt_without_notes, &[]);
    assert_eq!(prompt_without_notes, durable);
}
