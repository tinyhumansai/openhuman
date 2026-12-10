//! A cached session agent is rebuilt when the user's saved tool selection
//! changes, for user turns and host-authored turns alike.

use super::session_checkout_tests::{evict, host_seeded_with, prose, test_config, unique_thread};
use super::{checkin_session_agent, checkout_session_agent, CheckedOutSession, CheckoutPolicy};
use crate::config::Config;
use crate::core::runtime::DispatchCtx;

fn save_tool_selection(config: &Config, enabled: &[&str]) {
    let state = crate::desktop::app_state::StoredAppState {
        onboarding_tasks: Some(crate::desktop::app_state::StoredOnboardingTasks {
            enabled_tools: enabled.iter().map(|n| n.to_string()).collect(),
            ..Default::default()
        }),
        ..Default::default()
    };
    crate::desktop::app_state::save_app_state(config, &state).unwrap();
}

#[tokio::test]
async fn a_changed_tool_selection_rebuilds_the_cached_agent() {
    let tmp = tempfile::tempdir().unwrap();
    let config = test_config(&tmp).await;
    let thread_id = unique_thread("tool-scope");
    save_tool_selection(&config, &["shell", "file_read"]);
    let cached =
        super::build_session_fingerprint(&config, None, None, "orchestrator".into(), "chat");
    checkin_session_agent(
        &DispatchCtx::ambient(),
        &thread_id,
        host_seeded_with(&config, "built-with-shell").await,
        cached,
    )
    .await;

    save_tool_selection(&config, &["file_read"]);
    let CheckedOutSession { agent, .. } = checkout_session_agent(
        &DispatchCtx::ambient(),
        &config,
        "client-1",
        &thread_id,
        None,
        None,
        None,
        CheckoutPolicy::Exact,
    )
    .await
    .unwrap();
    assert!(
        !prose(&agent.history()).contains(&"built-with-shell".to_string()),
        "a session built under the old tool selection must not be reused"
    );
    evict(&thread_id).await;
}

#[tokio::test]
async fn a_system_turn_rebuild_keeps_the_thread_settings() {
    let tmp = tempfile::tempdir().unwrap();
    let config = test_config(&tmp).await;
    let thread_id = unique_thread("system-tool-scope");
    save_tool_selection(&config, &["shell", "file_read"]);
    let pinned =
        super::build_session_fingerprint(&config, None, Some(0.2), "orchestrator".into(), "chat");
    checkin_session_agent(
        &DispatchCtx::ambient(),
        &thread_id,
        host_seeded_with(&config, "built-with-shell").await,
        pinned,
    )
    .await;

    save_tool_selection(&config, &["file_read"]);
    let CheckedOutSession { agent, fingerprint } = checkout_session_agent(
        &DispatchCtx::ambient(),
        &config,
        super::super::SYSTEM_CLIENT_ID,
        &thread_id,
        None,
        None,
        None,
        CheckoutPolicy::AdoptCached,
    )
    .await
    .unwrap();
    assert!(
        !prose(&agent.history()).contains(&"built-with-shell".to_string()),
        "a system turn must not adopt a session built under the old tool selection"
    );
    assert_eq!(
        fingerprint,
        super::build_session_fingerprint(&config, None, Some(0.2), "orchestrator".into(), "chat"),
        "the rebuild keeps the thread's temperature"
    );
    evict(&thread_id).await;
}
