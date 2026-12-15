use super::*;

#[test]
fn placeholder_title_is_always_replaceable() {
    assert!(is_replaceable_title("Chat Oct 6 3:04 PM", None, 0));
    assert!(is_replaceable_title("Chat Oct 6 3:04 PM", Some("hi"), 5));
}

#[test]
fn interim_title_from_first_message_is_replaceable_during_first_exchange() {
    let message = "Can you retrieve my latest 5 emails and summarize them?";
    let interim = title_from_user_message(message).expect("interim title");
    assert!(is_replaceable_title(&interim, Some(message), 0));
    assert!(is_replaceable_title(&interim, Some(message), 1));
}

#[test]
fn interim_title_is_kept_after_the_first_exchange() {
    let message = "Can you retrieve my latest 5 emails and summarize them?";
    let interim = title_from_user_message(message).expect("interim title");
    assert!(!is_replaceable_title(&interim, Some(message), 2));
}

#[test]
fn user_chosen_title_is_never_replaced() {
    let message = "Can you retrieve my latest 5 emails and summarize them?";
    assert!(!is_replaceable_title("Inbox triage", Some(message), 0));
    assert!(!is_replaceable_title("Inbox triage", None, 0));
}

#[test]
fn a_title_call_shares_the_session_of_its_threads_turns() {
    use crate::inference::provider::factory::request_identity::opencode_session_id;

    let turn = |thread_id: &str| AgentTurnOrigin::WebChat {
        thread_id: thread_id.to_string(),
        client_id: "client-1".to_string(),
        request_id: Some("req-1".to_string()),
    };
    let title_session = |ctx: &DispatchCtx| {
        let origin = title_dispatch(ctx, "thread-a").turn_origin_or_scoped();
        opencode_session_id(origin.as_ref())
    };
    let expected = opencode_session_id(Some(&turn("thread-a")));

    let transport = DispatchCtx::ambient();
    assert_eq!(title_session(&transport), expected);
    // A title requested from another conversation's turn still belongs to the
    // thread it names.
    let other_turn = transport.with_turn_origin(turn("thread-b"));
    assert_eq!(title_session(&other_turn), expected);
    assert_ne!(expected, opencode_session_id(Some(&turn("thread-b"))));
}
