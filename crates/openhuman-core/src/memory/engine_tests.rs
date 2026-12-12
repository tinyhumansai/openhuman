use super::*;
use crate::credentials::{AuthService, APP_SESSION_PROVIDER, DEFAULT_AUTH_PROFILE_NAME};
use crate::memory::test_fixtures::config_in;

struct ClearInstalledHostEngine;

impl Drop for ClearInstalledHostEngine {
    fn drop(&mut self) {
        clear_host_engine();
    }
}

struct RemoveTestEngine(std::path::PathBuf);

impl Drop for RemoveTestEngine {
    fn drop(&mut self) {
        remove_test_engine(&self.0);
    }
}

fn off_reason(binding: Binding) -> String {
    match binding {
        Binding::Off { reason, .. } => reason,
        Binding::On(bound) => panic!("expected off, bound {}", bound.id),
    }
}

async fn assert_host_scrubbing(
    bound: BoundEngine,
    reference: &tinymemory_api::conformance::ReferenceEngine,
) {
    const SECRET: &str = "sk-ant-api03-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
    const PHONE: &str = "+15551234567";
    const BARE_NUMBER: &str = "79927398713";

    bound
        .engine
        .store(tinymemory_api::StoreItem::document(
            format!("contact {PHONE}; key={SECRET}; reference {BARE_NUMBER}"),
            tinymemory_api::MemoryMeta::default(),
        ))
        .await
        .expect("the bound engine accepts the test item");

    let saved = reference
        .list(tinymemory_api::ListRequest::new(
            tinymemory_api::MetaFilter::default(),
            5,
        ))
        .await
        .expect("reference engine lists the saved item");
    let text = saved
        .items
        .iter()
        .find(|hit| hit.text.contains(BARE_NUMBER))
        .map(|hit| hit.text.as_str())
        .expect("the corroborated host policy preserves an unqualified number");

    assert!(
        !text.contains(SECRET),
        "credentials are scrubbed before store"
    );
    assert!(
        !text.contains(PHONE),
        "phone numbers are scrubbed before store"
    );
}

#[tokio::test]
async fn read_only_inspection_engines_use_the_native_host_scrub_policy() {
    let reference = Arc::new(tinymemory_api::conformance::ReferenceEngine::new());
    let guarded = guard_read_only_engine(reference.clone());
    let bound = BoundEngine {
        id: reference.descriptor().id.to_string(),
        endpoint: "doctor://inspection".to_owned(),
        engine: guarded,
    };

    assert_host_scrubbing(bound, &reference).await;
}

#[tokio::test]
async fn read_only_inspection_uses_the_current_v3_user_root_only_for_v3_layout() {
    let mut config = crate::config::Config::default();
    config.config_path =
        "/home/operator/.openhuman/users/6512ab0f6512ab0f6512ab0f/config.toml".into();

    assert_eq!(inspection_layout_root(&config).unwrap(), None);

    config.memory.layout = crate::config::MemoryLayoutMode::V3;
    assert_eq!(
        inspection_layout_root(&config).unwrap().as_deref(),
        Some("org:6512ab0f6512ab0f6512ab0f")
    );

    config.config_path = "/home/operator/.openhuman/config.toml".into();
    assert_eq!(
        inspection_layout_root(&config),
        Err(ReadOnlyEngineError::CredentialsUnavailable)
    );
}

#[tokio::test]
async fn installed_host_engine_binding_uses_the_host_scrub_policy() {
    const CHILD_FLAG: &str = "OPENHUMAN_MEMORY_HOST_POLICY_CHILD";
    const CHILD_MARKER: &str = "HOST_ENGINE_POLICY_CHILD_EXECUTED";

    if std::env::var_os(CHILD_FLAG).as_deref() != Some(std::ffi::OsStr::new("1")) {
        let exact_test =
            "memory::engine::tests::installed_host_engine_binding_uses_the_host_scrub_policy";
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .arg("--exact")
            .arg(exact_test)
            .arg("--nocapture")
            .env(CHILD_FLAG, "1")
            .output()
            .expect("test child starts");
        let stdout = String::from_utf8_lossy(&child.stdout);
        let stderr = String::from_utf8_lossy(&child.stderr);
        assert!(
            child.status.success(),
            "host-engine child failed: stdout={stdout}\nstderr={stderr}"
        );
        assert_eq!(
            stdout.matches(CHILD_MARKER).count(),
            1,
            "the exact child test must execute once: stdout={stdout}\nstderr={stderr}"
        );
        return;
    }

    let tmp = tempfile::tempdir().unwrap();
    let config = config_in(&tmp);
    let reference = Arc::new(tinymemory_api::conformance::ReferenceEngine::new());

    clear_host_engine();
    let _cleanup = ClearInstalledHostEngine;
    install_host_engine(reference.clone());
    let bound = resolve(&config)
        .await
        .engine()
        .expect("installed host engine binds");
    assert_host_scrubbing(bound, &reference).await;
    println!("{CHILD_MARKER}");
}

#[tokio::test]
async fn test_engine_binding_uses_the_host_scrub_policy() {
    let tmp = tempfile::tempdir().unwrap();
    let config = config_in(&tmp);
    let reference = Arc::new(tinymemory_api::conformance::ReferenceEngine::new());

    let _cleanup = RemoveTestEngine(config.workspace_dir.clone());
    install_test_engine(&config.workspace_dir, reference.clone());
    let bound = resolve(&config).await.engine().expect("test engine binds");
    assert_host_scrubbing(bound, &reference).await;
}

#[tokio::test]
async fn profile_engine_binding_uses_the_host_scrub_policy() {
    let tmp = tempfile::tempdir().unwrap();
    let profile_id = "6512ab0f6512ab0f6512ab0f";
    let mut config = config_in(&tmp);
    config.memory.agent_id = Some(profile_id.to_string());
    config.memory.root = Some(format!("user:{profile_id}"));
    let reference = Arc::new(tinymemory_api::conformance::ReferenceEngine::new());
    let capabilities = Arc::new(crate::profiles::capabilities::ProfileCapabilities::new(
        None,
        None,
        None,
        Default::default(),
        Vec::new(),
        Some(reference.clone()),
    ));
    let mut overrides = crate::agent::host_overrides::HostOverrides::default();
    overrides.profile_capabilities = Some(capabilities);
    let parent = crate::core::runtime::CoreContext::for_test(
        crate::core::runtime::DomainSet::full(),
        Some(config.workspace_dir.clone()),
    );
    let profile = parent.derive_with(
        crate::core::runtime::ContextOverlay::new(
            config.clone(),
            crate::core::runtime::DomainSet::full(),
            crate::tools::toolpacks::ToolGroups::none(),
        )
        .profile(profile_id)
        .host_overrides(Arc::new(overrides)),
    );

    crate::core::runtime::CoreContext::scope(profile, async {
        let bound = resolve(&config)
            .await
            .engine()
            .expect("profile engine binds with its forced root");
        assert_host_scrubbing(bound, &reference).await;
    })
    .await;
}

#[tokio::test]
async fn a_local_session_token_is_not_a_tinyhumans_credential() {
    let tmp = tempfile::tempdir().unwrap();
    let config = config_in(&tmp);
    AuthService::from_config(&config)
        .store_provider_token(
            APP_SESSION_PROVIDER,
            DEFAULT_AUTH_PROFILE_NAME,
            "desktop.test.local",
            std::collections::HashMap::new(),
            true,
        )
        .await
        .unwrap();
    assert!(!has_key(&config, TINYHUMANS_ENGINE).await);
}

#[tokio::test]
async fn tinyhumans_with_nothing_registered_is_unavailable() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = config_in(&tmp);
    config.memory.engine = TINYHUMANS_ENGINE.to_string();
    let binding = resolve(&config).await;
    assert!(!binding.is_on());
    assert!(!is_on(&config).await);
    match binding {
        Binding::Off {
            engine, endpoint, ..
        } => {
            assert_eq!(engine.as_deref(), Some(TINYHUMANS_ENGINE));
            assert_eq!(endpoint, None);
        }
        Binding::On(_) => unreachable!(),
    }
    let error = resolve(&config).await.engine().unwrap_err();
    assert_eq!(error.code(), "MEMORY_OFF");
}

#[tokio::test]
async fn unknown_and_blank_engine_ids_are_off() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = config_in(&tmp);
    config.memory.engine = "nope".to_string();
    assert!(off_reason(resolve(&config).await).contains("not available"));
    config.memory.engine = "  ".to_string();
    assert!(off_reason(resolve(&config).await).contains("no memory engine"));
    assert!(!has_key(&config, "nope").await);
}

#[tokio::test]
async fn cortexdb_is_off_until_a_key_is_stored_and_rebuilds_on_a_new_key() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = config_in(&tmp);
    config.memory.engine = CORTEXDB_ENGINE.to_string();
    let reason = off_reason(resolve(&config).await);
    assert!(reason.contains("CortexDB API key"), "{reason}");
    assert!(!has_key(&config, CORTEXDB_ENGINE).await);

    store_cortexdb_key(&config, "  cdb-key-one  ")
        .await
        .unwrap();
    assert_eq!(
        read_cortexdb_key(&config).await.unwrap().as_deref(),
        Some("cdb-key-one")
    );
    assert!(has_key(&config, CORTEXDB_ENGINE).await);
    let first = resolve(&config).await.engine().expect("bound");
    assert_eq!(first.id, CORTEXDB_ENGINE);
    assert_eq!(
        first.endpoint,
        tinymemory_integrations::cortex::CORTEX_API_ENDPOINT
    );

    store_cortexdb_key(&config, "cdb-key-two").await.unwrap();
    let second = resolve(&config).await.engine().expect("rebound");
    assert!(
        !Arc::ptr_eq(&first.engine, &second.engine),
        "a new key builds a new engine"
    );

    assert!(clear_cortexdb_key(&config).await.unwrap());
    assert!(!is_on(&config).await);
}

#[tokio::test]
async fn cortexdb_key_does_not_report_a_tinyhumans_credential() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = config_in(&tmp);
    config.memory.engine = CORTEXDB_ENGINE.to_string();
    store_cortexdb_key(&config, "cdb-key-only").await.unwrap();

    assert!(has_key(&config, CORTEXDB_ENGINE).await);
    assert!(!has_key(&config, TINYHUMANS_ENGINE).await);
}

#[tokio::test]
async fn switching_observed_actor_rebuilds_the_cortexdb_engine() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = config_in(&tmp);
    config.memory.engine = CORTEXDB_ENGINE.to_string();
    // Storing the key drops memory's reads, which takes the cache guard's read
    // side: it is stored before the write side is held.
    store_cortexdb_key(&config, "cdb-key-actor").await.unwrap();
    let _stable = CACHE_STABLE
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let off = resolve(&config).await.engine().expect("bound");
    assert!(
        Arc::ptr_eq(
            &off.engine,
            &resolve(&config).await.engine().expect("bound").engine
        ),
        "unchanged config reuses the engine"
    );

    config.memory.observed_actor = true;
    let on = resolve(&config).await.engine().expect("rebound");
    assert!(
        !Arc::ptr_eq(&off.engine, &on.engine),
        "the setting is part of the cache fingerprint"
    );
}

#[tokio::test]
async fn a_blank_cortexdb_key_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let config = config_in(&tmp);
    let error = store_cortexdb_key(&config, "   ").await.unwrap_err();
    assert_eq!(error.code(), "INVALID_REQUEST");
}

#[tokio::test]
async fn the_cache_fingerprint_never_contains_the_key() {
    let digest = key_digest("super-secret-key");
    assert_eq!(digest.len(), 16);
    assert!(!digest.contains("secret"));
    assert_eq!(digest, key_digest("super-secret-key"));
    assert_ne!(digest, key_digest("another-key"));
}

#[tokio::test]
async fn an_installed_test_engine_wins_and_is_reported_on() {
    let tmp = tempfile::tempdir().unwrap();
    let config = config_in(&tmp);
    assert!(!is_on(&config).await);
    crate::memory::test_fixtures::bind_reference(&config);
    let bound = resolve(&config).await.engine().unwrap();
    assert_eq!(bound.id, "reference");
    assert!(format!("{bound:?}").contains("reference"));
}

/// A config living where a signed-in user's does: `<tmp>/users/<id>/`.
fn user_config(tmp: &tempfile::TempDir, user: &str) -> Config {
    let dir = tmp.path().join("users").join(user);
    std::fs::create_dir_all(&dir).unwrap();
    let mut config = config_in(tmp);
    config.config_path = dir.join("config.toml");
    config
}

#[tokio::test]
async fn layout_v3_binds_its_own_engine_beside_legacy() {
    let tmp = tempfile::tempdir().unwrap();
    // A user id of its own: the credential store is shared by id, so another
    // test storing a key for the same id would change the fingerprint.
    let mut config = user_config(&tmp, "6512ab0f6512ab0f6512ab0f");
    config.memory.engine = CORTEXDB_ENGINE.to_string();
    // Stored before the write side of the cache guard is held: storing the key
    // takes its read side.
    store_cortexdb_key(&config, "cdb-key-layout").await.unwrap();
    let _stable = CACHE_STABLE
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    let legacy = resolve(&config).await.engine().expect("legacy bound");
    config.memory.layout = crate::config::MemoryLayoutMode::V3;
    let v3 = resolve(&config).await.engine().expect("v3 bound");
    assert!(
        !Arc::ptr_eq(&legacy.engine, &v3.engine),
        "each layout has its own engine"
    );

    // The migration holds both at once, whatever the setting says.
    let explicit_legacy = bind_with_root(&config, None).await.unwrap();
    let explicit_v3 = bind_with_root(&config, Some("org:6512ab0f6512ab0f6512ab0f"))
        .await
        .unwrap();
    assert!(Arc::ptr_eq(&explicit_legacy.engine, &legacy.engine));
    assert!(Arc::ptr_eq(&explicit_v3.engine, &v3.engine));
}

#[tokio::test]
async fn layout_v3_before_anyone_signs_in_is_off() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = user_config(&tmp, crate::config::PRE_LOGIN_USER_ID);
    config.memory.engine = CORTEXDB_ENGINE.to_string();
    config.memory.layout = crate::config::MemoryLayoutMode::V3;
    let reason = off_reason(resolve(&config).await);
    assert!(reason.contains("sign in"), "{reason}");
}

#[tokio::test]
async fn an_installed_engine_has_one_layout_unless_one_is_installed_per_root() {
    let tmp = tempfile::tempdir().unwrap();
    let config = config_in(&tmp);
    install_test_engine(
        &config.workspace_dir,
        Arc::new(tinymemory_api::conformance::ReferenceEngine::new()),
    );
    assert!(bind_with_root(&config, Some("user:42")).await.is_err());
    assert_eq!(
        bind_with_root(&config, None).await.unwrap().endpoint,
        "test://engine",
        "the legacy layout binds the installed test engine"
    );

    install_test_engine_for_root(
        &config.workspace_dir,
        Some("user:42"),
        Arc::new(tinymemory_api::conformance::ReferenceEngine::new()),
    );
    install_test_engine_for_root(
        &config.workspace_dir,
        None,
        Arc::new(tinymemory_api::conformance::ReferenceEngine::new()),
    );
    let v3 = bind_with_root(&config, Some("user:42")).await.unwrap();
    let legacy = bind_with_root(&config, None).await.unwrap();
    assert!(!Arc::ptr_eq(&v3.engine, &legacy.engine));
}

#[tokio::test]
async fn a_root_sets_the_scope_root_its_owner_and_the_cache_key() {
    // CortexDB's own API: `org:<id>` is the root, owned by the actor.
    let (settings, key) =
        EngineBinder::rooted(EngineSettings::default(), Some("org:42"), false, false);
    assert_eq!(settings.scope_root.as_deref(), Some("org:42"));
    assert_eq!(settings.scope_owner.as_deref(), Some("user:42"));
    assert!(!settings.tenant_root);
    assert_eq!(settings.retired_scope_root, None);
    assert_eq!(key, "|root=org:42|tenant=false|retired=-");
    let (settings, key) = EngineBinder::rooted(EngineSettings::default(), None, false, true);
    assert_eq!(settings.scope_root, None);
    assert_eq!(settings.retired_scope_root, None);
    assert_eq!(key, "|root=legacy");
}

#[tokio::test]
async fn the_hosted_wire_sends_no_root_and_legacy_read_names_the_user_segment() {
    // TinyHumans: the backend pins `org:<id>`; no root, no `user:` segment.
    let (settings, key) =
        EngineBinder::rooted(EngineSettings::default(), Some("org:42"), true, false);
    assert!(settings.tenant_root);
    assert_eq!(settings.scope_root, None);
    assert_eq!(settings.scope_owner, None);
    assert_eq!(settings.retired_scope_root, None);
    // During the move, the earlier `user:<id>` root is read and forgotten.
    let (settings, read_too) =
        EngineBinder::rooted(EngineSettings::default(), Some("org:42"), true, true);
    assert_eq!(settings.retired_scope_root.as_deref(), Some("user:42"));
    assert_ne!(key, read_too, "the flag rebuilds the engine");
    let (settings, _) =
        EngineBinder::rooted(EngineSettings::default(), Some("org:42"), false, true);
    assert_eq!(settings.retired_scope_root.as_deref(), Some("user:42"));
}

#[tokio::test]
async fn legacy_user_segment_read_is_on_by_default_and_written_only_when_off() {
    let config = crate::config::MemoryConfig::default();
    assert!(config.legacy_user_segment_read);
    let on = toml::to_string(&config).unwrap();
    assert!(!on.contains("legacy_user_segment_read"), "{on}");
    let off = crate::config::MemoryConfig {
        legacy_user_segment_read: false,
        ..config
    };
    let written = toml::to_string(&off).unwrap();
    assert!(
        written.contains("legacy_user_segment_read = false"),
        "{written}"
    );
    let read: crate::config::MemoryConfig = toml::from_str("").unwrap();
    assert!(read.legacy_user_segment_read);
}

#[tokio::test]
async fn switching_to_v3_persists_and_rebinds_the_persons_own_config() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = user_config(&tmp, "6512ab0f6512ab0f6512ab10");
    config.memory.engine = CORTEXDB_ENGINE.to_string();
    config.save().await.unwrap();
    store_cortexdb_key(&config, "cdb-key-switch").await.unwrap();
    let legacy = resolve(&config).await.engine().expect("legacy bound");

    super::super::scope::switch_to_v3(&config).await.unwrap();

    let saved = Config::load_from_config_path(&config.config_path, &config.workspace_dir)
        .await
        .unwrap();
    assert!(
        saved.memory.layout == crate::config::MemoryLayoutMode::V3,
        "v3 written to this person's file"
    );
    let v3 = resolve(&saved).await.engine().expect("v3 bound");
    assert!(
        !Arc::ptr_eq(&legacy.engine, &v3.engine),
        "the switch rebinds"
    );
    assert!(
        config.memory.layout != crate::config::MemoryLayoutMode::V3,
        "the caller's copy is not the source of truth"
    );
}

#[tokio::test]
async fn saas_never_admits_the_host_engine() {
    assert!(!admits_host_engine_with(true));
    assert!(admits_host_engine_with(false));
}

#[tokio::test]
async fn host_binding_is_ignored_in_saas() {
    assert_eq!(host_binding_with(true, Some(1), None).unwrap(), None);
    // The scope-root refusal never fires in SaaS: the host engine is not
    // in play at all.
    assert_eq!(
        host_binding_with(true, Some(1), Some("user:a")).unwrap(),
        None
    );
}

#[tokio::test]
async fn host_binding_is_used_without_a_scope_root_outside_saas() {
    assert_eq!(host_binding_with(false, Some(1), None).unwrap(), Some(1));
    assert_eq!(host_binding_with::<u8>(false, None, None).unwrap(), None);
}

#[tokio::test]
async fn host_binding_refuses_a_scope_root_outside_saas() {
    assert!(host_binding_with(false, Some(1), Some("user:a")).is_err());
    assert_eq!(
        host_binding_with::<u8>(false, None, Some("user:a")).unwrap(),
        None
    );
}

#[tokio::test]
async fn a_disabled_memory_component_binds_no_engine() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = config_in(&tmp);
    config.components.memory = false;
    assert!(off_reason(resolve(&config).await).contains("components"));
    assert!(!is_on(&config).await);
    assert!(switched_off(&config));
    assert!(matches!(
        bind_with_root(&config, None).await,
        Err(MemoryError::Off(_))
    ));
}

#[tokio::test]
async fn a_disabled_component_overrides_an_installed_test_engine() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = config_in(&tmp);
    assert!(!switched_off(&config));
    config.memory.engine = DISABLED_ENGINE.to_string();
    assert!(switched_off(&config));
}

/// The reason memory is off under local-only privacy mode names the engine,
/// whether the security module refused the transfer or could not answer.
fn assert_local_only_off(binding: Binding, engine: &str) {
    let reason = off_reason(binding);
    assert!(reason.contains(&format!("`{engine}`")), "{reason}");
}

fn counting_hosted_engine(binds: Arc<std::sync::atomic::AtomicUsize>) {
    crate::memory::engine_registry::register_memory_engine(
        TINYHUMANS_ENGINE,
        crate::memory::engine_registry::EngineEntry {
            build: Arc::new(move |_| {
                let binds = Arc::clone(&binds);
                Box::pin(async move {
                    binds.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    Binding::On(crate::memory::engine_registry::bound_engine(
                        TINYHUMANS_ENGINE,
                        "https://hosted.example",
                        Arc::new(tinymemory_api::conformance::ReferenceEngine::new()),
                    ))
                })
            }),
            free_background: None,
        },
    );
}

fn with_cortexdb_endpoint(config: &mut Config, endpoint: &str) {
    config.memory.engine = CORTEXDB_ENGINE.to_string();
    config.memory.engines.insert(
        CORTEXDB_ENGINE.into(),
        crate::config::schema::MemoryEngineSettings {
            endpoint: Some(endpoint.into()),
        },
    );
}

#[tokio::test]
async fn local_only_config_keeps_hosted_memory_off_without_binding() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = config_in(&tmp);
    config.memory.engine = TINYHUMANS_ENGINE.to_string();
    config.privacy.mode = crate::config::PrivacyMode::LocalOnly;
    let binds = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    counting_hosted_engine(Arc::clone(&binds));

    let binding = resolve(&config).await;
    crate::memory::engine_registry::unregister_memory_engine(TINYHUMANS_ENGINE);

    assert_local_only_off(binding, TINYHUMANS_ENGINE);
    assert_eq!(binds.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[tokio::test]
async fn local_only_live_policy_keeps_hosted_memory_off() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = config_in(&tmp);
    config.memory.engine = TINYHUMANS_ENGINE.to_string();
    let binds = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    counting_hosted_engine(Arc::clone(&binds));
    let _privacy =
        crate::security::live_policy::test_privacy_scope(crate::config::PrivacyMode::LocalOnly);

    let binding = resolve(&config).await;
    let rooted = bind_with_root(&config, None).await;
    crate::memory::engine_registry::unregister_memory_engine(TINYHUMANS_ENGINE);

    assert_local_only_off(binding, TINYHUMANS_ENGINE);
    assert!(matches!(rooted, Err(MemoryError::Off(_))));
    assert_eq!(binds.load(std::sync::atomic::Ordering::SeqCst), 0);
}

#[tokio::test]
async fn local_only_keeps_a_remote_cortexdb_off() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = config_in(&tmp);
    with_cortexdb_endpoint(&mut config, "https://cortex.example.com");
    config.privacy.mode = crate::config::PrivacyMode::LocalOnly;

    assert_local_only_off(resolve(&config).await, CORTEXDB_ENGINE);
}

#[tokio::test]
async fn local_only_leaves_a_loopback_cortexdb_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = config_in(&tmp);
    with_cortexdb_endpoint(&mut config, "http://127.0.0.1:8742");
    config.privacy.mode = crate::config::PrivacyMode::LocalOnly;

    let reason = off_reason(resolve(&config).await);
    assert!(reason.contains("CortexDB API key"), "{reason}");
}

#[tokio::test]
async fn standard_mode_still_binds_hosted_memory() {
    // Another test may hold local-only in the live policy meanwhile.
    let _privacy =
        crate::security::live_policy::test_privacy_scope(crate::config::PrivacyMode::Standard);
    let tmp = tempfile::tempdir().unwrap();
    let mut config = config_in(&tmp);
    config.memory.engine = TINYHUMANS_ENGINE.to_string();
    let binds = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    counting_hosted_engine(Arc::clone(&binds));

    let binding = resolve(&config).await;
    crate::memory::engine_registry::unregister_memory_engine(TINYHUMANS_ENGINE);

    assert!(binding.is_on());
    assert_eq!(binds.load(std::sync::atomic::Ordering::SeqCst), 1);
}

/// A registered engine bound at `endpoint`, unregistered on drop.
struct RegisteredAt(&'static str);

impl RegisteredAt {
    fn new(id: &'static str, endpoint: &'static str) -> Self {
        crate::memory::engine_registry::register_memory_engine(
            id,
            crate::memory::engine_registry::EngineEntry {
                build: Arc::new(move |_| {
                    Box::pin(async move {
                        Binding::On(crate::memory::engine_registry::bound_engine(
                            id,
                            endpoint,
                            Arc::new(tinymemory_api::conformance::ReferenceEngine::new()),
                        ))
                    })
                }),
                free_background: None,
            },
        );
        Self(id)
    }
}

impl Drop for RegisteredAt {
    fn drop(&mut self) {
        crate::memory::engine_registry::unregister_memory_engine(self.0);
    }
}

#[tokio::test]
async fn local_only_keeps_any_engine_off_this_device_off() {
    let tmp = tempfile::tempdir().unwrap();
    let mut config = config_in(&tmp);
    config.privacy.mode = crate::config::PrivacyMode::LocalOnly;

    let _remote = RegisteredAt::new("local-only-remote", "https://memory.example");
    config.memory.engine = "local-only-remote".into();
    assert_local_only_off(resolve(&config).await, "local-only-remote");

    let _local = RegisteredAt::new("local-only-loopback", "http://127.0.0.1:7720");
    config.memory.engine = "local-only-loopback".into();
    assert!(resolve(&config).await.is_on());
}
