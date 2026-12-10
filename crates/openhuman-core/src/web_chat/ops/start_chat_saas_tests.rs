use super::*;
use crate::config::Config;
use crate::core::runtime::{ContextOverlay, CoreContext, DispatchCtx, DomainSet};
use crate::tools::toolpacks::ToolGroups;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use tinyinference_llm::model::{ChatModel, ModelRequest, ModelResponse};

const CHILD: &str = "OPENHUMAN_TEST_SAAS_WEB_CHAT_MODEL_CHOICE";
const TEST_NAME: &str =
    "web_chat::ops::start_chat::saas_tests::a_profile_chat_keeps_the_operator_chat_provider";
const CHILD_PASSED: &str = "SAAS_WEB_CHAT_MODEL_CHOICE_CHILD_PASSED";
/// The chat surface's English copy for `chat_error.model_unavailable`.
const MODEL_UNAVAILABLE: &str =
    "The selected model isn't available on your provider. Check your model settings.";
/// Models that name a provider running on this host.
const HOST_RUN: [&str; 4] = [
    "claude-code:sonnet",
    "ollama:llama3",
    "local-openai:qwen",
    "claude_agent_sdk",
];

/// Counts the turns that reach a model. Installed through the factory's test
/// seam, so a turn that is accepted runs here and starts no model process.
struct CountingModel {
    inner: tinyagents_harness::testkit::ScriptedModel,
    calls: Arc<AtomicUsize>,
}

#[async_trait::async_trait]
impl ChatModel<()> for CountingModel {
    async fn invoke(
        &self,
        state: &(),
        request: ModelRequest,
    ) -> tinyinference_llm::Result<ModelResponse> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.inner.invoke(state, request).await
    }
}

/// How many more model calls than `before` arrive within a short wait.
async fn calls_after(calls: &AtomicUsize, before: usize) -> usize {
    for _ in 0..200 {
        if calls.load(Ordering::SeqCst) > before {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    calls.load(Ordering::SeqCst) - before
}

/// The route a turn takes for each host-run model, without building a model.
/// The config carries the two fields web chat writes for that choice in
/// `web_chat/session.rs` `effective_session_config`: `default_model` (line 97)
/// and, for a qualified local or built-in route, `chat_provider` (lines
/// 119-123). The bare `claude_agent_sdk` sets only `default_model`.
#[test]
fn a_host_run_model_choice_names_a_host_run_route() {
    use tinyinference_providers::route::{ProviderRoute, RouteKind};
    for model in HOST_RUN {
        let mut config = Config {
            default_model: Some(model.to_string()),
            ..Config::default()
        };
        if model.contains(':') {
            config.chat_provider = Some(model.to_string());
            let kind = ProviderRoute::parse(model).unwrap().kind();
            assert!(
                matches!(
                    kind,
                    RouteKind::Local(_) | RouteKind::ClaudeCode | RouteKind::ClaudeAgentSdk
                ),
                "{model}: {kind:?}"
            );
        }
        assert_eq!(
            crate::inference::provider::provider_for_role("chat", &config),
            model,
            "chat route for {model}"
        );
    }
}

/// A profile's web chat runs on the operator's providers whichever entry it
/// comes through: the `channel_web_chat` RPC and the socket `chat:start`
/// (which calls `start_chat` directly). SaaS mode is process-wide, so the
/// checks run in a child process of this test binary.
#[test]
fn a_profile_chat_keeps_the_operator_chat_provider() {
    if std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", TEST_NAME, "--nocapture"])
            .env(CHILD, "1")
            // A failing run shows why an accepted turn did not reach the model.
            .env("RUST_LOG", "warn")
            .output()
            .unwrap();
        assert!(
            output.status.success()
                && String::from_utf8_lossy(&output.stdout).contains(CHILD_PASSED),
            "isolated SaaS web chat test process failed or ran zero tests:\n{}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        return;
    }

    let _ = env_logger::builder().is_test(true).try_init();
    crate::core::runtime::mode::lock_mode(crate::core::runtime::Mode::Saas).unwrap();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            // The subject is the model choice, not the input screen. This
            // profile context gives the screen no configuration, so it would
            // hold every message; with security off for this thread the
            // message is allowed and each request reaches the model choice.
            let _security_off = crate::security::switch::off_for_this_thread();
            let calls = Arc::new(AtomicUsize::new(0));
            let _model = crate::inference::provider::factory::test_provider_override::install_model(
                Arc::new(CountingModel {
                    inner: tinyagents_harness::testkit::ScriptedModel::replies(vec!["done"; 64]),
                    calls: Arc::clone(&calls),
                }),
            );
            let tmp = tempfile::tempdir().unwrap();
            let config = Config {
                workspace_dir: tmp.path().join("workspace"),
                action_dir: tmp.path().join("workspace"),
                config_path: tmp.path().join("config.toml"),
                ..Config::default()
            };
            let profile = CoreContext::for_test_with_config(DomainSet::kernel(), config.clone())
                .derive_with(
                    ContextOverlay::new(config, DomainSet::kernel(), ToolGroups::none())
                        .profile("model-choice"),
                );
            let unrefused = CoreContext::scope(profile, async {
                let ctx = DispatchCtx::host_default();
                let mut unrefused = Vec::new();
                for (index, model) in HOST_RUN.into_iter().enumerate() {
                    let socket_thread = format!("thread-model-choice-socket-{index}");
                    let before = calls.load(Ordering::SeqCst);
                    let socket = start_chat(
                        &ctx,
                        "client-model-choice",
                        &socket_thread,
                        "hello",
                        Some(model.to_string()),
                        None,
                        None,
                        None,
                        ChatRequestMetadata::default(),
                    )
                    .await
                    .map_err(|error| error.to_string());
                    if socket.as_ref().err().map(String::as_str) != Some(MODEL_UNAVAILABLE) {
                        let reached = calls_after(&calls, before).await;
                        unrefused.push(format!(
                            "socket chat start with {model}: {socket:?}; model calls {reached}"
                        ));
                    }

                    let rpc_thread = format!("thread-model-choice-rpc-{index}");
                    let before = calls.load(Ordering::SeqCst);
                    let rpc = super::super::channel_ops::channel_web_chat_with_attachments(
                        &ctx,
                        "client-model-choice",
                        &rpc_thread,
                        "hello",
                        Some(model.to_string()),
                        None,
                        None,
                        None,
                        None,
                        ChatRequestMetadata::default(),
                        None,
                        None,
                        None,
                    )
                    .await
                    .map(|_| "accepted");
                    if rpc.as_ref().err().map(String::as_str) != Some(MODEL_UNAVAILABLE) {
                        let reached = calls_after(&calls, before).await;
                        unrefused.push(format!(
                            "web chat RPC with {model}: {rpc:?}; model calls {reached}"
                        ));
                    }
                }
                unrefused
            })
            .await;
            assert!(
                unrefused.is_empty() && calls.load(Ordering::SeqCst) == 0,
                "every host-run model must get the model-unavailable reply and reach no model \
                 (model calls {}):\n{}",
                calls.load(Ordering::SeqCst),
                unrefused.join("\n")
            );
        });
    println!("{CHILD_PASSED}");
}
