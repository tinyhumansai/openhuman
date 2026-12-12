use super::*;

/// A flow grant is saved for the profile the decision was made under, even when
/// the active profile changes before the grant is written.
#[tokio::test]
async fn a_flow_grant_stays_with_the_profile_it_was_decided_under() {
    let (gate, dir) = test_gate();
    let decided_under = gate.config_snapshot();
    let next = TempDir::new().unwrap();
    gate.rebind(&Config {
        workspace_dir: next.path().to_path_buf(),
        ..Config::default()
    });

    gate.insert_flow_trust_for(decided_under, "flow-1", "shell")
        .unwrap();
    gate.insert_flow_trust("flow-1", "http_request").unwrap();

    assert_eq!(
        stub_of(&gate).grant_workspaces(),
        [dir.path().to_path_buf(), next.path().to_path_buf()]
    );
}

/// A whole-tool grant is saved for the profile whose settings listed the tool,
/// even when the active profile changes before the grant is written.
#[tokio::test]
async fn a_tool_grant_stays_with_the_profile_whose_settings_listed_it() {
    let (gate, dir) = test_gate();
    let edited = gate.config_snapshot();
    let next = TempDir::new().unwrap();
    gate.rebind(&Config {
        workspace_dir: next.path().to_path_buf(),
        ..Config::default()
    });
    let ctx = crate::core::runtime::DispatchCtx::process_default();

    gate.grant_tools_for(&ctx, edited, &["shell".to_owned()]);
    gate.grant_tools(&ctx, &["http_request".to_owned()]);

    assert_eq!(
        stub_of(&gate).grant_workspaces(),
        [dir.path().to_path_buf(), next.path().to_path_buf()]
    );
}
