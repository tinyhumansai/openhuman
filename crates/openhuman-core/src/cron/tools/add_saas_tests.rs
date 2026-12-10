use super::*;
use crate::config::Config;
use crate::core::runtime::{ContextOverlay, CoreContext, DomainSet};
use crate::tools::toolpacks::ToolGroups;

const CHILD: &str = "OPENHUMAN_TEST_SAAS_CRON_ADD_MODEL_CHOICE";
const TEST_NAME: &str =
    "cron::tools::add::saas_tests::a_profile_cron_job_keeps_the_operator_providers";
const CHILD_PASSED: &str = "SAAS_CRON_ADD_MODEL_CHOICE_CHILD_PASSED";
/// Models that name a provider running on this host.
const HOST_RUN: [&str; 3] = ["claude-code:sonnet", "ollama:llama3", "local-openai:qwen"];

/// A profile's scheduled agent job runs on the operator's providers: a model
/// that runs on this host is refused when the job is added. SaaS mode is
/// process-wide, so the checks run in a child process of this test binary.
#[test]
fn a_profile_cron_job_keeps_the_operator_providers() {
    if std::env::var_os(CHILD).is_none() {
        let output = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", TEST_NAME, "--nocapture"])
            .env(CHILD, "1")
            .output()
            .unwrap();
        assert!(
            output.status.success()
                && String::from_utf8_lossy(&output.stdout).contains(CHILD_PASSED),
            "isolated SaaS cron_add test process failed or ran zero tests:\n{}\n{}",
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
            let tmp = tempfile::tempdir().unwrap();
            let config = Config {
                workspace_dir: tmp.path().join("workspace"),
                action_dir: tmp.path().join("workspace"),
                config_path: tmp.path().join("config.toml"),
                ..Config::default()
            };
            let tool = CronAddTool::new(
                Arc::new(config.clone()),
                Arc::new(SecurityPolicy::from_config(
                    &config.autonomy,
                    &config.workspace_dir,
                    &config.workspace_dir,
                )),
            );
            let profile = CoreContext::for_test_with_config(DomainSet::kernel(), config.clone())
                .derive_with(
                    ContextOverlay::new(config, DomainSet::kernel(), ToolGroups::none())
                        .profile("cron-model-choice"),
                );
            CoreContext::scope(profile, async {
                for model in HOST_RUN {
                    let result = tool
                        .execute(serde_json::json!({
                            "schedule": { "kind": "cron", "expr": "*/5 * * * *" },
                            "job_type": "agent",
                            "prompt": "check in",
                            "model": model
                        }))
                        .await
                        .unwrap();
                    assert!(
                        result.is_error,
                        "{model} was accepted: {:?}",
                        result.output()
                    );
                    assert!(
                        result.output().contains("not available for scheduled jobs"),
                        "{model}: {:?}",
                        result.output()
                    );
                }
            })
            .await;
        });
    println!("{CHILD_PASSED}");
}
