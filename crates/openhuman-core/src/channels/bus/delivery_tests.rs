use super::*;
use serde_json::json;

#[tokio::test]
async fn opening_without_a_registered_callback_answers_the_unavailable_sentinel() {
    let error = ModuleProgressiveReply::open(
        crate::config::Config::default(),
        "telegram".into(),
        tokio_util::sync::CancellationToken::new(),
    )
    .await
    .err()
    .expect("no callback registered");
    assert!(
        error
            .to_string()
            .starts_with(crate::core::observability::BACKEND_UNAVAILABLE_PREFIX),
        "{error}"
    );
}

#[tokio::test]
async fn a_pending_close_is_repeated_until_the_module_reports_it_closed() {
    let calls = std::sync::atomic::AtomicUsize::new(0);

    let closed = close_until_closed(5, std::time::Duration::from_millis(1), || async {
        if calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) < 2 {
            CloseAttempt::Pending
        } else {
            CloseAttempt::Closed
        }
    })
    .await;

    assert!(closed);
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 3);
}

#[tokio::test]
async fn a_close_that_never_completes_is_bounded() {
    let calls = std::sync::atomic::AtomicUsize::new(0);

    let closed = close_until_closed(4, std::time::Duration::from_millis(1), || async {
        calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        CloseAttempt::Pending
    })
    .await;

    assert!(!closed);
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 4);
}

#[tokio::test]
async fn a_refused_close_is_not_repeated() {
    let calls = std::sync::atomic::AtomicUsize::new(0);

    let closed = close_until_closed(4, std::time::Duration::from_millis(1), || async {
        calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        CloseAttempt::Refused
    })
    .await;

    assert!(!closed);
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[test]
fn every_transport_operation_carries_the_channel_scoped_by_the_host() {
    for request in [
        ProgressiveTransportRequest::Send {
            channel: "discord:fixture".into(),
            turn_id: None,
            channel_ref: None,
            conversation: None,
            sequence: None,
            idempotency_key: None,
            message: json!({"text":"hello"}),
        },
        ProgressiveTransportRequest::SendTyped {
            channel: "discord:fixture".into(),
            turn_id: None,
            channel_ref: None,
            conversation: None,
            sequence: None,
            segment_index: None,
            idempotency_key: None,
            parts: Vec::new(),
            text: "hello".into(),
        },
        ProgressiveTransportRequest::Edit {
            channel: "discord:fixture".into(),
            turn_id: None,
            channel_ref: None,
            conversation: None,
            receipt: None,
            message_id: "message".into(),
            text: "edited".into(),
        },
        ProgressiveTransportRequest::Delete {
            channel: "discord:fixture".into(),
            turn_id: None,
            channel_ref: None,
            conversation: None,
            receipt: None,
            message_id: "message".into(),
        },
        ProgressiveTransportRequest::Typing {
            channel: "discord:fixture".into(),
            turn_id: None,
            channel_ref: None,
            conversation: None,
        },
        ProgressiveTransportRequest::OutputEvent {
            channel: "discord:fixture".into(),
            channel_ref: None,
            conversation: None,
            turn_id: Some("turn".into()),
            sequence: 1,
            event: Box::new(ChannelOutputEvent::TextDelta {
                text: "hello".into(),
                iteration: None,
            }),
        },
    ] {
        assert_eq!(request_channel(&request), "discord:fixture");
    }
}
