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

/// The surface of a call that started in profile generation `generation`.
fn surface_started_in(
    parked: &Arc<Parked>,
    generation: u64,
) -> (Surface, oneshot::Receiver<ApprovalDecision>) {
    let (waiter, decision) = oneshot::channel();
    let surface = Surface {
        parked: Arc::clone(parked),
        context: ParkContext {
            chat_thread_id: None,
            chat_client_id: None,
            tool_call_id: None,
            forced: false,
            variant: Variant::Standard,
            agent_id: None,
            approval_scope: None,
            thread_key: None,
            detached: false,
            tenant: crate::core::runtime::Tenant::default(),
            source_context: None,
        },
        waiter: Mutex::new(Some(waiter)),
        delivered: Mutex::new(None),
        profile_generation: generation,
    };
    (surface, decision)
}

fn delivery(request_id: &str) -> Delivery {
    Delivery {
        call_id: "0123abcd".into(),
        request_id: request_id.into(),
        tool_name: "shell".into(),
        summary: "run a command".into(),
        args_redacted: serde_json::json!({}),
        created_at_ms: 0,
        expires_at_ms: 0,
    }
}

/// A call whose profile was replaced before its prompt registered is refused,
/// so the rebind's denial cannot miss it. A call of the current profile still
/// registers.
#[tokio::test]
async fn a_prompt_from_before_a_profile_change_is_refused_not_registered() {
    let parked = Arc::new(Parked::default());
    let (stale, stale_decision) = surface_started_in(&parked, 0);
    *parked.profile_generation.lock() += 2;

    assert!(stale.deliver(delivery("req-stale")).await.is_err());
    assert_eq!(
        stale.delivered_request().as_deref(),
        Some("req-stale"),
        "kept so the call's teardown cancels the engine's request"
    );
    assert!(
        stale_decision.await.is_err(),
        "the stale call's waiter is dropped"
    );
    assert!(parked.request_routes.lock().is_empty());
    assert!(parked.waiters.lock().is_empty());

    let (current, _decision) = surface_started_in(&parked, 2);
    current.deliver(delivery("req-current")).await.unwrap();
    assert!(parked.request_routes.lock().contains_key("req-current"));
}

#[tokio::test]
async fn only_a_change_of_profile_advances_the_generation() {
    let (gate, dir) = test_gate();
    gate.rebind(&Config {
        workspace_dir: dir.path().to_path_buf(),
        ..Config::default()
    });
    assert_eq!(*gate.parked.profile_generation.lock(), 0);

    let next = TempDir::new().unwrap();
    gate.rebind(&Config {
        workspace_dir: next.path().to_path_buf(),
        ..Config::default()
    });
    assert_eq!(*gate.parked.profile_generation.lock(), 2);
}

/// While a profile change puts the new profile in place, the generation is odd,
/// and it is even again, one past, once everything is in place.
#[tokio::test]
async fn a_profile_change_is_odd_while_the_profile_is_replaced() {
    let (gate, _dir) = test_gate();
    let next = TempDir::new().unwrap();
    let mut seen = None;

    gate.rebind_then(
        &Config {
            workspace_dir: next.path().to_path_buf(),
            ..Config::default()
        },
        |_| {
            seen = Some((
                *gate.parked.profile_generation.lock(),
                gate.config_snapshot().workspace_dir.clone(),
            ))
        },
    );

    assert_eq!(seen, Some((1, next.path().to_path_buf())));
    assert_eq!(*gate.parked.profile_generation.lock(), 2);
}

/// A call reads no profile while one is being replaced, so it cannot pair the
/// previous profile's posture with the next one's scope.
#[tokio::test]
async fn a_call_reads_no_profile_while_a_change_is_under_way() {
    let (gate, _dir) = test_gate();
    let ctx = crate::core::runtime::DispatchCtx::ambient();
    assert!(gate.call_profile(&ctx, Variant::Standard).is_some());

    *gate.parked.profile_generation.lock() = 1;
    assert!(gate.call_profile(&ctx, Variant::Standard).is_none());
}

/// A profile change that panics part way still settles the generation, so
/// later calls are not refused until a restart.
#[tokio::test]
async fn a_profile_change_that_panics_still_settles_the_generation() {
    let (gate, _dir) = test_gate();
    let next = TempDir::new().unwrap();

    let replaced = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        gate.rebind_then(
            &Config {
                workspace_dir: next.path().to_path_buf(),
                ..Config::default()
            },
            |_| panic!("the policy did not install"),
        )
    }));

    assert!(replaced.is_err());
    assert_eq!(*gate.parked.profile_generation.lock(), 2);
    let ctx = crate::core::runtime::DispatchCtx::ambient();
    assert!(gate.call_profile(&ctx, Variant::Standard).is_some());
}
