use super::*;
use std::time::Duration;

use tokio::sync::{mpsc, Notify};

/// A change whose caller is dropped before it starts still applies.
#[tokio::test]
async fn a_dropped_caller_still_applies_its_change() {
    let applier = Arc::new(ProfileApplier::default());
    let (applied, mut applied_rx) = mpsc::unbounded_channel();

    drop(applier.apply(&DispatchCtx::ambient(), async move {
        applied.send("signed out").unwrap();
        Ok::<_, ()>(())
    }));

    let applied = tokio::time::timeout(Duration::from_secs(5), applied_rx.recv())
        .await
        .expect("the change applies although its caller was dropped");
    assert_eq!(applied, Some("signed out"));
}

/// A later change waits for an earlier one still applying, then applies after it.
#[tokio::test]
async fn changes_apply_one_at_a_time_in_order() {
    let applier = Arc::new(ProfileApplier::default());
    let release = Arc::new(Notify::new());
    let (order, mut order_rx) = mpsc::unbounded_channel();
    let ctx = DispatchCtx::ambient();

    let (first_order, held) = (order.clone(), Arc::clone(&release));
    let first = applier.apply(&ctx, async move {
        held.notified().await;
        first_order.send("sign-out").unwrap();
        Ok::<_, ()>(())
    });
    tokio::task::yield_now().await;
    let second = applier.apply(&ctx, async move {
        order.send("sign-in").unwrap();
        Ok::<_, ()>(())
    });

    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(order_rx.try_recv().is_err(), "the later change waits");
    release.notify_one();
    assert_eq!(first.await.unwrap(), Some(Ok(())));
    assert_eq!(second.await.unwrap(), Some(Ok(())));
    assert_eq!(order_rx.recv().await, Some("sign-out"));
    assert_eq!(order_rx.recv().await, Some("sign-in"));
}

/// A dropped change that reaches the applier after a later one was applied is
/// skipped, so a dropped sign-out cannot undo the sign-in that followed it.
#[tokio::test]
async fn a_dropped_change_arriving_after_a_later_one_applied_is_skipped() {
    let applier = Arc::new(ProfileApplier::default());
    // This sign-out takes ticket 1; the sign-in after it (ticket 2) applied first.
    *applier.applied.lock().await = 2;
    let (applied, mut applied_rx) = mpsc::unbounded_channel();

    drop(applier.apply(&DispatchCtx::ambient(), async move {
        applied.send("sign-out").unwrap();
        Ok::<_, ()>(())
    }));

    // A skipped change drops its work, and with it the sender; one that ran
    // sends first.
    let applied = tokio::time::timeout(Duration::from_secs(5), applied_rx.recv())
        .await
        .expect("the stale change finished");
    assert_eq!(applied, None, "the stale sign-out did not apply");
    assert_eq!(*applier.applied.lock().await, 2);
}

/// A change whose caller still waits always applies, and never moves the
/// applied ticket back.
#[tokio::test]
async fn a_live_change_applies_without_moving_the_applied_ticket_back() {
    let applier = Arc::new(ProfileApplier::default());
    *applier.applied.lock().await = 2;

    let outcome = applier
        .apply(&DispatchCtx::ambient(), async { Ok::<_, ()>("applied") })
        .await
        .unwrap();

    assert_eq!(outcome, Some(Ok("applied")));
    assert_eq!(*applier.applied.lock().await, 2);
}

/// A change that fails is not recorded as applied, so it cannot cause a dropped
/// earlier change to be skipped.
#[tokio::test]
async fn a_failed_change_is_not_recorded_as_applied() {
    let applier = Arc::new(ProfileApplier::default());

    let outcome = applier
        .apply(&DispatchCtx::ambient(), async {
            Err::<(), _>("the storage did not reopen")
        })
        .await
        .unwrap();

    assert_eq!(outcome, Some(Err("the storage did not reopen")));
    assert_eq!(*applier.applied.lock().await, 0);
}
