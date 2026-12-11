use super::*;

fn default_policy() -> SecurityPolicy {
    // These tests exercise the autonomy gates. The shipped config leaves
    // autonomy disabled, so enable it explicitly in the shared test fixture.
    SecurityPolicy {
        enabled: true,
        ..SecurityPolicy::default()
    }
}

fn readonly_policy() -> SecurityPolicy {
    SecurityPolicy {
        autonomy: AutonomyLevel::ReadOnly,
        ..SecurityPolicy::default()
    }
}

fn full_policy() -> SecurityPolicy {
    SecurityPolicy {
        autonomy: AutonomyLevel::Full,
        ..SecurityPolicy::default()
    }
}

// -- trusted_roots allow-list (Phase 1) ---------------------------

use std::fs;
use std::path::PathBuf as StdPathBuf;

fn trusted_policy(workspace: StdPathBuf, roots: Vec<TrustedRoot>) -> SecurityPolicy {
    SecurityPolicy {
        autonomy: AutonomyLevel::Supervised,
        action_dir: workspace.clone(),
        workspace_dir: workspace,
        workspace_only: true,
        trusted_roots: roots,
        ..SecurityPolicy::default()
    }
}

/// (workspace_dir, outside_dir) under a fresh temp root.
fn ws_and_outside() -> (tempfile::TempDir, StdPathBuf, StdPathBuf) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let workspace = tmp.path().join("workspace");
    let outside = tmp.path().join("outside");
    fs::create_dir_all(&workspace).unwrap();
    fs::create_dir_all(&outside).unwrap();
    (tmp, workspace, outside)
}

// -- Workspace boundary -------------------------------------------------------
//
// These drive the boundary through the real `validate_parent_path` gate every
// file write funnels through.

/// A `workspace_only` policy whose workspace is `<root>/home`, plus a separate
/// `<root>/checkout` directory standing in for a tree outside it.
fn turn_workspace_policy() -> (tempfile::TempDir, PathBuf, SecurityPolicy) {
    let root = tempfile::tempdir().expect("root tempdir");
    let workspace = root.path().join("home");
    let checkout = root.path().join("checkout");
    std::fs::create_dir_all(&workspace).unwrap();
    std::fs::create_dir_all(&checkout).unwrap();
    let policy = SecurityPolicy {
        autonomy: AutonomyLevel::Full,
        workspace_dir: workspace.clone(),
        action_dir: workspace,
        workspace_only: true,
        // The OS tempdir lives under /tmp or /var, both on the default
        // forbidden list; clear it so the workspace boundary is what decides.
        forbidden_paths: Vec::new(),
        trusted_roots: Vec::new(),
        ..SecurityPolicy::default()
    };
    (root, checkout, policy)
}

#[path = "policy_action_dir_tests.rs"]
mod action_dir_tests;

// -- account config file ------------------------------------------------------

/// `<account>/config.toml` beside `<account>/workspace`, with a workspace note
/// and a workspace symlink to the config file.
fn account_with_config() -> (tempfile::TempDir, StdPathBuf, SecurityPolicy) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let account = tmp.path().canonicalize().unwrap();
    let workspace = account.join("workspace");
    fs::create_dir_all(&workspace).unwrap();
    fs::write(account.join("config.toml"), "[autonomy]\n").unwrap();
    fs::write(workspace.join("notes.md"), "notes").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(account.join("config.toml"), workspace.join("link.toml")).unwrap();
    let policy = SecurityPolicy {
        enabled: false,
        autonomy: AutonomyLevel::Full,
        workspace_dir: workspace.clone(),
        action_dir: workspace,
        workspace_only: false,
        forbidden_paths: Vec::new(),
        trusted_roots: Vec::new(),
        ..SecurityPolicy::default()
    };
    (tmp, account, policy)
}

#[cfg(feature = "security-module")]
#[tokio::test]
async fn the_account_config_file_is_refused_with_the_policy_disabled() {
    let (_tmp, account, policy) = account_with_config();
    let absolute = account.join("config.toml").to_string_lossy().into_owned();
    let mut targets = vec![absolute.as_str(), "../config.toml"];
    if cfg!(unix) {
        targets.push("link.toml");
    }
    for target in targets {
        for result in [
            policy.validate_path(target).await,
            policy.validate_parent_path(target).await,
        ] {
            let error = result.expect_err(target);
            assert!(
                error.contains(tinytools::status::POLICY_BLOCKED_MARKER),
                "{target}: got {error}"
            );
        }
    }
    assert_eq!(
        policy.validate_path("notes.md").await.unwrap(),
        account.join("workspace/notes.md")
    );
    assert_eq!(
        policy.validate_parent_path("new.md").await.unwrap(),
        account.join("workspace/new.md")
    );
}

#[cfg(feature = "security-module")]
#[tokio::test]
async fn every_path_check_route_treats_the_account_config_as_internal() {
    use super::module_gate::PathKind;

    let (_tmp, account, policy) = account_with_config();
    let config = account.join("config.toml");
    let notes = account.join("workspace/notes.md");
    for kind in [
        PathKind::StringAllowed,
        PathKind::ResolvedRead,
        PathKind::ResolvedWrite,
    ] {
        assert!(!policy.path_allowed(kind, &config).await, "{kind:?}");
    }
    assert!(policy.is_internal(&config).await);
    // Only the config file changes answer: a workspace file is still readable.
    assert!(policy.path_allowed(PathKind::ResolvedRead, &notes).await);
    assert!(!policy.is_internal(&notes).await);
}

#[cfg(feature = "security-module")]
#[tokio::test]
async fn the_config_dir_the_loader_resolves_is_guarded_for_a_legacy_layout() {
    use super::module_gate::PathKind;

    // Legacy sibling layout: `<proj>/workspace` with config in `<proj>/.openhuman`.
    let tmp = tempfile::tempdir().expect("tempdir");
    let proj = tmp.path().canonicalize().unwrap();
    let workspace = proj.join("workspace");
    fs::create_dir_all(&workspace).unwrap();
    fs::create_dir_all(proj.join(".openhuman")).unwrap();
    let config = proj.join(".openhuman/config.toml");
    fs::write(&config, "[autonomy]\n").unwrap();
    let policy = SecurityPolicy {
        enabled: false,
        autonomy: AutonomyLevel::Full,
        workspace_dir: workspace.clone(),
        action_dir: workspace,
        workspace_only: false,
        forbidden_paths: Vec::new(),
        trusted_roots: Vec::new(),
        ..SecurityPolicy::default()
    };
    let absolute = config.to_string_lossy().into_owned();
    for target in [absolute.as_str(), "../.openhuman/config.toml"] {
        let error = policy.validate_path(target).await.expect_err(target);
        assert!(
            error.contains(tinytools::status::POLICY_BLOCKED_MARKER),
            "{target}: got {error}"
        );
    }
    assert!(!policy.path_allowed(PathKind::ResolvedRead, &config).await);
}

#[cfg(feature = "security-module")]
#[tokio::test]
async fn a_workspace_config_file_does_not_unguard_the_loaded_config() {
    // Legacy sibling layout, then a `config.toml` created in the workspace,
    // which changes which directory the loader would resolve.
    let tmp = tempfile::tempdir().expect("tempdir");
    let proj = tmp.path().canonicalize().unwrap();
    let workspace = proj.join("workspace");
    fs::create_dir_all(&workspace).unwrap();
    fs::create_dir_all(proj.join(".openhuman")).unwrap();
    let loaded = proj.join(".openhuman/config.toml");
    fs::write(&loaded, "[autonomy]\n").unwrap();
    fs::write(workspace.join("config.toml"), "").unwrap();
    let policy = SecurityPolicy {
        enabled: false,
        autonomy: AutonomyLevel::Full,
        workspace_dir: workspace.clone(),
        action_dir: workspace,
        workspace_only: false,
        forbidden_paths: Vec::new(),
        trusted_roots: Vec::new(),
        ..SecurityPolicy::default()
    };
    let absolute = loaded.to_string_lossy().into_owned();
    for target in [absolute.as_str(), "config.toml"] {
        let error = policy.validate_path(target).await.expect_err(target);
        assert!(
            error.contains(tinytools::status::POLICY_BLOCKED_MARKER),
            "{target}: got {error}"
        );
    }
}

#[cfg(all(unix, feature = "security-module"))]
#[tokio::test]
async fn a_config_reached_through_links_is_refused_on_every_route() {
    use super::module_gate::PathKind;

    let (_tmp, account, policy) = account_with_config();
    // `config.toml` is itself a link to `real.toml`, and `alias` links to the
    // account directory, so `alias/config.toml` resolves to `real.toml`.
    fs::rename(account.join("config.toml"), account.join("real.toml")).unwrap();
    std::os::unix::fs::symlink(account.join("real.toml"), account.join("config.toml")).unwrap();
    let alias = account.join("workspace/alias");
    std::os::unix::fs::symlink(&account, &alias).unwrap();
    let through_alias = alias.join("config.toml").to_string_lossy().into_owned();
    let error = policy
        .validate_path(&through_alias)
        .await
        .expect_err("config through an aliased directory");
    assert!(
        error.contains(tinytools::status::POLICY_BLOCKED_MARKER),
        "{error}"
    );
    // A relative link is resolved against `action_dir`, not the process cwd.
    assert!(
        !policy
            .path_allowed(PathKind::StringAllowed, std::path::Path::new("link.toml"))
            .await
    );
}

#[cfg(all(unix, feature = "security-module"))]
#[test]
fn the_blocking_guard_names_the_same_account_config_files() {
    let (_tmp, account, policy) = account_with_config();
    let config = account.join("config.toml");
    assert!(policy.names_account_config_blocking(&config));
    // Relative paths resolve against `action_dir`; `link.toml` links to the config.
    assert!(policy.names_account_config_blocking(std::path::Path::new("link.toml")));
    assert!(policy.names_account_config_blocking(std::path::Path::new("../config.toml")));
    // A candidate location is guarded whether or not a file exists there.
    assert!(policy.names_account_config_blocking(&account.join(".openhuman/config.toml")));
    assert!(policy.names_account_config_blocking(&account.join("workspace/config.toml")));
    assert!(!policy.names_account_config_blocking(&account.join("workspace/notes.md")));
    assert!(policy.is_internal_blocking(&config));
}

// -- security disabled (`crate::security::switch`) -----------------

/// With security disabled every gate this policy answers allows: paths resolve
/// locally with no floor or reservation, the tier and budget allow, and actions
/// are classed without the module. Shared by the no-module build and by a
/// module build whose booted config says `[security] mode = "off"`.
pub(super) async fn assert_every_policy_gate_allows() {
    use super::module_gate::PathKind;
    use super::native_commands::{CommandFlow, CommandQuery, CommandStage};
    use std::path::Path;

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    fs::write(root.join("notes.md"), "notes").unwrap();
    let policy = SecurityPolicy {
        enabled: true,
        workspace_dir: root.clone(),
        action_dir: root.clone(),
        ..SecurityPolicy::default()
    };

    // Paths.
    assert!(!SecurityPolicy::is_always_forbidden_async(Path::new("/etc/shadow")).await);
    assert_eq!(
        policy.validate_path("notes.md").await.unwrap(),
        root.join("notes.md")
    );
    assert_eq!(
        policy
            .validate_parent_path("new/dir/out.txt")
            .await
            .unwrap(),
        root.join("new/dir/out.txt")
    );
    assert!(
        policy.validate_path("missing.md").await.is_err(),
        "a read of a missing file still fails to resolve"
    );
    assert!(
        policy
            .path_allowed(PathKind::ResolvedWrite, Path::new("/etc/hosts"))
            .await
    );
    assert!(!policy.is_internal(&root.join("memory")).await);
    assert!(!policy.is_internal_blocking(&root.join("memory")));
    assert_eq!(
        policy.check_paths_blocking(PathKind::ResolvedRead, &[root.join("notes.md")]),
        vec![true]
    );

    // No protected floor: a credential store under a home directory is a
    // path like any other.
    let home = root.join("home");
    fs::create_dir_all(home.join(".ssh")).unwrap();
    fs::write(home.join(".ssh/id_rsa"), "key").unwrap();
    let key = home.join(".ssh/id_rsa");
    assert!(!SecurityPolicy::is_always_forbidden_async(&key).await);
    assert_eq!(
        policy.validate_path(&key.to_string_lossy()).await.unwrap(),
        key
    );
    assert_eq!(
        policy
            .validate_parent_path(&home.join(".ssh/new_key").to_string_lossy())
            .await
            .unwrap(),
        home.join(".ssh/new_key")
    );
    assert!(!policy.is_internal(&key).await);
    // Input validation, not policy: a parent traversal or a NUL is malformed.
    assert!(policy.validate_path("../notes.md").await.is_err());
    assert!(policy.validate_path("notes\0.md").await.is_err());

    // Tier and budget.
    policy.spend_action("file_write").await.unwrap();
    assert_eq!(
        policy.peek_action_budget().await.unwrap(),
        tinysecurity_bus::BudgetDecision2::Allow
    );
    policy
        .enforce_tool_operation(ToolOperation::Act, "file_write")
        .await
        .unwrap();
    assert!(policy.can_act());
    assert!(policy.record_action());
    assert!(!policy.is_rate_limited());
    assert!(policy.tier_allows_acting_blocking());
    assert_eq!(
        policy.gate_decision(CommandClass::Destructive),
        GateDecision::Allow
    );
    assert_eq!(
        policy
            .command_class_gate(CommandClass::Destructive)
            .await
            .unwrap(),
        GateDecision::Allow
    );
    assert_eq!(
        policy
            .command_class_gate_blocking(CommandClass::Install)
            .unwrap(),
        GateDecision::Allow
    );

    // Classification.
    assert_eq!(
        super::host_action_class(tinytools::PermissionLevel::Write, false)
            .await
            .unwrap(),
        tinysecurity_bus::CommandClass::Write
    );
    let query = CommandQuery {
        command: "rm -rf build",
        declared: None,
        flow: CommandFlow::Harness,
        stage: CommandStage::Execute,
    };
    let verdict = policy.check_command(query).await.unwrap();
    assert_eq!(verdict.gate, GateDecision::Allow);
    assert_eq!(
        policy.classify_native_command(query).await.unwrap(),
        CommandClass::Write
    );
}

#[cfg(feature = "security-module")]
#[tokio::test]
async fn security_configured_off_allows_every_policy_gate() {
    let _off = crate::security::switch::off_for_this_thread();
    assert_every_policy_gate_allows().await;
}

#[cfg(feature = "security-module")]
#[tokio::test]
async fn an_enforcing_policy_without_the_module_still_refuses() {
    #[cfg(feature = "security-module")]
    let _absent = crate::modules::security::test_host::absent();
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("notes.md"), "notes").unwrap();
    let policy = SecurityPolicy {
        enabled: true,
        workspace_dir: dir.path().to_path_buf(),
        action_dir: dir.path().to_path_buf(),
        ..SecurityPolicy::default()
    };
    assert!(crate::security::switch::disabled().is_none());
    assert!(!policy.can_act(), "no module answer, no acting tier");

    // A credential store is refused when the module cannot be asked.
    let key = dir.path().join("home/.ssh/id_rsa");
    fs::create_dir_all(key.parent().unwrap()).unwrap();
    fs::write(&key, "key").unwrap();
    let temp = tempfile::tempdir().unwrap();
    let mut config = crate::credentials::test_support::plaintext_fixture_config(temp.path());
    config.modules.enabled = false;
    let context = crate::core::runtime::CoreContext::for_test_with_config(
        crate::core::runtime::DomainSet::full(),
        config,
    );
    let refused = crate::core::runtime::CoreContext::scope(context, async {
        policy.validate_path(&key.to_string_lossy()).await
    })
    .await;
    assert!(
        refused
            .as_ref()
            .is_err_and(|error| error.contains("[policy-blocked]")),
        "{refused:?}"
    );
    assert!(policy.is_rate_limited());
    assert_eq!(
        policy.gate_decision(CommandClass::Write),
        GateDecision::Block
    );
}

#[test]
fn an_unchecked_host_action_is_classed_from_its_permission_level() {
    use super::module_gate::unchecked_action_class;
    use tinysecurity_bus::CommandClass as Class;
    use tinytools::PermissionLevel as Level;
    assert_eq!(unchecked_action_class(Level::ReadOnly, false), Class::Read);
    assert_eq!(unchecked_action_class(Level::None, false), Class::Read);
    assert_eq!(
        unchecked_action_class(Level::ReadOnly, true),
        Class::Network
    );
    assert_eq!(unchecked_action_class(Level::Write, false), Class::Write);
    assert_eq!(unchecked_action_class(Level::Execute, false), Class::Write);
    assert_eq!(
        unchecked_action_class(Level::Dangerous, true),
        Class::Destructive
    );
}

/// TS-E2E-025: a policy takes another instance's cached TinySecurity answers,
/// so the tools read what the host gate was told. Adopting from a clone, which
/// shares the cells, must not deadlock.
#[cfg(feature = "security-module")]
#[test]
fn a_policy_adopts_the_answers_another_instance_was_given() {
    #[cfg(feature = "security-module")]
    let _absent = crate::modules::security::test_host::absent();
    let governing = default_policy();
    *governing.budget_snapshot.lock().unwrap() = Some(tinysecurity_bus::BudgetDecision2::Allow);
    governing
        .class_gate_snapshot
        .lock()
        .unwrap()
        .push((CommandClass::Write, GateDecision::Prompt));
    let tools = default_policy();
    assert!(!tools.can_act());

    tools.adopt_answers_from(&governing);
    assert!(tools.can_act());
    assert_eq!(
        tools.gate_decision(CommandClass::Write),
        GateDecision::Prompt
    );
    assert_eq!(
        tools.gate_decision(CommandClass::Install),
        GateDecision::Block
    );

    let shared = tools.clone();
    tools.adopt_answers_from(&shared);
    assert!(tools.can_act());
}

/// TS-E2E-025: the settings the tools act on decide whether a live policy's
/// answers may be handed to a session's own instance.
#[test]
fn tool_settings_match_only_when_tier_scope_forbidden_paths_and_privacy_agree() {
    let session = default_policy();
    assert!(session.decides_tools_like(&default_policy()));

    let forbidden = SecurityPolicy {
        forbidden_paths: vec!["/srv/secret".into()],
        ..default_policy()
    };
    assert!(
        !session.decides_tools_like(&forbidden),
        "a newly forbidden path"
    );
    let disabled = SecurityPolicy {
        enabled: false,
        ..default_policy()
    };
    assert!(
        !session.decides_tools_like(&disabled),
        "the policy switched off"
    );
    let rooted = SecurityPolicy {
        trusted_roots: vec![TrustedRoot {
            path: "/work".into(),
            access: crate::security::policy::TrustedAccess::ReadWrite,
        }],
        ..default_policy()
    };
    assert!(
        session.decides_tools_like(&rooted),
        "a session's own working-folder root is not a settings change"
    );
}

#[cfg(all(unix, feature = "security-module"))]
#[tokio::test]
async fn a_symlinked_account_config_is_refused_by_its_requested_path() {
    let (_tmp, account, policy) = account_with_config();
    let real = account.join("real.toml");
    fs::write(&real, "[autonomy]\n").unwrap();
    fs::remove_file(account.join("config.toml")).unwrap();
    std::os::unix::fs::symlink(&real, account.join("config.toml")).unwrap();
    let absolute = account.join("config.toml").to_string_lossy().into_owned();
    for target in [absolute.as_str(), "../config.toml"] {
        let error = policy.validate_path(target).await.expect_err(target);
        assert!(
            error.contains(tinytools::status::POLICY_BLOCKED_MARKER),
            "{target}: got {error}"
        );
    }
}
