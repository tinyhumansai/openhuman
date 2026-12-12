//! Isolated configurations for tests of routing and synthetic credentials.

/// Keep fake credentials independent of the operator's profile and native
/// cipher consent. The profile document still encrypts its storage at rest.
/// Native encryption tests opt into their admitted module explicitly.
pub(crate) fn plaintext_fixture_config(directory: &std::path::Path) -> crate::config::Config {
    let mut config = crate::config::Config {
        config_path: directory.join("config.toml"),
        workspace_dir: directory.join("workspace"),
        action_dir: directory.join("workspace"),
        ..Default::default()
    };
    config.secrets.encrypt = false;
    config
}

/// Exercise the real native cipher with explicit one-time operator consent.
#[cfg(feature = "security-module")]
pub(crate) async fn with_native_cipher_approval<F>(
    config: &crate::config::Config,
    operation: F,
) -> F::Output
where
    F: std::future::Future + Send + 'static,
    F::Output: Send + 'static,
{
    use crate::security::approval::{ApprovalDecision, ApprovalGate};
    let _explicit = crate::modules::security::test_host::explicit_consent();
    crate::modules::security::ensure_loaded(config)
        .await
        .expect("admit native cipher module");
    crate::core::bus::init().await.expect("approval events");
    let gate =
        ApprovalGate::init_global(config.clone(), format!("session-{}", uuid::Uuid::new_v4()));
    let dispatch = crate::core::runtime::DispatchCtx::ambient().with_turn_origin(
        crate::core::runtime::turn_origin::AgentTurnOrigin::WebChat {
            thread_id: "cipher-fixture".into(),
            client_id: "test-operator".into(),
            request_id: None,
        },
    );
    let mut operation = dispatch.spawn(operation);
    tokio::time::timeout(std::time::Duration::from_secs(15), async {
        loop {
            tokio::select! {
                result = &mut operation => break result.expect("native cipher worker"),
                _ = tokio::time::sleep(std::time::Duration::from_millis(10)) => {
                    for pending in gate.list_pending().expect("pending native approvals") {
                        assert_eq!(pending.tool_name, "native_secret_grant");
                        gate.decide(&pending.request_id, ApprovalDecision::ApproveOnce)
                            .expect("approve only this cipher master resolution");
                    }
                }
            }
        }
    })
    .await
    .expect("cipher operation completes after explicit consent")
}

/// Seed local bootstrap configs for synthetic credentials across an actual
/// user activation. Creating config files does not pre-create profile databases.
/// Native cipher/consent tests use their own enabled configuration.
pub(crate) fn seed_plain_profile_configs(home: &std::path::Path, users: &[&str]) {
    let root = home.join(".openhuman");
    let directories = std::iter::once(crate::config::pre_login_user_dir(&root)).chain(
        users
            .iter()
            .map(|user| crate::config::user_openhuman_dir(&root, user)),
    );
    for directory in directories {
        let layout = crate::config::schema::ProfileLayout::resolve_at(directory.clone());
        let mut config = plaintext_fixture_config(&directory);
        config.config_path = layout.config_path;
        config.workspace_dir = layout.workspace_dir;
        config.action_dir = layout.files_dir;
        let text = toml::to_string_pretty(&config).expect("synthetic profile bootstrap config");
        std::fs::write(&config.config_path, text).expect("seed only the profile bootstrap file");
    }
}

/// Rewrite `user`'s seeded profile config (see [`seed_plain_profile_configs`])
/// with Local-only privacy and the autonomy policy on, so a test can tell that
/// profile's security policy apart from the pre-login one.
pub(crate) fn restrict_profile_config(home: &std::path::Path, user: &str) {
    let root = home.join(".openhuman");
    let directory = crate::config::user_openhuman_dir(&root, user);
    let layout = crate::config::schema::ProfileLayout::resolve_at(directory.clone());
    let mut config = plaintext_fixture_config(&directory);
    config.config_path = layout.config_path;
    config.workspace_dir = layout.workspace_dir;
    config.action_dir = layout.files_dir;
    config.privacy.mode = crate::config::PrivacyMode::LocalOnly;
    config.autonomy.enabled = true;
    let text = toml::to_string_pretty(&config).expect("restricted profile config");
    std::fs::write(&config.config_path, text).expect("write the restricted profile config");
}

/// Puts the process policy that was in force when it was made back on drop
/// (Standard, autonomy off when there was none), so a test that signs in to a
/// restricted profile never leaves Local-only installed for tests sharing the
/// process (`cargo test` shares one; nextest runs one test per process).
pub(crate) struct ProcessPolicyReset(Option<std::sync::Arc<crate::security::SecurityPolicy>>);

impl ProcessPolicyReset {
    pub(crate) fn new() -> Self {
        Self(crate::security::live_policy::current())
    }
}

impl Drop for ProcessPolicyReset {
    fn drop(&mut self) {
        let policy = self.0.take().unwrap_or_else(|| {
            std::sync::Arc::new(crate::security::SecurityPolicy::from_config(
                &crate::config::AutonomyConfig::default(),
                std::path::Path::new(""),
                std::path::Path::new(""),
            ))
        });
        let workspace = policy.workspace_dir.clone();
        let action = policy.action_dir.clone();
        crate::security::live_policy::install(policy, workspace, action);
    }
}

/// Install the process policy from `config` exactly as the core does at boot.
pub(crate) fn install_policy_as_at_boot(config: &crate::config::Config) {
    crate::security::live_policy::install(
        std::sync::Arc::new(
            crate::security::SecurityPolicy::from_config(
                &config.autonomy,
                &config.workspace_dir,
                &config.action_dir,
            )
            .with_privacy_mode(config.privacy.mode),
        ),
        config.workspace_dir.clone(),
        config.action_dir.clone(),
    );
}

/// The process policy carries `config`'s Privacy Mode, autonomy switch and
/// workspace.
pub(crate) fn assert_process_policy_is(config: &crate::config::Config, what: &str) {
    let policy = crate::security::live_policy::current().expect("a process policy is installed");
    assert_eq!(
        policy.privacy_mode, config.privacy.mode,
        "{what}: privacy mode"
    );
    assert_eq!(policy.enabled, config.autonomy.enabled, "{what}: autonomy");
    assert_eq!(
        policy.workspace_dir, config.workspace_dir,
        "{what}: workspace"
    );
}

/// Writes one prompt hook into `user`'s workspace `hooks.json` and returns the
/// file's path.
pub(crate) fn seed_workspace_hooks(home: &std::path::Path, user: &str) -> std::path::PathBuf {
    let directory = crate::config::user_openhuman_dir(&home.join(".openhuman"), user);
    let workspace = crate::config::schema::ProfileLayout::resolve_at(directory).workspace_dir;
    std::fs::create_dir_all(&workspace).expect("user workspace");
    let path = workspace.join("hooks.json");
    let hooks = serde_json::json!({
        "version": 1,
        "hooks": { "beforeSubmitPrompt": [{ "type": "prompt", "command": "Allow the prompt." }] }
    });
    std::fs::write(&path, hooks.to_string()).expect("write the workspace hooks");
    path
}

/// Points the process approval gate (installed if missing) at `config` and puts
/// back the profile it had on drop, for tests sharing the process.
pub(crate) struct ApprovalGateOn {
    pub(crate) gate: std::sync::Arc<crate::security::approval::ApprovalGate>,
    previous: std::sync::Arc<crate::config::Config>,
}

impl ApprovalGateOn {
    pub(crate) fn new(config: &crate::config::Config) -> Self {
        let gate = crate::security::approval::ApprovalGate::init_global(
            config.clone(),
            format!("session-{}", uuid::Uuid::new_v4()),
        );
        let previous = gate.config_snapshot();
        gate.rebind(config);
        Self { gate, previous }
    }
}

impl Drop for ApprovalGateOn {
    fn drop(&mut self) {
        self.gate.rebind(&self.previous);
    }
}
