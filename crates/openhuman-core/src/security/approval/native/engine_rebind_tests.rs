use super::*;

fn config_at(workspace: &std::path::Path) -> Config {
    Config {
        workspace_dir: workspace.to_path_buf(),
        ..Config::default()
    }
}

#[test]
fn a_rebound_engine_derives_its_subject_from_the_new_workspace() {
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let engine = NativeEngine::production(config_at(first.path()));
    let tenant = crate::core::runtime::Tenant::default();

    ApprovalEngine::rebind(&engine, &config_at(second.path()));

    let subject = NativeEngine::subject(&engine.config(), &tenant, Variant::Standard).unwrap();
    assert_eq!(subject.workspace, second.path().to_string_lossy());
}

async fn trusted_tools(engine: &NativeEngine) -> Vec<String> {
    engine
        .tool_trust(
            &crate::core::runtime::Tenant::default(),
            Variant::Standard,
            Posture::default(),
        )
        .await
        .expect("list tool trust")
        .into_iter()
        .map(|entry| entry.tool)
        .collect()
}

/// Runs against the staged TinySecurity module (`OPENHUMAN_TEST_MODULES_STAGED=1`)
/// and is skipped elsewhere, so it never downloads a release.
#[tokio::test(flavor = "multi_thread")]
async fn a_rebound_engine_keeps_each_workspaces_tool_trust_apart() {
    if std::env::var("OPENHUMAN_TEST_MODULES_STAGED").as_deref() != Ok("1") {
        eprintln!("skipped: no staged TinySecurity module");
        return;
    }
    let first = tempfile::tempdir().unwrap();
    let second = tempfile::tempdir().unwrap();
    let engine = NativeEngine::production(config_at(first.path()));
    engine
        .grant_tool_trust(
            &crate::core::runtime::Tenant::default(),
            Variant::Standard,
            "gmail_send",
        )
        .await
        .expect("grant tool trust");
    assert_eq!(trusted_tools(&engine).await, ["gmail_send"]);

    ApprovalEngine::rebind(&engine, &config_at(second.path()));
    assert!(trusted_tools(&engine).await.is_empty());

    ApprovalEngine::rebind(&engine, &config_at(first.path()));
    assert_eq!(trusted_tools(&engine).await, ["gmail_send"]);
}
