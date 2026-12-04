use super::*;
use tinychannels_bus::module_progressive::ChannelOutputEvent;

async fn transport(turn_id: &str) -> (Arc<RelayChannel>, RelayProgressiveTransport) {
    use crate::core::runtime::{CoreContext, DispatchCtx, DomainSet};
    let ctx = DispatchCtx::new(CoreContext::for_test(DomainSet::full(), None));
    let channel = Arc::new(RelayChannel::new(
        "telegram",
        "router-client",
        "router-thread",
        turn_id,
        "router-message",
    ));
    let projection = Arc::new(
        crate::web_chat::Surface::new(
            &ctx,
            crate::web_chat::TurnIds {
                client_id: "router-client".into(),
                thread_id: "router-thread".into(),
                request_id: turn_id.into(),
            },
            crate::config::Config::default(),
        )
        .await,
    );
    let transport = RelayProgressiveTransport::new(
        ctx,
        Arc::clone(&channel),
        tinychannels_bus::ChannelRef {
            id: "telegram".into(),
            account_id: Some("router-account".into()),
        },
        tinychannels_bus::ConversationRef {
            id: format!("{turn_id}-chat"),
            ..Default::default()
        },
        turn_id.into(),
        projection,
    );
    (channel, transport)
}

fn final_message(turn_id: &str, conversation: &str) -> ChannelBackendRequest {
    ChannelBackendRequest::ProgressiveTransport(Box::new(
        ProgressiveTransportRequest::OutputEvent {
            channel: "telegram".into(),
            turn_id: Some(turn_id.into()),
            channel_ref: Some(tinychannels_bus::ChannelRef {
                id: "telegram".into(),
                account_id: Some("router-account".into()),
            }),
            conversation: Some(tinychannels_bus::ConversationRef {
                id: conversation.into(),
                ..Default::default()
            }),
            sequence: 1,
            event: Box::new(ChannelOutputEvent::FinalMessage {
                text: format!("reply for {turn_id}"),
                parts: Vec::new(),
                receipt: None,
            }),
        },
    ))
}

#[tokio::test]
async fn shared_runtime_routes_each_output_to_its_own_turn() {
    let turns = RelayTurns::default();
    let (first_channel, first) = transport("router-turn-a").await;
    let (second_channel, second) = transport("router-turn-b").await;
    turns.insert(first).unwrap();
    turns.insert(second).unwrap();

    turns
        .dispatch_controller_backend(final_message("router-turn-b", "router-turn-b-chat"))
        .await
        .expect("a registered turn receives its output");
    assert!(first_channel.sent().is_empty());
    assert_eq!(second_channel.sent(), vec!["reply for router-turn-b"]);

    assert!(
        turns
            .dispatch_controller_backend(final_message("router-turn-a", "router-turn-b-chat"))
            .await
            .is_err(),
        "an output naming one turn with another turn's conversation is refused"
    );
    turns.remove("router-turn-a");
    assert!(
        turns
            .dispatch_controller_backend(final_message("router-turn-a", "router-turn-a-chat"))
            .await
            .is_err(),
        "a closed turn receives nothing"
    );
    assert!(first_channel.sent().is_empty());
}

#[tokio::test]
async fn a_turn_id_is_registered_once_per_runtime() {
    let turns = RelayTurns::default();
    turns.insert(transport("router-dup").await.1).unwrap();
    assert!(turns.insert(transport("router-dup").await.1).is_err());
}
