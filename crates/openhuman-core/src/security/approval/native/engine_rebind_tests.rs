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
    let before = engine.subject(&tenant, Variant::Standard).unwrap();

    ApprovalEngine::rebind(&engine, &config_at(second.path()));

    let after = engine.subject(&tenant, Variant::Standard).unwrap();
    assert_ne!(before.workspace, after.workspace);
    assert_eq!(after.workspace, second.path().to_string_lossy());
}
