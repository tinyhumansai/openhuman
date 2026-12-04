use super::*;
use crate::config::Config;
use crate::core::runtime::{ContextOverlay, CoreContext, DispatchCtx, DomainSet};
use crate::tools::toolpacks::ToolGroups;

const CHILD: &str = "OPENHUMAN_TEST_SAAS_WEB_CHAT_MODEL_CHOICE";
const TEST_NAME: &str =
    "web_chat::ops::start_chat::saas_tests::a_profile_chat_keeps_the_operator_chat_provider";
const CHILD_PASSED: &str = "SAAS_WEB_CHAT_MODEL_CHOICE_CHILD_PASSED";
/// The chat surface's English copy for `chat_error.model_unavailable`.
const MODEL_UNAVAILABLE: &str =
    "The selected model isn't available on your provider. Check your model settings.";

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

    crate::core::runtime::mode::lock_mode(crate::core::runtime::Mode::Saas).unwrap();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
        .block_on(async {
            // The subject is the model choice, not the input screen: the
            // screen allows the message so each request reaches that choice.
            let _scan = crate::security::prompt_injection::install_allowing_prompt_scan();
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
                for model in [
                    "claude-code:sonnet",
                    "ollama:llama3",
                    "local-openai:qwen",
                    "claude_agent_sdk",
                ] {
                    let socket = start_chat(
                        &ctx,
                        "client-model-choice",
                        "thread-model-choice",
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
                        unrefused.push(format!("socket chat start with {model}: {socket:?}"));
                    }

                    let rpc = super::super::channel_ops::channel_web_chat_with_attachments(
                        &ctx,
                        "client-model-choice",
                        "thread-model-choice",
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
                        unrefused.push(format!("web chat RPC with {model}: {rpc:?}"));
                    }
                }
                unrefused
            })
            .await;
            assert!(
                unrefused.is_empty(),
                "every host-run model must get the model-unavailable reply:\n{}",
                unrefused.join("\n")
            );
        });
    println!("{CHILD_PASSED}");
}
