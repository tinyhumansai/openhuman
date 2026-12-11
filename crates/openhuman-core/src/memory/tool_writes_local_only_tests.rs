//! The tool-write queue under local-only privacy mode.

use super::*;

/// A reference engine registered under `id` on a remote endpoint, unregistered
/// on drop.
struct RemoteEngine {
    id: &'static str,
    engine: std::sync::Arc<tinymemory_api::conformance::ReferenceEngine>,
}

impl RemoteEngine {
    fn new(id: &'static str) -> Self {
        let engine = std::sync::Arc::new(tinymemory_api::conformance::ReferenceEngine::new());
        let bound = engine.clone();
        crate::memory::engine_registry::register_memory_engine(
            id,
            crate::memory::engine_registry::EngineEntry {
                build: std::sync::Arc::new(move |_request| {
                    let engine: std::sync::Arc<dyn tinymemory_api::MemoryEngine> = bound.clone();
                    Box::pin(async move {
                        crate::memory::engine::Binding::On(
                            crate::memory::engine_registry::bound_engine(
                                id,
                                "https://memory.example",
                                engine,
                            ),
                        )
                    })
                }),
                free_background: None,
            },
        );
        Self { id, engine }
    }
}

impl Drop for RemoteEngine {
    fn drop(&mut self) {
        crate::memory::engine_registry::unregister_memory_engine(self.id);
    }
}

#[tokio::test]
async fn local_only_refuses_a_learn_and_queues_nothing_to_send_later() {
    // The mode comes from each config below; another test may hold local-only
    // in the live policy meanwhile.
    let _privacy =
        crate::security::live_policy::test_privacy_scope(crate::config::PrivacyMode::Standard);
    let tmp = tempfile::tempdir().unwrap();
    let mut config = config_in(&tmp);
    let remote = RemoteEngine::new("local-only-queue-refuse");
    config.memory.engine = remote.id.to_string();
    config.privacy.mode = crate::config::PrivacyMode::LocalOnly;
    let call_facts = facts(&config);
    assert!(matches!(
        enqueue(
            &config,
            &json!({"action":"learn","text":"Written while local-only is on"}),
            &call_facts
        ),
        Err(Error::Off(reason)) if reason.starts_with("Local-only privacy mode is active")
    ));
    assert!(queued_for(&config, &call_facts)
        .unwrap_or_default()
        .is_empty());

    // Switching local-only off later finds nothing to send.
    config.privacy.mode = crate::config::PrivacyMode::Standard;
    assert_eq!(drain(&config).await, 0);
    assert!(stored(&remote.engine, MetaFilter::default())
        .await
        .is_empty());
}

#[tokio::test]
async fn writes_queued_before_local_only_are_not_sent_while_it_is_on() {
    // The mode comes from each config below. `enqueue` runs on its own thread,
    // which the per-thread scope does not reach, so hold the lock the tests
    // that set the process-wide privacy mode take.
    let _env = crate::config::TEST_ENV_LOCK.lock().await;
    // A test that held the lock before may have left the process-wide mode
    // local-only. With no policy installed the mode is already Standard.
    let _ = crate::security::live_policy::reload_privacy(crate::config::PrivacyMode::Standard);
    let _privacy =
        crate::security::live_policy::test_privacy_scope(crate::config::PrivacyMode::Standard);
    let tmp = tempfile::tempdir().unwrap();
    let mut config = config_in(&tmp);
    let remote = RemoteEngine::new("local-only-queue-before");
    config.memory.engine = remote.id.to_string();
    let call_facts = facts(&config);
    enqueue(
        &config,
        &json!({"action":"learn","text":"Accepted before local-only"}),
        &call_facts,
    )
    .unwrap();

    config.privacy.mode = crate::config::PrivacyMode::LocalOnly;
    assert_eq!(drain(&config).await, 0);
    assert!(stored(&remote.engine, MetaFilter::default())
        .await
        .is_empty());
    assert_eq!(queued_for(&config, &call_facts).unwrap().len(), 1);

    // It is kept, not lost: it is sent once local-only is off again.
    config.privacy.mode = crate::config::PrivacyMode::Standard;
    assert_eq!(drain(&config).await, 1);
    assert_eq!(stored(&remote.engine, MetaFilter::default()).await.len(), 1);
}
