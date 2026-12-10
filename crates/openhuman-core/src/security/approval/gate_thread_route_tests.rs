use super::*;

fn spawn_chat_park(
    gate: &Arc<ApprovalGate>,
    summary: &'static str,
) -> tokio::task::JoinHandle<GateOutcome> {
    let gate = gate.clone();
    tokio::spawn(async move {
        turn_origin::with_origin(
            web_origin(),
            gate.intercept(
                &ApprovalTurnContext::chat(chat_ctx()),
                "composio",
                summary,
                serde_json::json!({}),
            ),
        )
        .await
    })
}

pub(super) async fn wait_for_parked(gate: &ApprovalGate, count: usize) {
    let mut tries = 0;
    while gate.parked.request_routes.lock().len() < count {
        tries += 1;
        assert!(tries < 1_000, "{count} parked requests never appeared");
        tokio::task::yield_now().await;
    }
}

#[tokio::test]
async fn a_second_park_on_a_thread_keeps_the_first_as_the_thread_route() {
    let (gate, _dir) = test_gate();
    let gate = Arc::new(gate);

    let first_handle = spawn_chat_park(&gate, "first action");
    wait_for_parked(&gate, 1).await;
    let first = gate.pending_for_thread("t-test").expect("first route");

    let second_handle = spawn_chat_park(&gate, "second action");
    wait_for_parked(&gate, 2).await;
    let second = gate
        .parked
        .request_routes
        .lock()
        .keys()
        .find(|id| **id != first)
        .cloned()
        .expect("second request");

    assert_eq!(
        gate.pending_for_thread("t-test").as_deref(),
        Some(first.as_str())
    );
    assert_eq!(
        gate.pending_requests_for_thread("t-test"),
        vec![first.clone(), second.clone()]
    );

    gate.decide(&first, ApprovalDecision::ApproveOnce).unwrap();
    assert!(matches!(first_handle.await.unwrap(), GateOutcome::Allow));
    assert_eq!(
        gate.pending_for_thread("t-test").as_deref(),
        Some(second.as_str())
    );

    gate.decide(&second, ApprovalDecision::Deny).unwrap();
    assert!(matches!(
        second_handle.await.unwrap(),
        GateOutcome::Deny { .. }
    ));
    assert!(gate.pending_for_thread("t-test").is_none());
}
