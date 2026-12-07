//! The policy a session's tools hold carries the profile's Privacy Mode, so the
//! host gate, which answers against the process policy, finds the two settings
//! the same and lets the call through.

use super::*;
use crate::agent::session_host::types::OpenHumanSessionHost;
use crate::agent::tinyagents::host::security_gate_test_support::authorize_one;
use crate::security::SecurityPolicy;
use std::sync::Arc;
use tinyagents_harness::host::security_gate::GateDecision;
use tinyagents_harness_tools::fs::filesystem::{FileReadTool, FsGate};

/// Panic with `message`, printed first: a loaded module's panic hook drops
/// the payload, so a bare panic would show no reason.
fn fail(message: String) -> ! {
    eprintln!("privacy_mode_tests failure: {message}");
    panic!("{message}")
}

#[tokio::test]
async fn a_local_only_profile_session_answers_like_the_process_policy() {
    // The session's hosted base, which holds its policy, needs the registry.
    let _ = crate::agent_registry::host_definition::AgentDefinitionRegistry::init_global_builtins();
    let tmp = tempfile::TempDir::new().unwrap();
    let mut config = test_config(&tmp).await;
    config.privacy.mode = crate::config::PrivacyMode::LocalOnly;
    // A Local-only profile refuses the managed model the fixture configures
    // (managed_backend.rs), and the model is not what this test checks.
    let model: Arc<dyn tinyinference_llm::model::ChatModel<()>> =
        Arc::new(tinyagents_harness::testkit::ScriptedModel::new(Vec::new()));
    // The override is process-wide: hold the inference guard, as the provider
    // tests do, so none of them sees this model.
    let _inference = crate::inference::inference_test_guard_async().await;
    let _model = crate::inference::provider::factory::test_provider_override::install_model(model);
    // The process policy as boot and sign-in build it from this profile.
    let process = Arc::new(
        SecurityPolicy::from_config(&config.autonomy, &config.workspace_dir, &config.action_dir)
            .with_privacy_mode(config.privacy.mode),
    );
    let _process = crate::security::live_policy::install_scoped(
        Arc::clone(&process),
        config.workspace_dir.clone(),
        config.action_dir.clone(),
    );

    let agent =
        OpenHumanSessionHost::from_config(&crate::core::runtime::DispatchCtx::ambient(), &config)
            .await
            .unwrap_or_else(|error| fail(format!("build a session from the profile: {error:#}")));
    let session = Arc::clone(
        &agent
            .hosted_base
            .as_ref()
            .unwrap_or_else(|| fail("a session built from config has no hosted base".into()))
            .security_policy,
    );

    let gate: Arc<dyn FsGate> = session.clone();
    let decision = authorize_one(
        Arc::clone(&session),
        Box::new(FileReadTool::new(gate)),
        serde_json::json!({ "path": "notes.md" }),
    )
    .await;
    eprintln!(
        "privacy_mode_tests: decision={decision:?} session_privacy={:?}",
        session.privacy_mode
    );
    assert!(
        matches!(decision, GateDecision::Allow),
        "a read in a new session must be allowed: {decision:?}"
    );
    assert_eq!(session.privacy_mode, crate::config::PrivacyMode::LocalOnly);
    assert!(session.decides_tools_like(&process));
}
