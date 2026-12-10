//! The turn gate queues one profile's turns and leaves other profiles alone.

use std::time::Duration;

use super::*;

#[tokio::test]
async fn a_profile_runs_one_turn_at_a_time() {
    let first = acquire_profile("gate-a").await.unwrap();
    let second = tokio::spawn(acquire_profile("gate-a"));
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(!second.is_finished(), "the second turn waits for the first");
    drop(first);
    tokio::time::timeout(Duration::from_secs(5), second)
        .await
        .expect("released gate admits the next turn")
        .unwrap()
        .unwrap();
}

#[tokio::test]
async fn other_profiles_are_not_held_up() {
    let _held = acquire_profile("gate-b").await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), acquire_profile("gate-c"))
        .await
        .expect("a different profile's gate is free")
        .unwrap();
}

#[tokio::test]
async fn work_without_a_profile_is_not_gated() {
    assert!(acquire(&crate::core::runtime::DispatchCtx::ambient())
        .await
        .unwrap()
        .is_none());
}

#[tokio::test]
async fn a_full_queue_refuses_the_next_turn_and_frees_places_as_turns_leave() {
    let running = acquire_profile("gate-full").await.unwrap();
    let waiting: Vec<_> = (1..MAX_QUEUED_TURNS)
        .map(|_| tokio::spawn(acquire_profile("gate-full")))
        .collect();
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(waiting.iter().all(|turn| !turn.is_finished()));

    let refused = tokio::time::timeout(Duration::from_secs(5), acquire_profile("gate-full"))
        .await
        .expect("a turn past the cap is answered at once");
    assert_eq!(refused.err(), Some(ProfileBusy));
    let _other = tokio::time::timeout(Duration::from_secs(5), acquire_profile("gate-full-other"))
        .await
        .expect("another profile still has room")
        .unwrap();

    waiting[0].abort();
    tokio::time::sleep(Duration::from_millis(50)).await;
    let next = tokio::spawn(acquire_profile("gate-full"));
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert!(!next.is_finished(), "a freed place queues again");

    drop(running);
    for turn in waiting.into_iter().skip(1) {
        drop(
            tokio::time::timeout(Duration::from_secs(5), turn)
                .await
                .unwrap()
                .unwrap()
                .unwrap(),
        );
    }
    tokio::time::timeout(Duration::from_secs(5), next)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
}
