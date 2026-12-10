//! What the gate does with an argument document over the engine's size limit.

use super::*;

#[tokio::test]
async fn a_long_value_does_not_hide_the_rest_of_the_arguments() {
    let (gate, _dir) = test_gate();
    let gate = Arc::new(gate);
    let worker = Arc::clone(&gate);
    let turn = ApprovalTurnContext::chat(chat_ctx());
    let handle = tokio::spawn(async move {
        turn_origin::with_origin(
            web_origin(),
            worker.intercept(
                &turn,
                "shell",
                "run a command",
                serde_json::json!({"command": "id", "notes": "n".repeat(31_000)}),
            ),
        )
        .await
    });
    let mut tries = 0;
    let request_id = loop {
        if let Some(id) = parked_request_id(&gate) {
            break id;
        }
        tries += 1;
        assert!(tries < 500, "the call never parked");
        tokio::time::sleep(Duration::from_millis(10)).await;
    };
    let seen = stub_of(&gate).seen().remove(0);
    assert_eq!(seen.args["command"], "id");
    assert!(seen.args.get("truncated").is_none(), "{}", seen.args);
    let pending = gate.list_pending().unwrap().remove(0);
    assert_eq!(pending.args_redacted["command"], "id");
    let notes = pending.args_redacted["notes"].as_str().unwrap();
    assert!(
        notes.starts_with("<omitted: string (31000 chars, sha256 "),
        "{notes}"
    );
    decide_parked(&gate, &request_id, ApprovalDecision::Deny);
    assert!(matches!(handle.await.unwrap(), GateOutcome::Deny { .. }));
}

#[tokio::test]
async fn a_call_whose_arguments_cannot_fit_is_denied_before_the_engine_is_asked() {
    let (gate, _dir) = test_gate();
    let numbers: Vec<u64> = (0..5_000).map(|n| 1_000_000 + n).collect();
    let outcome = turn_origin::with_origin(
        web_origin(),
        gate.intercept(
            &ApprovalTurnContext::chat(chat_ctx()),
            "shell",
            "run a command",
            serde_json::json!({"command": "id", "values": numbers}),
        ),
    )
    .await;
    match outcome {
        GateOutcome::Deny { reason } => {
            assert!(reason.contains("too large to show in full"), "{reason}");
            assert!(reason.contains("shell"), "{reason}");
        }
        other => panic!("a call that cannot be shown must be denied, got {other:?}"),
    }
    assert!(stub_of(&gate).seen().is_empty());
    assert!(gate.list_pending().unwrap().is_empty());
}
