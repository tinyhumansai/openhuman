use super::*;

#[tokio::test]
async fn a_request_parked_under_the_previous_profile_is_denied_on_rebind() {
    let (gate, _dir) = test_gate();
    let gate = Arc::new(gate);
    let parked = gate.clone();
    let handle = tokio::spawn(async move {
        turn_origin::with_origin(
            web_origin(),
            parked.intercept(
                &ApprovalTurnContext::chat(chat_ctx()),
                "composio",
                "send slack",
                serde_json::json!({}),
            ),
        )
        .await
    });
    let pending = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Some(pending) = gate.list_pending().unwrap().into_iter().next() {
                break pending;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("the call parks for approval");
    let next = TempDir::new().unwrap();

    gate.rebind(&Config {
        workspace_dir: next.path().to_path_buf(),
        ..Config::default()
    });

    let outcome = tokio::time::timeout(Duration::from_secs(5), handle)
        .await
        .expect("the parked call is released")
        .unwrap();
    assert!(matches!(outcome, GateOutcome::Deny { .. }));
    assert!(gate.list_pending().unwrap().is_empty());
    assert!(gate
        .decide(&pending.request_id, ApprovalDecision::ApproveAlwaysForTool)
        .unwrap()
        .is_none());
    assert_eq!(gate.config_snapshot().workspace_dir, next.path());
}
