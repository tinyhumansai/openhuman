use super::{
    current_endpoint, default_core_port, exclude_own_pid, generate_rpc_token, parse_netstat_pid,
    parse_ps_comm, parse_tasklist_name, validate_kill_target, CoreProcessHandle, PortOwner,
    RecoveryOutcome,
};
// lsof is a unix tool, so its parser is only compiled there.
#[cfg(unix)]
use super::parse_lsof_pid;
use crate::test_env::env_lock;

/// Builds the same worker runtime that the desktop host uses. Some core-process
/// tests start an embedded agent server; Tokio's default 2 MiB worker stack is
/// insufficient for its nested turn setup.
fn core_test_runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_stack_size(openhuman_rpc::embed::process::AGENT_WORKER_STACK_BYTES)
        .max_blocking_threads(openhuman_rpc::embed::process::MAX_BLOCKING_THREADS)
        .build()
        .expect("build core test runtime")
}

struct EnvGuard {
    key: &'static str,
    old: Option<String>,
}

impl EnvGuard {
    fn set(key: &'static str, value: &str) -> Self {
        let old = std::env::var(key).ok();
        std::env::set_var(key, value);
        Self { key, old }
    }

    fn unset(key: &'static str) -> Self {
        let old = std::env::var(key).ok();
        std::env::remove_var(key);
        Self { key, old }
    }
}

impl Drop for EnvGuard {
    fn drop(&mut self) {
        match &self.old {
            Some(v) => std::env::set_var(self.key, v),
            None => std::env::remove_var(self.key),
        }
    }
}

/// A private, unsigned-in workspace and loopback-only backend keep embedded
/// boot tests independent of the operator's profile and other test cleanup.
struct TestWorkspace {
    _env: EnvGuard,
    _backend: EnvGuard,
    _api_key: EnvGuard,
    _session: EnvGuard,
    _storage: EnvGuard,
    _rpc_url: EnvGuard,
    _directory: tempfile::TempDir,
}

fn test_workspace() -> TestWorkspace {
    // Empty values also prevent dotenv from restoring inherited credentials
    // or an external storage backend during boot.
    let directory = tempfile::tempdir().expect("test workspace");
    TestWorkspace {
        _env: EnvGuard::set(
            "OPENHUMAN_WORKSPACE",
            directory.path().to_str().expect("workspace path"),
        ),
        _backend: EnvGuard::set("BACKEND_URL", "http://127.0.0.1:9"),
        _api_key: EnvGuard::set("OPENHUMAN_BACKEND_API_KEY", ""),
        _session: EnvGuard::set("OPENHUMAN_BACKEND_SESSION_TOKEN", ""),
        _storage: EnvGuard::set("OPENHUMAN_STORAGE_URL", ""),
        _rpc_url: EnvGuard::unset("OPENHUMAN_CORE_RPC_URL"),
        _directory: directory,
    }
}

#[test]
fn default_core_port_env_and_fallback() {
    let _env_lock = env_lock();
    let _unset = EnvGuard::unset("OPENHUMAN_CORE_PORT");
    assert_eq!(default_core_port(), 7788);

    let _set = EnvGuard::set("OPENHUMAN_CORE_PORT", "8899");
    assert_eq!(default_core_port(), 8899);
}

#[test]
fn endpoint_is_absent_until_the_shell_holds_the_port() {
    let _env_lock = env_lock();
    let rt = core_test_runtime();
    rt.block_on(async {
        let port = free_port();
        let handle = CoreProcessHandle::new(port);
        assert_eq!(handle.rpc_endpoint(), None);

        handle
            .bind_listener()
            .await
            .expect("hold the core listener");
        let endpoint = handle
            .rpc_endpoint()
            .expect("an endpoint while the port is held");
        assert_eq!(endpoint.url, format!("http://127.0.0.1:{port}/rpc"));
        assert_eq!(endpoint.token, *handle.rpc_token);
        assert_eq!(current_endpoint(), Some(endpoint));
        assert!(std::net::TcpListener::bind(("127.0.0.1", port)).is_err());

        handle.send_terminate_signal().await;
        assert_eq!(handle.rpc_endpoint(), None);
        assert_eq!(current_endpoint(), None);
        assert!(std::net::TcpListener::bind(("127.0.0.1", port)).is_ok());
    });
}

/// Regression: `ensure_running` must NOT publish the per-launch RPC bearer
/// to the `OPENHUMAN_CORE_TOKEN` environment variable.
///
/// The bearer is now handed to the in-process core in-memory via
/// `DesktopOptions::rpc_token` of `openhuman_rpc::host::desktop`; setting it on
/// the process env would put it within reach of any same-UID process
/// reading `/proc/<pid>/environ` (Linux) or `sysctl KERN_PROCARGS2` /
/// `ps eww -p <pid>` (macOS).
#[test]
fn ensure_running_does_not_publish_token_to_env() {
    let _env_lock = env_lock();
    let _unset = EnvGuard::unset("OPENHUMAN_CORE_REUSE_EXISTING");
    let _workspace = test_workspace();
    // Force a clean slate so we can assert on the post-spawn value.
    let _wipe = EnvGuard::unset("OPENHUMAN_CORE_TOKEN");
    let rt = core_test_runtime();
    let (result, env_after, env_during_spawn) = rt.block_on(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind test listener");
        let port = listener.local_addr().expect("local addr").port();
        drop(listener);
        // Brief yield to let the OS fully release the port.
        tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;

        let handle = CoreProcessHandle::new(port);
        let startup = handle.ensure_running();
        tokio::pin!(startup);
        let mut token_seen_during_spawn = false;
        let result = loop {
            token_seen_during_spawn |= std::env::var_os("OPENHUMAN_CORE_TOKEN").is_some();
            tokio::select! {
                result = &mut startup => break result,
                _ = tokio::time::sleep(std::time::Duration::from_millis(1)) => {}
            }
        };
        let env_after = std::env::var_os("OPENHUMAN_CORE_TOKEN");
        handle.shutdown().await;
        (result, env_after, token_seen_during_spawn)
    });

    assert!(
        result.is_ok(),
        "ensure_running should succeed against a freed port: {result:?}"
    );
    assert!(
        env_after.is_none(),
        "ensure_running must NOT publish OPENHUMAN_CORE_TOKEN to the process env \
         (sidecar-era leak channel removed)"
    );
    assert!(
        !env_during_spawn,
        "OPENHUMAN_CORE_TOKEN must remain unset during spawn"
    );
}

#[test]
fn ensure_running_preserves_an_inherited_token_without_publishing_its_bearer() {
    let _env_lock = env_lock();
    let _unset = EnvGuard::unset("OPENHUMAN_CORE_REUSE_EXISTING");
    let _workspace = test_workspace();
    let _inherited = EnvGuard::set("OPENHUMAN_CORE_TOKEN", "inherited-test-token");
    let rt = core_test_runtime();
    rt.block_on(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind test listener");
        let port = listener.local_addr().expect("local addr").port();
        drop(listener);
        let handle = CoreProcessHandle::new(port);
        assert_ne!(handle.rpc_token.as_str(), "inherited-test-token");
        let result = handle.ensure_running().await;
        let inherited_preserved = std::env::var("OPENHUMAN_CORE_TOKEN")
            .is_ok_and(|value| value == "inherited-test-token");
        handle.shutdown().await;
        assert!(
            result.is_ok(),
            "embedded core must become ready: {result:?}"
        );
        assert!(
            inherited_preserved,
            "startup must leave inherited token configuration unchanged"
        );
    });
}

/// Issue #1613: when the preferred port is occupied by a non-OpenHuman
/// listener, startup should fall back to a nearby port instead of failing.
#[test]
fn ensure_running_falls_back_for_unknown_listener_on_port() {
    let _env_lock = env_lock();
    let _unset = EnvGuard::unset("OPENHUMAN_CORE_REUSE_EXISTING");
    let _workspace = test_workspace();
    let rt = core_test_runtime();
    let (result, chosen_port, notice) = rt.block_on(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind test listener");
        let port = listener.local_addr().expect("local addr").port();
        let handle = CoreProcessHandle::new(port);
        let result = handle.ensure_running().await;
        let chosen_port = handle.bound_port().expect("a bound port");
        let notice = handle.take_last_port_fallback_notice();
        handle.shutdown().await;
        (result, chosen_port, notice)
    });
    assert!(
        result.is_ok(),
        "ensure_running should recover via fallback when preferred port is occupied: {result:?}"
    );
    assert!(
        notice.is_some(),
        "fallback notice should be set when preferred port is occupied"
    );
    let notice = notice.expect("notice set");
    assert_ne!(
        chosen_port, notice.preferred_port,
        "fallback must choose a different port"
    );
    assert_eq!(
        chosen_port, notice.chosen_port,
        "chosen port should match fallback notice payload"
    );
}

#[test]
fn ensure_running_falls_back_to_7789_when_7788_is_busy() {
    let _env_lock = env_lock();
    let _unset = EnvGuard::unset("OPENHUMAN_CORE_REUSE_EXISTING");
    let _workspace = test_workspace();
    let rt = core_test_runtime();
    rt.block_on(async {
        let listener = match tokio::net::TcpListener::bind("127.0.0.1:7788").await {
            Ok(listener) => listener,
            Err(err) => {
                eprintln!(
                    "[core_process tests] skipping fixed-port fallback test; 7788 unavailable: {err}"
                );
                return;
            }
        };

        let handle = CoreProcessHandle::new(7788);
        let result = handle.ensure_running().await;
        assert!(
            result.is_ok(),
            "ensure_running should recover by binding a fallback port: {result:?}"
        );
        // Accept any port in the configured fallback range 7789..=7798 — a
        // parallel test or environmental squatter on a single fallback port
        // shouldn't fail the broader contract that fallback recovery works.
        let chosen = handle.bound_port().expect("a bound port");
        assert!(
            (7789..=7798).contains(&chosen),
            "with 7788 occupied, core should bind to a fallback in 7789..=7798, got {chosen}"
        );
        let notice = handle
            .take_last_port_fallback_notice()
            .expect("fallback notice should be present");
        assert_eq!(notice.preferred_port, 7788);
        assert_eq!(
            notice.chosen_port, chosen,
            "fallback notice payload should match the bound port"
        );
        assert!(
            (7789..=7798).contains(&notice.chosen_port),
            "fallback notice chosen_port should be in 7789..=7798, got {}",
            notice.chosen_port
        );
        handle.shutdown().await;
        drop(listener);
    });
}

/// Escape hatch: setting `OPENHUMAN_CORE_REUSE_EXISTING=1` opts back into
/// the legacy attach-to-anything behavior for manual harnesses.
#[test]
fn ensure_running_reuses_unknown_listener_when_override_set() {
    let _env_lock = env_lock();
    let _override = EnvGuard::set("OPENHUMAN_CORE_REUSE_EXISTING", "1");
    let rt = core_test_runtime();
    let result = rt.block_on(async {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind test listener");
        let port = listener.local_addr().expect("local addr").port();
        let handle = CoreProcessHandle::new(port);
        handle.ensure_running().await
    });
    assert!(
        result.is_ok(),
        "override should restore legacy fast-path: {result:?}"
    );
}

#[cfg(unix)]
#[test]
fn parse_lsof_pid_picks_first_pid() {
    assert_eq!(parse_lsof_pid("12345\n"), Some(12345));
    // Multiple pids — pick the first non-empty line. lsof can emit several
    // when multiple sockets share the port (IPv4/IPv6).
    assert_eq!(parse_lsof_pid("\n  9876  \n12345\n"), Some(9876));
    assert_eq!(parse_lsof_pid(""), None);
    assert_eq!(parse_lsof_pid("not-a-pid\n"), None);
}

#[test]
fn parse_netstat_pid_finds_listening_entry() {
    // Sample shape from `netstat -ano -p TCP` on Windows.
    let stdout = "\
Active Connections

  Proto  Local Address          Foreign Address        State           PID
  TCP    0.0.0.0:135            0.0.0.0:0              LISTENING       1024
  TCP    127.0.0.1:7788         0.0.0.0:0              LISTENING       4242
  TCP    127.0.0.1:50000        127.0.0.1:7788         ESTABLISHED     5555
";
    assert_eq!(parse_netstat_pid(stdout, 7788), Some(4242));
    assert_eq!(parse_netstat_pid(stdout, 9999), None);
}

#[test]
fn parse_netstat_pid_skips_protected_kernel_pids() {
    // HTTP.sys / driver-level reservations occasionally show as LISTENING
    // under PID 4 (NT Kernel) or PID 0 (System Idle). Returning those pids
    // would lead startup recovery to call taskkill on a process that cannot
    // be signalled from user mode — aborting the entire takeover flow.
    // The parser must treat these entries as "no owner" so callers fall
    // back to the port-reroute path instead of trying to kill the kernel.
    let stdout = "\
Active Connections

  Proto  Local Address          Foreign Address        State           PID
  TCP    127.0.0.1:7788         0.0.0.0:0              LISTENING       4
  TCP    127.0.0.1:7789         0.0.0.0:0              LISTENING       0
  TCP    127.0.0.1:7790         0.0.0.0:0              LISTENING       1234
";
    assert_eq!(parse_netstat_pid(stdout, 7788), None);
    assert_eq!(parse_netstat_pid(stdout, 7789), None);
    assert_eq!(parse_netstat_pid(stdout, 7790), Some(1234));
}

#[test]
fn parse_netstat_pid_falls_through_protected_to_real_owner_on_dual_stack() {
    // Real-world dual-stack listener: kernel-reserved entry sits ahead of
    // the actual user-mode owner on the same port. The parser must keep
    // scanning past the protected pid and return the genuine owner.
    let stdout = "\
  Proto  Local Address          Foreign Address        State           PID
  TCP    [::]:7788              [::]:0                 LISTENING       4
  TCP    127.0.0.1:7788         0.0.0.0:0              LISTENING       9999
";
    assert_eq!(parse_netstat_pid(stdout, 7788), Some(9999));
}

// ---------------------------------------------------------------------------
// Windows end-to-end port-takeover test
//
// Spawns a real child process that occupies a TCP port, then walks the same
// path the Tauri host walks at startup (find_pid_on_port → kill_pid_force →
// is_port_open) and asserts the port is actually freed. This is the
// behavior the user reported broken — a unit-only parser test is not enough
// to catch netstat/taskkill drift on real Windows machines.
// ---------------------------------------------------------------------------

#[cfg(windows)]
#[test]
fn windows_port_takeover_finds_and_kills_listener() {
    use crate::process_kill::kill_pid_force;
    use std::net::TcpListener;
    use std::os::windows::process::CommandExt;
    use std::time::{Duration, Instant};

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    // Bind in this process first to claim an ephemeral free port the OS
    // picks for us, capture the port, then drop the listener so the child
    // can bind to the same port. There is a tiny TOCTOU window here but
    // ephemeral ports on Windows are not aggressively recycled so it is
    // robust enough for a single-shot test.
    let probe = TcpListener::bind("127.0.0.1:0").expect("bind probe");
    let port = probe.local_addr().expect("probe addr").port();
    drop(probe);

    // Use PowerShell to spawn a listener that holds the port open for 60s.
    // PowerShell ships with every supported Windows version.
    let script = format!(
        "$l = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, {port}); \
         $l.Start(); Start-Sleep -Seconds 60; $l.Stop()"
    );
    let mut child = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .stdin(std::process::Stdio::null())
        .spawn()
        .expect("spawn powershell listener");

    // Wait until the listener is actually bound (PowerShell startup is slow).
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut bound = false;
    while Instant::now() < deadline {
        if std::net::TcpStream::connect_timeout(
            &format!("127.0.0.1:{port}").parse().unwrap(),
            Duration::from_millis(100),
        )
        .is_ok()
        {
            bound = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    if !bound {
        let _ = child.kill();
        let _ = child.wait();
        panic!("child listener never bound to 127.0.0.1:{port}");
    }

    // Walk the production path: pid lookup via netstat, then force-kill.
    let pid = match super::find_pid_on_port(port) {
        Some(pid) => pid,
        None => {
            let _ = child.kill();
            let _ = child.wait();
            panic!("find_pid_on_port returned None for port {port}");
        }
    };
    // The pid we discovered won't be `child.id()` directly — the powershell
    // process is the listener, and on Windows `child.id()` IS that pid.
    // Sanity-check they match so a future netstat parser regression is loud.
    // Tear down the child *before* panicking so a 60s listener doesn't leak
    // into the rest of the test suite.
    if pid != child.id() {
        let expected = child.id();
        let _ = child.kill();
        let _ = child.wait();
        panic!("find_pid_on_port returned pid {pid}, expected child pid {expected}");
    }

    kill_pid_force(pid).expect("force-kill listener");

    // Verify the port is actually free within a reasonable window — this is
    // the assertion that fails when taskkill mis-reports success or when
    // /T fails to take down the powershell subtree.
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut freed = false;
    while Instant::now() < deadline {
        if std::net::TcpStream::connect_timeout(
            &format!("127.0.0.1:{port}").parse().unwrap(),
            Duration::from_millis(100),
        )
        .is_err()
        {
            freed = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }

    let _ = child.wait();
    assert!(
        freed,
        "port {port} still bound after kill_pid_force(pid={pid})"
    );

    // Idempotency: kill the same pid again — must be Ok, not Err, because
    // the process is already gone and recovery code calls force-kill after
    // a re-validation that may race.
    kill_pid_force(pid).expect("kill_pid_force on dead pid must be idempotent");
}

// ---------------------------------------------------------------------------
// Token generation tests
// ---------------------------------------------------------------------------

/// `generate_rpc_token` must produce a 64-character lowercase hex string
/// (32 bytes × 2 hex digits = 64 chars), matching the format expected by the
/// core's auth middleware.
#[test]
fn generate_rpc_token_produces_64_hex_chars() {
    let token = generate_rpc_token();
    assert_eq!(
        token.len(),
        64,
        "256-bit token → 64 hex chars, got {token:?}"
    );
    assert!(
        token.chars().all(|c| c.is_ascii_hexdigit()),
        "token must be hex, got {token:?}"
    );
    assert!(
        token.chars().all(|c| !c.is_uppercase()),
        "token must be lowercase hex, got {token:?}"
    );
}

/// Each call generates a different token (CSPRNG — not a constant).
#[test]
fn generate_rpc_token_is_not_constant() {
    assert_ne!(
        generate_rpc_token(),
        generate_rpc_token(),
        "two consecutive tokens must differ"
    );
}

/// `CoreProcessHandle::new` must produce a non-empty, correctly-formatted
/// bearer token immediately — no file I/O or timing dependency.
#[test]
fn core_process_handle_new_token_is_valid() {
    let handle = CoreProcessHandle::new(19001);
    let token = handle.rpc_token.as_str();
    assert_eq!(token.len(), 64, "handle token must be 64 hex chars");
    assert!(
        token.chars().all(|c| c.is_ascii_hexdigit()),
        "handle token must be hex"
    );
}

/// `CoreProcessHandle::new()` must not publish an endpoint: one exists only
/// once the shell holds the core's listener.
#[test]
fn new_does_not_publish_global_endpoint() {
    let _env_lock = env_lock();
    let before = current_endpoint();
    let _handle = CoreProcessHandle::new(19002);
    assert_eq!(before, current_endpoint());
}

/// Two handles constructed sequentially must each have a unique token.
#[test]
fn each_handle_has_unique_token() {
    let h1 = CoreProcessHandle::new(19003);
    let h2 = CoreProcessHandle::new(19004);

    assert_ne!(
        h1.rpc_token, h2.rpc_token,
        "each handle must have a unique token"
    );
}

#[test]
fn send_terminate_signal_cancels_shutdown_token() {
    let rt = core_test_runtime();
    rt.block_on(async {
        let handle = CoreProcessHandle::new(19005);
        assert!(!handle.shutdown_token_is_cancelled().await);

        handle.send_terminate_signal().await;

        assert!(
            handle.shutdown_token_is_cancelled().await,
            "send_terminate_signal must cancel graceful Axum shutdown before aborting the task"
        );
    });
}

#[test]
fn startup_timeout_cleanup_aborts_task_and_clears_slot() {
    let rt = core_test_runtime();
    rt.block_on(async {
        let handle = CoreProcessHandle::new(19006);
        let task = tokio::spawn(async {
            tokio::time::sleep(tokio::time::Duration::from_secs(60)).await;
            Ok::<(), anyhow::Error>(())
        });

        {
            let mut guard = handle.task.lock().await;
            *guard = Some(task);
        }

        let message = handle.cleanup_startup_timeout().await;

        // One loose check that the human-readable diagnostic names the failure,
        // instead of pinning six exact substrings of its formatting (plan.md
        // §3) — the wording of the diagnostic is not a contract.
        assert!(
            message.contains("core process did not become ready within"),
            "timeout message should name the readiness failure: {message}"
        );
        // Load-bearing behaviour (skeptic-flagged, must stay): cleanup clears
        // the managed task slot so a retry can spawn fresh, and cancels the
        // startup shutdown token before aborting.
        assert!(
            handle.task.lock().await.is_none(),
            "cleanup must clear the managed task slot so retry can spawn fresh"
        );
        assert!(
            handle.shutdown_token_is_cancelled().await,
            "cleanup must cancel the startup token before aborting"
        );
    });
}

// ---------------------------------------------------------------------------
// RecoveryOutcome serialization tests
// ---------------------------------------------------------------------------

#[test]
fn recovery_outcome_serializes_correctly() {
    let outcome = RecoveryOutcome {
        success: true,
        message: "Core recovered on port 7789".to_string(),
        new_port: Some(7789),
        foreign_owner: None,
    };
    let json = serde_json::to_value(&outcome).expect("serialize");
    assert_eq!(json["success"], serde_json::json!(true));
    assert_eq!(
        json["message"],
        serde_json::json!("Core recovered on port 7789")
    );
    assert_eq!(json["new_port"], serde_json::json!(7789));
}

#[test]
fn recovery_outcome_failure_serializes_with_null_port() {
    let outcome = RecoveryOutcome {
        success: false,
        message: "Recovery failed: port still busy".to_string(),
        new_port: None,
        foreign_owner: None,
    };
    let json = serde_json::to_value(&outcome).expect("serialize");
    assert_eq!(json["success"], serde_json::json!(false));
    assert!(
        json["new_port"].is_null(),
        "new_port should be null when None"
    );
    assert!(
        json["foreign_owner"].is_null(),
        "foreign_owner should be null when None"
    );
}

#[test]
fn recovery_outcome_serializes_foreign_owner() {
    let outcome = RecoveryOutcome {
        success: false,
        message: "Recovery failed: port still busy".to_string(),
        new_port: None,
        foreign_owner: Some(PortOwner {
            pid: 4242,
            name: "Skype.exe".to_string(),
        }),
    };
    let json = serde_json::to_value(&outcome).expect("serialize");
    assert_eq!(json["foreign_owner"]["pid"], serde_json::json!(4242));
    assert_eq!(
        json["foreign_owner"]["name"],
        serde_json::json!("Skype.exe")
    );
}

#[test]
fn parse_tasklist_name_extracts_image_name() {
    assert_eq!(
        parse_tasklist_name("\"chrome.exe\",\"1234\",\"Console\",\"1\",\"123,456 K\"\r\n"),
        Some("chrome.exe".to_string())
    );
    // Leading blank lines are skipped.
    assert_eq!(
        parse_tasklist_name("\n\"node.exe\",\"42\",\"Console\",\"1\",\"9,000 K\""),
        Some("node.exe".to_string())
    );
}

#[test]
fn parse_tasklist_name_rejects_no_tasks_sentinel_and_blanks() {
    assert_eq!(
        parse_tasklist_name("INFO: No tasks are running which match the specified criteria.\r\n"),
        None
    );
    assert_eq!(parse_tasklist_name(""), None);
    assert_eq!(parse_tasklist_name("\"\",\"1\""), None);
}

#[test]
fn parse_ps_comm_takes_basename() {
    assert_eq!(parse_ps_comm("nginx\n"), Some("nginx".to_string()));
    assert_eq!(
        parse_ps_comm("/usr/lib/postgresql/16/bin/postgres\n"),
        Some("postgres".to_string())
    );
    assert_eq!(parse_ps_comm("   \n"), None);
    assert_eq!(parse_ps_comm(""), None);
}

#[test]
fn validate_kill_target_accepts_unchanged_owner() {
    assert_eq!(validate_kill_target(Some(1234), 1234, 999), Ok(1234));
}

#[test]
fn validate_kill_target_refuses_when_owner_gone_or_changed() {
    // Port freed between surfacing the owner and confirming.
    assert!(validate_kill_target(None, 1234, 999).is_err());
    // A different process now holds the port — never kill what the user did
    // not consent to (PID-reuse / race guard).
    assert!(validate_kill_target(Some(5678), 1234, 999).is_err());
}

#[test]
fn validate_kill_target_refuses_self_pid() {
    let err = validate_kill_target(Some(999), 999, 999).unwrap_err();
    assert!(err.contains("own process"), "got: {err}");
}

#[test]
fn validate_kill_target_refuses_protected_pids() {
    // Low/kernel pids must never be signalled even if the user "consented":
    // 0 (kill(0) hits the process group on Unix), 1 (init/launchd), 4 (NT kernel).
    assert!(validate_kill_target(Some(0), 0, 999).is_err());
    assert!(validate_kill_target(Some(1), 1, 999).is_err());
    assert!(validate_kill_target(Some(4), 4, 999).is_err());
}

#[test]
fn recover_port_conflict_succeeds_when_port_is_free() {
    let _env_lock = env_lock();
    let _unset = EnvGuard::unset("OPENHUMAN_CORE_REUSE_EXISTING");
    let _workspace = test_workspace();
    let rt = core_test_runtime();

    let outcome = rt.block_on(async {
        // Bind a port, then release it so it's free when recover_port_conflict runs.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind");
        let port = listener.local_addr().expect("addr").port();
        drop(listener);
        // Brief yield to let the OS fully release the port.
        tokio::time::sleep(tokio::time::Duration::from_millis(50)).await;

        let handle = CoreProcessHandle::new(port);
        let outcome = handle.recover_port_conflict().await;
        handle.shutdown().await;
        outcome
    });

    assert!(
        outcome.success,
        "recovery should succeed when port is free: {}",
        outcome.message
    );
    assert!(
        outcome.new_port.is_some(),
        "new_port should be set on success"
    );
}

fn endpoint(handle: &CoreProcessHandle) -> (String, String) {
    let endpoint = handle.rpc_endpoint().expect("an endpoint");
    (endpoint.url, endpoint.token)
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .expect("bind ephemeral port")
        .local_addr()
        .expect("local addr")
        .port()
}

async fn wait_for_installed_task(
    handle: &CoreProcessHandle,
    start: &tokio::task::JoinHandle<Result<(), String>>,
) {
    tokio::time::timeout(std::time::Duration::from_secs(15), async {
        loop {
            if handle.task.lock().await.is_some() {
                return;
            }
            assert!(
                !start.is_finished(),
                "the start ended before installing its task"
            );
            tokio::time::sleep(std::time::Duration::from_millis(1)).await;
        }
    })
    .await
    .expect("the start installs its task in time");
}

#[test]
fn restart_keeps_the_port_bound() {
    let _env_lock = env_lock();
    let _unset = EnvGuard::unset("OPENHUMAN_CORE_REUSE_EXISTING");
    let _workspace = test_workspace();
    let rt = core_test_runtime();
    rt.block_on(async {
        let handle = CoreProcessHandle::new(free_port());
        handle.ensure_running().await.expect("core starts");
        let before = endpoint(&handle);
        let port: u16 = before
            .0
            .trim_start_matches("http://127.0.0.1:")
            .trim_end_matches("/rpc")
            .parse()
            .expect("port in url");

        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let prober = tokio::spawn({
            let stop = stop.clone();
            async move {
                let mut bound_elsewhere = 0;
                while !stop.load(std::sync::atomic::Ordering::SeqCst) {
                    if std::net::TcpListener::bind(("127.0.0.1", port)).is_ok() {
                        bound_elsewhere += 1;
                    }
                    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                }
                bound_elsewhere
            }
        });
        let restarted = handle.restart().await;
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        let bound_elsewhere = prober.await.expect("prober");
        let after = endpoint(&handle);
        handle.shutdown().await;

        assert!(restarted.is_ok(), "restart succeeds: {restarted:?}");
        assert_eq!(
            bound_elsewhere, 0,
            "no other socket may bind the core's port"
        );
        assert_eq!(after, before, "the endpoint survives a restart");
    });
}

#[test]
fn overlapping_starts_report_only_the_bound_port() {
    let _env_lock = env_lock();
    let _unset = EnvGuard::unset("OPENHUMAN_CORE_REUSE_EXISTING");
    let _workspace = test_workspace();
    let rt = core_test_runtime();
    rt.block_on(async {
        let occupant = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind occupant");
        let preferred = occupant.local_addr().expect("addr").port();
        let handle = CoreProcessHandle::new(preferred);

        let first = tokio::spawn({
            let handle = handle.clone();
            async move { handle.ensure_running().await }
        });
        wait_for_installed_task(&handle, &first).await;
        let second = handle.ensure_running().await;
        let (url, _) = endpoint(&handle);
        let first = first.await.expect("first start");
        handle.shutdown().await;

        assert!(first.is_ok(), "first start: {first:?}");
        assert!(second.is_ok(), "second start: {second:?}");
        assert_ne!(
            url,
            format!("http://127.0.0.1:{preferred}/rpc"),
            "a start never reports a port the core does not hold"
        );
        drop(occupant);
    });
}

#[test]
fn openhuman_listener_that_cannot_be_taken_over_fails_the_start() {
    let _env_lock = env_lock();
    let _unset = EnvGuard::unset("OPENHUMAN_CORE_REUSE_EXISTING");
    let _workspace = test_workspace();
    let rt = core_test_runtime();
    rt.block_on(async {
        let occupant = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind occupant");
        let preferred = occupant.local_addr().expect("addr").port();
        let answering = tokio::spawn(async move {
            use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
            let body = r#"{"name":"openhuman"}"#;
            loop {
                let Ok((mut stream, _)) = occupant.accept().await else {
                    return;
                };
                let mut request = [0u8; 1024];
                let _ = stream.read(&mut request).await;
                let response = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(response.as_bytes()).await;
            }
        });

        let handle = CoreProcessHandle::new(preferred);
        let result = handle.ensure_running().await;
        let published = handle.rpc_endpoint();
        let notice = handle.take_last_port_fallback_notice();
        handle.shutdown().await;
        answering.abort();

        assert!(
            result.is_err(),
            "the takeover failure is returned: {result:?}"
        );
        assert_eq!(published, None, "no endpoint is published");
        assert_eq!(notice, None, "no other port is tried");
    });
}

#[test]
fn a_terminated_handle_neither_starts_nor_publishes() {
    let _env_lock = env_lock();
    let _unset = EnvGuard::unset("OPENHUMAN_CORE_REUSE_EXISTING");
    let rt = core_test_runtime();
    rt.block_on(async {
        let port = free_port();
        let handle = CoreProcessHandle::new(port);
        handle.send_terminate_signal().await;

        assert!(handle.ensure_running().await.is_err());
        assert_eq!(handle.rpc_endpoint(), None);
        assert!(std::net::TcpListener::bind(("127.0.0.1", port)).is_ok());
    });
}

#[test]
fn shutdown_during_startup_ends_the_start() {
    let _env_lock = env_lock();
    let _unset = EnvGuard::unset("OPENHUMAN_CORE_REUSE_EXISTING");
    let _workspace = test_workspace();
    let rt = core_test_runtime();
    rt.block_on(async {
        let handle = CoreProcessHandle::new(free_port());
        let start = tokio::spawn({
            let handle = handle.clone();
            async move { handle.ensure_running().await }
        });
        wait_for_installed_task(&handle, &start).await;
        handle.shutdown().await;
        let result = tokio::time::timeout(std::time::Duration::from_secs(15), start).await;

        let result = result
            .expect("the start ends soon after the shutdown")
            .expect("start task");
        assert!(result.is_err(), "a shut-down start is not reported ready");
    });
}

#[test]
fn a_dead_external_attachment_is_replaced_by_the_embedded_core() {
    let _env_lock = env_lock();
    let _reuse = EnvGuard::set("OPENHUMAN_CORE_REUSE_EXISTING", "1");
    let _workspace = test_workspace();
    let rt = core_test_runtime();
    rt.block_on(async {
        let occupant = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind occupant");
        let port = occupant.local_addr().expect("addr").port();
        let handle = CoreProcessHandle::new(port);
        handle.ensure_running().await.expect("attaches");
        assert!(
            handle.task.lock().await.is_none(),
            "attachment starts no core"
        );

        drop(occupant);
        let result = handle.ensure_running().await;
        let held = std::net::TcpListener::bind(("127.0.0.1", port)).is_err();
        handle.shutdown().await;

        assert!(result.is_ok(), "the embedded core starts: {result:?}");
        assert!(held, "the shell holds the port after the attachment died");
    });
}

#[test]
fn the_published_port_is_the_one_the_listener_bound() {
    let _env_lock = env_lock();
    let _unset = EnvGuard::unset("OPENHUMAN_CORE_REUSE_EXISTING");
    let _workspace = test_workspace();
    let rt = core_test_runtime();
    rt.block_on(async {
        let handle = CoreProcessHandle::new(0);
        let bound = handle.bind_listener().await.expect("bind");
        let (url, _) = endpoint(&handle);
        handle.send_terminate_signal().await;

        assert_ne!(bound.1, 0);
        assert_eq!(url, format!("http://127.0.0.1:{}/rpc", bound.1));
    });
}

#[test]
fn readiness_from_a_finished_task_is_not_accepted() {
    let rt = core_test_runtime();
    rt.block_on(async {
        let handle = CoreProcessHandle::new(free_port());
        let signal = || openhuman_rpc::host::EmbeddedReadySignal {
            port: 1,
            fallback_from: None,
        };

        let finished = tokio::spawn(async { Ok(()) });
        while !finished.is_finished() {
            tokio::task::yield_now().await;
        }
        *handle.task.lock().await = Some(finished);
        let (tx, rx) = tokio::sync::oneshot::channel();
        tx.send(signal()).expect("send ready");
        assert!(handle.wait_until_ready(rx).await.is_err());

        *handle.task.lock().await = Some(tokio::spawn(std::future::pending()));
        let (tx, rx) = tokio::sync::oneshot::channel();
        tx.send(signal()).expect("send ready");
        let live = handle.wait_until_ready(rx).await;
        handle.abort_task("", false).await;
        assert!(live.is_ok(), "a live task that is ready passes: {live:?}");
    });
}

#[test]
fn the_shell_is_never_offered_as_the_foreign_port_owner() {
    let own = PortOwner {
        pid: std::process::id(),
        name: "openhuman".into(),
    };
    let other = PortOwner {
        pid: std::process::id().wrapping_add(1),
        name: "other".into(),
    };
    assert!(exclude_own_pid(Some(own)).is_none());
    assert_eq!(
        exclude_own_pid(Some(other.clone())).map(|o| o.pid),
        Some(other.pid)
    );
    assert!(exclude_own_pid(None).is_none());
}

#[test]
fn readiness_after_shutdown_began_is_not_accepted() {
    let rt = core_test_runtime();
    rt.block_on(async {
        let handle = CoreProcessHandle::new(free_port());
        *handle.task.lock().await = Some(tokio::spawn(std::future::pending()));
        handle
            .closed
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let (tx, rx) = tokio::sync::oneshot::channel();
        tx.send(openhuman_rpc::host::EmbeddedReadySignal {
            port: 1,
            fallback_from: None,
        })
        .expect("send ready");
        let result = handle.wait_until_ready(rx).await;
        handle.abort_task("", false).await;
        assert!(result.is_err());
        assert!(!handle.task_ready.load(std::sync::atomic::Ordering::SeqCst));
    });
}

#[test]
fn an_external_attachment_is_not_accepted_after_shutdown_began() {
    let _env_lock = env_lock();
    let _reuse = EnvGuard::set("OPENHUMAN_CORE_REUSE_EXISTING", "1");
    let rt = core_test_runtime();
    rt.block_on(async {
        let occupant = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind occupant");
        let handle = CoreProcessHandle::new(occupant.local_addr().expect("addr").port());
        handle
            .closed
            .store(true, std::sync::atomic::Ordering::SeqCst);
        assert!(handle.ensure_open().is_err());
        assert!(handle.ensure_running().await.is_err());
        assert_eq!(handle.rpc_endpoint(), None);
    });
}

#[test]
fn a_shell_held_fallback_listener_means_no_foreign_owner() {
    let _env_lock = env_lock();
    let _unset = EnvGuard::unset("OPENHUMAN_CORE_REUSE_EXISTING");
    let rt = core_test_runtime();
    rt.block_on(async {
        let occupant = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind occupant");
        let handle = CoreProcessHandle::new(occupant.local_addr().expect("addr").port());
        let (_, held) = handle.bind_listener().await.expect("fallback bind");
        let owner = handle.foreign_port_owner().await;
        handle.send_terminate_signal().await;
        assert_ne!(held, handle.preferred_port);
        assert!(owner.is_none());
    });
}

#[test]
fn publishing_after_shutdown_began_is_an_error() {
    let rt = core_test_runtime();
    rt.block_on(async {
        let handle = CoreProcessHandle::new(free_port());
        handle
            .closed
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let result = handle.publish(super::Binding {
            port: 1,
            listener: None,
        });
        assert!(result.is_err());
        assert_eq!(handle.rpc_endpoint(), None);
    });
}

#[test]
fn shutdown_waits_for_the_task_lock_before_closing_the_handle() {
    let rt = core_test_runtime();
    rt.block_on(async {
        let handle = CoreProcessHandle::new(free_port());
        let guard = handle.task.lock().await;
        let terminate = tokio::spawn({
            let handle = handle.clone();
            async move { handle.send_terminate_signal().await }
        });
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
        assert!(!handle.closed.load(std::sync::atomic::Ordering::SeqCst));
        drop(guard);
        terminate.await.expect("terminate");
        assert!(handle.closed.load(std::sync::atomic::Ordering::SeqCst));
    });
}

#[test]
fn a_ready_task_is_not_reused_once_shutdown_began() {
    let rt = core_test_runtime();
    rt.block_on(async {
        let handle = CoreProcessHandle::new(free_port());
        *handle.task.lock().await = Some(tokio::spawn(std::future::pending()));
        handle
            .task_ready
            .store(true, std::sync::atomic::Ordering::SeqCst);
        handle
            .closed
            .store(true, std::sync::atomic::Ordering::SeqCst);
        let result = handle.ensure_running().await;
        handle.abort_task("", false).await;
        assert!(result.is_err());
    });
}

#[test]
fn shutdown_waits_for_a_publication_in_progress() {
    let rt = core_test_runtime();
    rt.block_on(async {
        let handle = CoreProcessHandle::new(free_port());
        let publishing = handle.binding.write();
        let terminate = tokio::spawn({
            let handle = handle.clone();
            async move { handle.send_terminate_signal().await }
        });
        for _ in 0..20 {
            tokio::task::yield_now().await;
        }
        assert!(!handle.closed.load(std::sync::atomic::Ordering::SeqCst));
        drop(publishing);
        terminate.await.expect("terminate");
        assert!(handle.closed.load(std::sync::atomic::Ordering::SeqCst));
    });
}
