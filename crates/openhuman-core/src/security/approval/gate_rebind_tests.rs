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

/// Park one call on `gate` and wait until it is listed as pending.
async fn park(gate: &Arc<ApprovalGate>) -> (tokio::task::JoinHandle<GateOutcome>, String) {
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
    let pending = loop {
        if let Some(pending) = gate.list_pending().unwrap().into_iter().next() {
            break pending.request_id;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    };
    (handle, pending)
}

#[tokio::test]
async fn signing_in_again_to_the_same_profile_keeps_its_parked_requests() {
    let (gate, dir) = test_gate();
    let gate = Arc::new(gate);
    let (handle, pending) = park(&gate).await;

    gate.rebind(&Config {
        workspace_dir: dir.path().to_path_buf(),
        ..Config::default()
    });

    assert_eq!(
        gate.list_pending()
            .unwrap()
            .into_iter()
            .map(|row| row.request_id)
            .collect::<Vec<_>>(),
        [pending.clone()]
    );
    gate.decide(&pending, ApprovalDecision::Deny).unwrap();
    handle.await.unwrap();
}

#[test]
fn a_profile_change_does_not_stall_the_runtime_a_parked_call_needs() {
    let (done, finished) = std::sync::mpsc::channel();
    // Its own thread and current-thread runtime, so a stalled rebind fails
    // this test on the deadline below instead of hanging the binary.
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let outcome = runtime.block_on(async {
            let (gate, _dir) = test_gate();
            let gate = Arc::new(gate);
            let (handle, _pending) = park(&gate).await;
            // The engine's cancel waits for what only this runtime can do, as
            // the native cancel waits for an in-flight check's stream lock.
            let released = Arc::new(tokio::sync::Notify::new());
            stub_of(&gate).decide_waits_for(released.clone());
            tokio::spawn(async move { released.notify_one() });
            let next = TempDir::new().unwrap();
            gate.clone()
                .rebind_off_the_caller_runtime(
                    Config {
                        workspace_dir: next.path().to_path_buf(),
                        ..Config::default()
                    },
                    |_| {},
                )
                .await
                .unwrap();
            handle.await.unwrap()
        });
        let _ = done.send(outcome);
    });
    let outcome = finished
        .recv_timeout(Duration::from_secs(30))
        .expect("the profile change stalled the runtime its parked call needs");
    assert!(matches!(outcome, GateOutcome::Deny { .. }), "{outcome:?}");
}

#[tokio::test]
async fn a_dropped_caller_still_finishes_the_rebind_and_what_follows_it() {
    let (gate, _dir) = test_gate();
    let gate = Arc::new(gate);
    let next = TempDir::new().unwrap();
    let (followed, followed_rx) = std::sync::mpsc::channel();
    let rebind = gate.clone().rebind_off_the_caller_runtime(
        Config {
            workspace_dir: next.path().to_path_buf(),
            ..Config::default()
        },
        move |config| {
            let _ = followed.send(config.workspace_dir.clone());
        },
    );

    // Polled once, then dropped, as a disconnected client's request is. The
    // held read lock stops the rebind before it swaps the profile, so the
    // caller is gone before the rebind can finish.
    let held = gate.config.read();
    let mut rebind = Box::pin(rebind);
    let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
    assert!(std::future::Future::poll(rebind.as_mut(), &mut cx).is_pending());
    drop(rebind);
    drop(held);

    let followed =
        tokio::task::spawn_blocking(move || followed_rx.recv_timeout(Duration::from_secs(5)))
            .await
            .unwrap()
            .expect("the step after the rebind runs although its caller was dropped");
    assert_eq!(followed, next.path());
    assert_eq!(gate.config_snapshot().workspace_dir, next.path());
}
