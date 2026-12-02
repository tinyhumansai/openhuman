//! In-process core lifecycle.
//!
//! The core's HTTP/JSON-RPC server runs as a tokio task inside the Tauri host
//! so its lifetime is tied to the GUI process — there is no sidecar to leak
//! on Cmd+Q.
//!
//! The shell binds the core's loopback listener itself and holds it until the
//! app exits; every embedded server accepts on a duplicate of that socket. The
//! RPC endpoint (URL and bearer) exists only while the listener is held, so it
//! always names a socket this process owns, and a restart never frees the port.
//!
//! Stale-listener policy: when the listener is first bound and another
//! OpenHuman core holds the preferred port, that core is treated as a leftover
//! from a previous build/dev session and terminated (graceful signal, then a
//! force-kill that *revalidates* the pid is still the same listener). When it
//! cannot be terminated, or the occupant is something else, the listener falls
//! back to a nearby port for the rest of the launch.
//! Set `OPENHUMAN_CORE_REUSE_EXISTING=1` to attach to whatever is listening on
//! the preferred port instead (e.g. a manual `openhuman-core run` harness for
//! debugging).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::sync::LazyLock;

use parking_lot::RwLock;
use tokio::net::TcpStream;
use tokio::sync::Mutex;
use tokio::task::JoinHandle;
use tokio::time::{timeout, Duration};
use tokio_util::sync::CancellationToken;

use crate::process_kill::{kill_pid_force, kill_pid_term};

const CORE_HOST: &str = "127.0.0.1";
/// Why there is no embedded core endpoint to hand out.
pub const CORE_NOT_RUNNING: &str = "core is not running yet";
const CORE_READY_POLL_MS: u64 = 100;
// 60s ceiling. The embedded core boots in ~11s standalone, but inside the
// desktop app it contends with CEF process startup (GPU/renderer/utility
// re-execs) and can intermittently cross a 20s cap on a cold/loaded machine.
// Polling returns the instant the core is ready, so a higher ceiling costs
// nothing in the common fast case — it only avoids spurious startup-timeout
// aborts under contention.
const CORE_READY_ATTEMPTS: usize = 600;
const CORE_READY_TIMEOUT_MS: u64 = CORE_READY_POLL_MS * CORE_READY_ATTEMPTS as u64;
/// How long `abort_task` waits for an aborted server task to drop its
/// runtime. An abort lands at the task's next poll, so this is normally
/// instant; the bound only matters if the task is stuck in blocking code.
const ABORT_DRAIN_SECS: u64 = 2;

/// Generate a 256-bit cryptographically-random bearer token as a hex string.
///
/// Uses the same encoding as the core's `core::auth::generate_token`
/// (`hex::encode`) so the token format never silently diverges between the
/// Tauri-side generator and the core-side validator.
pub fn generate_rpc_token() -> String {
    use rand::RngCore as _;
    let mut bytes = [0u8; 32];
    rand::rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

/// The embedded core's RPC URL and the bearer it accepts. The two are only
/// ever handed out together, and only for a port this process holds.
#[derive(Clone, PartialEq, Eq)]
pub struct CoreEndpoint {
    pub url: String,
    pub token: String,
}

impl std::fmt::Debug for CoreEndpoint {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CoreEndpoint")
            .field("url", &self.url)
            .field("token", &"<redacted>")
            .finish()
    }
}

static CURRENT_ENDPOINT: LazyLock<RwLock<Option<CoreEndpoint>>> =
    LazyLock::new(|| RwLock::new(None));

/// The embedded core's endpoint, for shell-side callers without a handle.
/// `None` until the shell holds the core's listener.
pub fn current_endpoint() -> Option<CoreEndpoint> {
    CURRENT_ENDPOINT.read().clone()
}

fn rpc_url_for(port: u16) -> String {
    format!("http://{CORE_HOST}:{port}/rpc")
}

/// The port the endpoint names: a listener this process holds, or, with
/// `OPENHUMAN_CORE_REUSE_EXISTING`, an external core's port (`listener: None`).
struct Binding {
    port: u16,
    listener: Option<Arc<std::net::TcpListener>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PortFallbackNotice {
    pub preferred_port: u16,
    pub chosen_port: u16,
}

#[derive(Clone)]
pub struct CoreProcessHandle {
    task: Arc<Mutex<Option<JoinHandle<anyhow::Result<()>>>>>,
    /// Whether the task in `task` has sent its ready signal.
    task_ready: Arc<AtomicBool>,
    shutdown_token: Arc<Mutex<CancellationToken>>,
    restart_lock: Arc<Mutex<()>>,
    start_lock: Arc<Mutex<()>>,
    preferred_port: u16,
    binding: Arc<RwLock<Option<Binding>>>,
    last_port_fallback: Arc<RwLock<Option<PortFallbackNotice>>>,
    /// Bearer token the embedded server validates on every inbound request.
    ///
    /// Handed to the embedded server **in-memory** (via
    /// [`openhuman_rpc::host::DesktopOptions::rpc_token`])
    /// rather than through `OPENHUMAN_CORE_TOKEN` on the process environment.
    /// Avoiding the env crossing keeps the bearer off `/proc/<pid>/environ`
    /// (Linux) and out of `sysctl KERN_PROCARGS2` / `ps eww -p <pid>` (macOS)
    /// where any same-UID process could otherwise read it without entitlement.
    /// The same value is exposed to the renderer through the endpoint commands
    /// so every RPC call can attach `Authorization: Bearer`.
    rpc_token: Arc<String>,
}

impl CoreProcessHandle {
    pub fn new(port: u16) -> Self {
        Self {
            task: Arc::new(Mutex::new(None)),
            task_ready: Arc::new(AtomicBool::new(false)),
            shutdown_token: Arc::new(Mutex::new(CancellationToken::new())),
            restart_lock: Arc::new(Mutex::new(())),
            start_lock: Arc::new(Mutex::new(())),
            preferred_port: port,
            binding: Arc::new(RwLock::new(None)),
            last_port_fallback: Arc::new(RwLock::new(None)),
            rpc_token: Arc::new(generate_rpc_token()),
        }
    }

    /// The URL and bearer of the embedded core; `None` until the shell holds
    /// the core's listener.
    pub fn rpc_endpoint(&self) -> Option<CoreEndpoint> {
        self.binding.read().as_ref().map(|binding| CoreEndpoint {
            url: rpc_url_for(binding.port),
            token: self.rpc_token.to_string(),
        })
    }

    fn bound_port(&self) -> Option<u16> {
        self.binding.read().as_ref().map(|binding| binding.port)
    }

    pub fn take_last_port_fallback_notice(&self) -> Option<PortFallbackNotice> {
        self.last_port_fallback.write().take()
    }

    /// Acquire the restart lock to serialize overlapping restart requests.
    pub async fn restart_lock(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.restart_lock.lock().await
    }

    pub async fn ensure_running(&self) -> Result<(), String> {
        let _start = self.start_lock.lock().await;
        {
            let guard = self.task.lock().await;
            if let Some(task) = guard.as_ref() {
                if !task.is_finished() && self.task_ready.load(Ordering::SeqCst) {
                    log::debug!(
                        "[core] ensure_running: embedded task already ready on port {:?} — no-op",
                        self.bound_port()
                    );
                    return Ok(());
                }
            }
        }
        self.abort_task(" before a fresh start", true).await;

        let existing = self
            .binding
            .read()
            .as_ref()
            .map(|binding| (binding.listener.clone(), binding.port));
        let (listener, port) = match existing {
            Some((Some(listener), port)) => (listener, port),
            Some((None, _)) => return Ok(()),
            None => {
                if reuse_existing_listener_enabled() && is_port_open(self.preferred_port).await {
                    log::warn!(
                        "[core] OPENHUMAN_CORE_REUSE_EXISTING=1 — attaching to whatever is listening on port {} without identification",
                        self.preferred_port
                    );
                    self.publish(Binding {
                        port: self.preferred_port,
                        listener: None,
                    });
                    return Ok(());
                }
                self.bind_listener().await?
            }
        };

        let shutdown_token = self.fresh_shutdown_token().await;
        let (ready_tx, ready_rx) =
            tokio::sync::oneshot::channel::<openhuman_rpc::host::EmbeddedReadySignal>();
        {
            let mut guard = self.task.lock().await;
            // Surface the Tauri shell version to the in-process core so
            // backend-bound HTTP requests can attach `x-tauri-version`
            // analytics headers alongside `x-core-version`.
            std::env::set_var("OPENHUMAN_TAURI_VERSION", env!("CARGO_PKG_VERSION"));
            self.task_ready.store(false, Ordering::SeqCst);
            // Debug-build only: surface the RPC bearer token at a known
            // tmpdir path so the e2e test runner (a separate Node process)
            // can authenticate against the in-process core. Release builds
            // never write this file. The test harness reads it from
            // ${tmpdir}/openhuman-e2e-rpc-token.
            //
            // Token file is owner-read-write only (mode 0600) on Unix so a
            // shared dev box doesn't leak the bearer to other local users.
            #[cfg(debug_assertions)]
            {
                use std::io::Write as _;
                let token_path = std::env::temp_dir().join("openhuman-e2e-rpc-token");
                let write_result = (|| -> std::io::Result<()> {
                    let mut options = std::fs::OpenOptions::new();
                    options.create(true).write(true).truncate(true);
                    #[cfg(unix)]
                    {
                        use std::os::unix::fs::OpenOptionsExt as _;
                        options.mode(0o600);
                    }
                    let mut file = options.open(&token_path)?;
                    file.write_all(self.rpc_token.as_bytes())?;
                    file.sync_all()?;
                    Ok(())
                })();
                if let Err(err) = write_result {
                    log::warn!(
                        "[core] failed to write e2e token file at {}: {err}",
                        token_path.display()
                    );
                } else {
                    log::debug!(
                        "[core] wrote e2e token file at {} (debug build only)",
                        token_path.display()
                    );
                }
            }
            log::info!("[core] spawning embedded in-process core server on port {port}");
            // The shared desktop host boot: the `desktop` embed preset,
            // connected to the TinyHumans backend (transport, hosted
            // proxies, Jev ranker), the on-disk session store, every
            // background service, then serving on a duplicate of the held
            // listener and `ready_tx` once it accepts.
            //
            // One embed runtime per process: the runtime this task
            // builds is dropped when the task ends, which is what
            // frees the slot for the next spawn. Every path that
            // replaces this task (`shutdown`, `abort_task`) therefore
            // waits for the old future to be dropped first.
            let options = openhuman_rpc::host::DesktopOptions {
                host: None,
                port: Some(port),
                socketio: true,
                rpc_token: Some(self.rpc_token.clone()),
            };
            log::debug!("[core] host::desktop options={options:?}");
            let task = tokio::spawn(async move {
                openhuman_rpc::host::desktop(options, Some(listener), shutdown_token, ready_tx)
                    .await
            });
            *guard = Some(task);
        }

        self.wait_until_ready(ready_rx).await
    }

    /// Bind the core's listener on the preferred port, taking it over from a
    /// stale OpenHuman core when possible and otherwise falling back to a
    /// nearby port, then hold it and publish the endpoint.
    pub(crate) async fn bind_listener(&self) -> Result<(Arc<std::net::TcpListener>, u16), String> {
        use openhuman_rpc::server::listen_port::{
            pick_listen_port_for_host_with, OccupiedByCore, PickListenPortError,
        };
        let preferred = self.preferred_port;
        let picked =
            match pick_listen_port_for_host_with(CORE_HOST, preferred, OccupiedByCore::Takeover)
                .await
            {
                Err(PickListenPortError::WouldTakeOver { fingerprint, .. }) => {
                    log::warn!(
                        "[core] port {preferred} is held by {fingerprint}; taking it over"
                    );
                    if let Err(err) = self.takeover_stale_listener().await {
                        log::warn!(
                            "[core] could not take over port {preferred} ({err}); using a fallback port"
                        );
                    }
                    pick_listen_port_for_host_with(CORE_HOST, preferred, OccupiedByCore::Fallback)
                        .await
                }
                picked => picked,
            }
            .map_err(|err| format!("could not bind the core RPC listener: {err}"))?;
        let port = picked.port;
        let listener = Arc::new(picked.listener.into_std().map_err(|err| {
            format!("could not hold the core RPC listener on port {port}: {err}")
        })?);
        if let Some(preferred) = picked.fallback_from {
            let message = format!("port_fallback_engaged: {preferred} -> {port}");
            log::warn!("[core] {message}");
            sentry::add_breadcrumb(sentry::Breadcrumb {
                category: Some("core.port".to_string()),
                level: sentry::Level::Warning,
                message: Some(message),
                ..Default::default()
            });
            *self.last_port_fallback.write() = Some(PortFallbackNotice {
                preferred_port: preferred,
                chosen_port: port,
            });
        }
        self.publish(Binding {
            port,
            listener: Some(Arc::clone(&listener)),
        });
        Ok((listener, port))
    }

    fn publish(&self, binding: Binding) {
        log::info!("[core] rpc endpoint is {}", rpc_url_for(binding.port));
        *self.binding.write() = Some(binding);
        *CURRENT_ENDPOINT.write() = self.rpc_endpoint();
    }

    fn release_listener(&self) {
        if let Some(binding) = self.binding.write().take() {
            log::info!(
                "[core] releasing the core RPC listener on port {}",
                binding.port
            );
            *CURRENT_ENDPOINT.write() = None;
        }
    }

    /// Wait for the spawned task's ready signal. Ends early when the task
    /// exits or a `shutdown` takes it; on timeout the task is aborted and the
    /// listener kept.
    async fn wait_until_ready(
        &self,
        mut ready_rx: tokio::sync::oneshot::Receiver<openhuman_rpc::host::EmbeddedReadySignal>,
    ) -> Result<(), String> {
        let deadline = tokio::time::Instant::now() + Duration::from_millis(CORE_READY_TIMEOUT_MS);
        let mut signal_closed = false;
        loop {
            let mut ready = None;
            tokio::select! {
                signal = &mut ready_rx, if !signal_closed => match signal {
                    Ok(signal) => ready = Some(signal),
                    Err(_) => signal_closed = true,
                },
                _ = tokio::time::sleep(Duration::from_millis(CORE_READY_POLL_MS)) => {}
            }

            let mut guard = self.task.lock().await;
            let Some(task) = guard.as_ref() else {
                return Err("core start ended by a shutdown before the core became ready".into());
            };
            if let Some(ready) = ready {
                drop(guard);
                self.apply_embedded_ready_signal(ready);
                return Ok(());
            }
            if task.is_finished() {
                let task = guard.take().expect("checked is_some");
                drop(guard);
                return Err(match task.await {
                    Ok(Ok(())) => "in-process core server exited before becoming ready".to_string(),
                    Ok(Err(err)) => {
                        format!("in-process core server exited before becoming ready: {err}")
                    }
                    Err(err) => format!("in-process core server task failed before ready: {err}"),
                });
            }
            drop(guard);
            if tokio::time::Instant::now() >= deadline {
                return Err(self.cleanup_startup_timeout().await);
            }
        }
    }

    async fn cleanup_startup_timeout(&self) -> String {
        let port = self.bound_port();
        log::error!(
            "[core] startup timed out after {CORE_READY_TIMEOUT_MS}ms (port={port:?}); \
             aborting embedded startup task before retry"
        );
        self.cancel_shutdown_token(" after startup timeout").await;
        self.abort_task(" after startup timeout", true).await;
        format!(
            "core process did not become ready within {CORE_READY_TIMEOUT_MS}ms (port={port:?})"
        )
    }

    pub(crate) fn apply_embedded_ready_signal(
        &self,
        ready: openhuman_rpc::host::EmbeddedReadySignal,
    ) {
        self.task_ready.store(true, Ordering::SeqCst);
        log::info!("[core] core rpc became ready on port {}", ready.port);
    }

    /// Identify the OS pid currently bound to our port and terminate it,
    /// then wait for the port to free. Used when the listener has been
    /// fingerprinted as an OpenHuman core (via `GET /`) so killing it is safe.
    async fn takeover_stale_listener(&self) -> Result<(), String> {
        let port = self.preferred_port;
        let pid = match find_pid_on_port(port) {
            Some(pid) => pid,
            None => {
                return Err(format!(
                    "could not determine pid bound to port {} — refusing to take over",
                    port
                ));
            }
        };
        let self_pid = std::process::id();
        if pid == self_pid {
            return Err(format!(
                "stale-listener pid {pid} matches the Tauri host pid; refusing to self-terminate"
            ));
        }
        log::warn!(
            "[core] terminating stale OpenHuman process pid={pid} on port {} (issue #1130)",
            port
        );
        if let Err(e) = kill_pid_term(pid) {
            return Err(format!("failed to signal stale openhuman pid {pid}: {e}"));
        }

        // Wait for the graceful exit, then revalidate ownership before any
        // force-kill — between the SIGTERM and a delayed SIGKILL the original
        // pid could have exited and been reused by an unrelated process. If
        // the port is now bound to a different pid (or to nothing), we do
        // NOT escalate to a force-kill against the originally-resolved pid.
        // (CodeRabbit feedback on #1166.)
        const GRACE_MS: u64 = 750;
        tokio::time::sleep(Duration::from_millis(GRACE_MS)).await;

        if is_port_open(port).await {
            match find_pid_on_port(port) {
                Some(current) if current == pid => {
                    log::warn!(
                        "[core] pid {pid} still bound to port {} after SIGTERM — escalating to SIGKILL",
                        port
                    );
                    if let Err(e) = kill_pid_force(pid) {
                        return Err(format!(
                            "failed to force-kill stale openhuman pid {pid}: {e}"
                        ));
                    }
                }
                Some(current) => {
                    return Err(format!(
                        "port {} rebounded to pid {current} after terminating pid {pid}; refusing to kill a different process",
                        port
                    ));
                }
                None => {
                    // Port still showed open in `is_port_open` but pid lookup
                    // returned nothing — likely a transient race with the
                    // listener tearing down. Fall through to the poll loop.
                }
            }
        }

        const POLL_MS: u64 = 100;
        const MAX_WAIT_MS: u64 = 5_000;
        let mut waited_ms: u64 = GRACE_MS;
        while is_port_open(port).await {
            if waited_ms >= MAX_WAIT_MS {
                return Err(format!(
                    "signaled pid {pid} but port {} remained bound after {MAX_WAIT_MS}ms",
                    port
                ));
            }
            tokio::time::sleep(Duration::from_millis(POLL_MS)).await;
            waited_ms += POLL_MS;
        }
        log::info!(
            "[core] stale listener cleared (pid={pid}, port={}) after {waited_ms}ms",
            port
        );
        Ok(())
    }

    /// Restart the embedded core on the port the shell already holds, e.g. to
    /// pick up updated macOS permission grants (macOS caches permission state
    /// per process).
    pub async fn restart(&self) -> Result<(), String> {
        log::info!("[core] restarting embedded core server");
        self.shutdown().await;
        let result = self.ensure_running().await;
        match &result {
            Ok(()) => log::info!("[core] restart: embedded core ready after restart"),
            Err(e) => log::error!("[core] restart: failed to restart embedded core: {e}"),
        }
        result
    }

    /// Lock the task slot, take its handle if any, and abort it. Shared by
    /// `shutdown` (cleanup-on-drop semantics) and `send_terminate_signal`
    /// (cooperative early teardown from `RunEvent::ExitRequested`).
    ///
    /// With `wait_release`, waits (bounded) for the aborted task to actually
    /// finish: aborting only marks it, and its future — which owns the embed
    /// runtime — is dropped at the task's next poll. The process holds one
    /// embed runtime at a time, so a respawn that raced that drop would fail
    /// to build its own. App shutdown passes `false`: nothing respawns, and
    /// the UI thread should not wait.
    async fn abort_task(&self, log_context: &str, wait_release: bool) {
        let task = {
            let mut task_guard = self.task.lock().await;
            task_guard.take()
        };
        self.task_ready.store(false, Ordering::SeqCst);
        let Some(task) = task else {
            return;
        };
        log::info!("[core] aborting embedded core server task{log_context}");
        task.abort();
        if !wait_release {
            return;
        }
        match timeout(Duration::from_secs(ABORT_DRAIN_SECS), task).await {
            Ok(_) => log::debug!("[core] aborted embedded core server task released{log_context}"),
            Err(_) => log::warn!(
                "[core] aborted embedded core server task did not release within \
                 {ABORT_DRAIN_SECS}s{log_context}; a respawn may find the runtime slot taken"
            ),
        }
    }

    async fn fresh_shutdown_token(&self) -> CancellationToken {
        let mut guard = self.shutdown_token.lock().await;
        if guard.is_cancelled() {
            log::debug!("[core] resetting embedded core shutdown token for new spawn");
            *guard = CancellationToken::new();
        }
        guard.clone()
    }

    async fn cancel_shutdown_token(&self, log_context: &str) {
        let token = self.shutdown_token.lock().await.clone();
        if token.is_cancelled() {
            log::debug!("[core] embedded core shutdown token already cancelled{log_context}");
        } else {
            log::info!("[core] cancelling embedded core shutdown token{log_context}");
            token.cancel();
        }
    }

    #[cfg(test)]
    async fn shutdown_token_is_cancelled(&self) -> bool {
        self.shutdown_token.lock().await.is_cancelled()
    }

    /// Stop the embedded server task. Safe to call when nothing is running.
    /// The listener stays held, so the endpoint stays valid for the next start.
    pub async fn shutdown(&self) {
        self.cancel_shutdown_token("").await;
        let task = {
            let mut task_guard = self.task.lock().await;
            task_guard.take()
        };
        self.task_ready.store(false, Ordering::SeqCst);
        let Some(mut task) = task else {
            return;
        };

        match timeout(Duration::from_secs(5), &mut task).await {
            Ok(Ok(Ok(()))) => {
                log::info!("[core] embedded core server task stopped gracefully");
            }
            Ok(Ok(Err(err))) => {
                log::warn!("[core] embedded core server task ended during shutdown: {err}");
            }
            Ok(Err(err)) => {
                log::warn!("[core] embedded core server task join failed during shutdown: {err}");
            }
            Err(_) => {
                log::warn!(
                    "[core] graceful embedded core shutdown timed out; aborting server task"
                );
                task.abort();
                let _ = task.await;
            }
        }
    }

    /// Synchronous-friendly shutdown for `RunEvent::ExitRequested`.
    ///
    /// Cancels the embedded server's token, gives it a bounded moment to
    /// drain, then aborts whatever is left so any background tokio tasks the
    /// server spawned stop driving I/O before CEF's teardown runs.
    ///
    /// The moment is what makes the server's post-drain teardown real. Memory
    /// stores its buffered conversation turns there, and an immediate abort
    /// would drop them on every normal quit. The wait is the same shape as the gateway
    /// shutdown beside it: short, bounded, and worth the last moment of the
    /// UI thread. A server that does not finish in time is aborted as before.
    /// The listener is released and the endpoint withdrawn.
    pub async fn send_terminate_signal(&self) {
        self.cancel_shutdown_token(" on app shutdown").await;
        self.drain_task_briefly().await;
        self.abort_task(" on app shutdown", false).await;
        self.release_listener();
    }

    /// Wait a bounded moment for the server task to finish on its own after
    /// its token was cancelled, so the teardown inside it runs.
    ///
    /// Memory buffers nothing (turns are logged as they happen and queued
    /// background jobs are persisted), so the teardown has nothing slow to
    /// finish; half a second covers the drain itself. There is no
    /// local-runtime cleanup after it: OpenHuman never spawns Ollama /
    /// LM Studio / MLX. Typical quits finish in milliseconds.
    async fn drain_task_briefly(&self) {
        let budget = Duration::from_millis(500);
        let mut task_guard = self.task.lock().await;
        let Some(task) = task_guard.as_mut() else {
            return;
        };
        match timeout(budget, task).await {
            Ok(_) => {
                task_guard.take();
                log::info!("[core] embedded core server task drained on app shutdown");
            }
            Err(_) => log::warn!(
                "[core] embedded core server task did not drain within {budget:?}; aborting"
            ),
        }
    }
}

/// A non-OpenHuman process holding the core RPC port. Surfaced to the frontend
/// so the user can see what to free, and so the consent-gated force-quit knows
/// which pid the user agreed to terminate.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct PortOwner {
    pub pid: u32,
    pub name: String,
}

/// Result returned to the frontend after a port-conflict auto-recovery attempt.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct RecoveryOutcome {
    pub success: bool,
    pub message: String,
    pub new_port: Option<u16>,
    /// Set when recovery failed because a foreign process still holds the port.
    /// `None` on success or when the owner can't be identified (e.g. a kernel
    /// reservation), in which case the frontend offers guidance, not a kill.
    pub foreign_owner: Option<PortOwner>,
}

impl CoreProcessHandle {
    /// Attempt to recover from a port conflict: reap stale OpenHuman processes,
    /// wait briefly for the port to free, then start the embedded core.
    ///
    /// Called from the `recover_port_conflict` Tauri command when the frontend's
    /// boot-check detects the core is unreachable due to a port conflict.
    pub async fn recover_port_conflict(&self) -> RecoveryOutcome {
        log::debug!(
            "[core_process] recover_port_conflict: starting recovery for port {}",
            self.preferred_port
        );

        tokio::task::spawn_blocking(crate::process_recovery::reap_stale_openhuman_processes)
            .await
            .unwrap_or_else(|e| {
                log::warn!("[core_process] recover_port_conflict: reap task panicked: {e}")
            });
        log::debug!("[core_process] recover_port_conflict: stale process reap complete");

        // Give the OS time to release the port after process termination.
        tokio::time::sleep(Duration::from_millis(500)).await;
        log::debug!("[core_process] recover_port_conflict: post-reap wait complete");

        match self.ensure_running().await {
            Ok(()) => {
                let new_port = self.bound_port().unwrap_or(self.preferred_port);
                log::info!(
                    "[core_process] recover_port_conflict: recovery succeeded, core on port {new_port}"
                );
                RecoveryOutcome {
                    success: true,
                    message: format!("Core recovered on port {new_port}"),
                    new_port: Some(new_port),
                    foreign_owner: None,
                }
            }
            Err(err) => {
                // Reaping stale OpenHuman processes didn't free the port, so a
                // foreign process is holding it. Identify it (name + pid) so the
                // frontend can surface it and offer a consent-gated force-quit.
                let port = self.preferred_port;
                let foreign_owner = tokio::task::spawn_blocking(move || identify_port_owner(port))
                    .await
                    .unwrap_or(None);
                log::warn!(
                    "[core_process] recover_port_conflict: recovery failed: {err}; foreign_owner={foreign_owner:?}"
                );
                RecoveryOutcome {
                    success: false,
                    message: format!("Recovery failed: {err}"),
                    new_port: None,
                    foreign_owner,
                }
            }
        }
    }

    /// Terminate the foreign process the user consented to (the pid surfaced in
    /// the prior [`RecoveryOutcome::foreign_owner`]), then restart the core.
    ///
    /// Re-validates that `expected_pid` still owns the port immediately before
    /// killing — closing the PID-reuse window and refusing if the owner changed,
    /// the port is already free, or the owner is OpenHuman's own process.
    pub async fn force_quit_port_owner(&self, expected_pid: u32) -> RecoveryOutcome {
        let port = self.preferred_port;
        let self_pid = std::process::id();
        log::info!("[core_process] force_quit_port_owner: port {port} expected_pid {expected_pid}");

        let current = tokio::task::spawn_blocking(move || find_pid_on_port(port))
            .await
            .unwrap_or(None);
        let pid = match validate_kill_target(current, expected_pid, self_pid) {
            Ok(pid) => pid,
            Err(reason) => {
                log::warn!("[core_process] force_quit_port_owner: refused: {reason}");
                return RecoveryOutcome {
                    success: false,
                    message: reason,
                    new_port: None,
                    foreign_owner: None,
                };
            }
        };

        // Best-effort: a TERM failure is non-fatal because the escalation below
        // re-validates ownership and force-kills if the process is still there.
        if let Err(err) =
            tokio::task::spawn_blocking(move || crate::process_kill::kill_pid_term(pid))
                .await
                .unwrap_or_else(|e| Err(format!("SIGTERM task panicked: {e}")))
        {
            log::debug!(
                "[core_process] force_quit_port_owner: SIGTERM pid {pid} (best-effort): {err}"
            );
        }
        tokio::time::sleep(Duration::from_millis(500)).await;

        // Re-validate before escalating: a bare `== Some(pid)` would SIGKILL a
        // different process that reused the pid and rebound the port within the
        // grace window, and would skip the self/protected-pid guards.
        let still = tokio::task::spawn_blocking(move || find_pid_on_port(port))
            .await
            .unwrap_or(None);
        if validate_kill_target(still, pid, self_pid).is_ok() {
            if let Err(err) =
                tokio::task::spawn_blocking(move || crate::process_kill::kill_pid_force(pid))
                    .await
                    .unwrap_or_else(|e| Err(format!("force-kill task panicked: {e}")))
            {
                log::warn!("[core_process] force_quit_port_owner: force-kill pid {pid}: {err}");
                return RecoveryOutcome {
                    success: false,
                    message: format!("Could not terminate pid {pid}: {err}"),
                    new_port: None,
                    foreign_owner: None,
                };
            }
            tokio::time::sleep(Duration::from_millis(500)).await;
        }

        match self.ensure_running().await {
            Ok(()) => {
                let new_port = self.bound_port().unwrap_or(self.preferred_port);
                log::info!(
                    "[core_process] force_quit_port_owner: core recovered on port {new_port}"
                );
                RecoveryOutcome {
                    success: true,
                    message: format!("Core recovered on port {new_port}"),
                    new_port: Some(new_port),
                    foreign_owner: None,
                }
            }
            Err(err) => RecoveryOutcome {
                success: false,
                message: format!("Recovery failed after terminating pid {pid}: {err}"),
                new_port: None,
                foreign_owner: None,
            },
        }
    }
}

pub fn default_core_port() -> u16 {
    std::env::var("OPENHUMAN_CORE_PORT")
        .ok()
        .and_then(|v| v.parse::<u16>().ok())
        .unwrap_or(7788)
}

/// Whether `OPENHUMAN_CORE_REUSE_EXISTING` is set to a truthy value. Opts
/// back into the pre-#1130 behavior of attaching to whatever is listening
/// on the port without identification — useful for manual harnesses.
pub(crate) fn reuse_existing_listener_enabled() -> bool {
    std::env::var("OPENHUMAN_CORE_REUSE_EXISTING")
        .map(|v| matches!(v.trim(), "1" | "true" | "TRUE" | "yes" | "YES"))
        .unwrap_or(false)
}

async fn is_port_open(port: u16) -> bool {
    matches!(
        timeout(
            Duration::from_millis(150),
            TcpStream::connect(("127.0.0.1", port)),
        )
        .await,
        Ok(Ok(_))
    )
}

#[cfg(unix)]
fn find_pid_on_port(port: u16) -> Option<u32> {
    // Single port-qualified selector: `-iTCP:<port>` ANDs protocol+port. Two
    // separate `-i` flags (`-iTCP -i:<port>`) are ORed by lsof and would match
    // any TCP listener — risking returning an unrelated process as the owner.
    let output = std::process::Command::new("lsof")
        .args(["-nP", &format!("-iTCP:{port}"), "-sTCP:LISTEN", "-t"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_lsof_pid(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(windows)]
fn find_pid_on_port(port: u16) -> Option<u32> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = std::process::Command::new("netstat")
        .args(["-ano", "-p", "TCP"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_netstat_pid(&String::from_utf8_lossy(&output.stdout), port)
}

/// Pure parse of `lsof -t` output (one pid per line; first wins).
#[cfg(unix)]
fn parse_lsof_pid(stdout: &str) -> Option<u32> {
    stdout
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .and_then(|l| l.parse::<u32>().ok())
}

/// Pure parse of `netstat -ano` output for a LISTENING entry on `port`.
///
/// Skips kernel-protected PIDs 0 (System Idle Process) and 4 (NT Kernel) —
/// `HTTP.sys` and kernel-mode socket reservations occasionally surface as
/// LISTENING under PID 4 even though no user-mode owner exists. Killing
/// those is impossible and would otherwise abort startup recovery; if the
/// "owner" is the kernel, callers should fall back to a port reroute
/// instead of trying to take over.
#[allow(dead_code)] // exercised only on windows builds
fn parse_netstat_pid(stdout: &str, port: u16) -> Option<u32> {
    let needle = format!(":{port}");
    for line in stdout.lines() {
        let trimmed = line.trim();
        if !trimmed.contains("LISTENING") {
            continue;
        }
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        // Expected: ["TCP", "127.0.0.1:7788", "0.0.0.0:0", "LISTENING", "1234"]
        if parts.len() >= 5 && parts[1].ends_with(&needle) {
            if let Ok(pid) = parts[parts.len() - 1].parse::<u32>() {
                if pid == 0 || pid == 4 {
                    log::warn!(
                        "[core] netstat reports port {port} owned by protected windows pid {pid}; treating as no-owner"
                    );
                    continue;
                }
                return Some(pid);
            }
        }
    }
    None
}

/// Identify the process currently holding `port`, resolving its pid (via
/// [`find_pid_on_port`]) to a human-readable name. Returns `None` when the
/// port is free or owned by an unidentifiable (e.g. kernel-reserved) holder.
fn identify_port_owner(port: u16) -> Option<PortOwner> {
    let pid = find_pid_on_port(port)?;
    // Empty when the name can't be resolved — the frontend already shows the
    // pid, so a `"PID <n>"` fallback here would render as "PID n (PID n)".
    let name = process_name(pid).unwrap_or_default();
    Some(PortOwner { pid, name })
}

#[cfg(windows)]
fn process_name(pid: u32) -> Option<String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let output = std::process::Command::new("tasklist")
        .args(["/FI", &format!("PID eq {pid}"), "/FO", "CSV", "/NH"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_tasklist_name(&String::from_utf8_lossy(&output.stdout))
}

#[cfg(unix)]
fn process_name(pid: u32) -> Option<String> {
    let output = std::process::Command::new("ps")
        .args(["-p", &pid.to_string(), "-o", "comm="])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_ps_comm(&String::from_utf8_lossy(&output.stdout))
}

/// Pure parse of `tasklist /FO CSV /NH`: the image name is the first quoted
/// CSV field (`"chrome.exe","1234",...`). The "no tasks" sentinel and any
/// non-CSV line yield `None`.
#[allow(dead_code)] // exercised only on windows builds
fn parse_tasklist_name(stdout: &str) -> Option<String> {
    let line = stdout.lines().map(str::trim).find(|l| !l.is_empty())?;
    let name = line.strip_prefix('"')?.split('"').next()?.trim();
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

/// Pure parse of `ps -p <pid> -o comm=`: a single line, reduced to its
/// trailing path component so a full executable path collapses to a file name.
#[allow(dead_code)] // exercised only on unix builds
fn parse_ps_comm(stdout: &str) -> Option<String> {
    let line = stdout.lines().map(str::trim).find(|l| !l.is_empty())?;
    let name = line.rsplit(['/', '\\']).next().unwrap_or(line).trim();
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

/// Decide whether the consent-gated force-quit may proceed. `current_owner` is
/// the pid `find_pid_on_port` reports right before the kill; `expected_pid` is
/// the owner the user was shown and agreed to terminate. Returns the pid to
/// kill, or the reason the kill must be refused.
fn validate_kill_target(
    current_owner: Option<u32>,
    expected_pid: u32,
    self_pid: u32,
) -> Result<u32, String> {
    match current_owner {
        None => Err("the port is no longer held by any process".to_string()),
        Some(pid) if pid == self_pid => Err(format!(
            "refusing to terminate OpenHuman's own process (pid {pid})"
        )),
        // Defense-in-depth: low/kernel pids are never legitimate port owners and
        // must never be signalled, even if one slipped past `find_pid_on_port`.
        // 0 — `kill(0, sig)` broadcasts to the caller's whole process group on
        // Unix; 1 — init/launchd; 4 — Windows NT kernel.
        Some(pid) if pid <= 1 || pid == 4 => {
            Err(format!("refusing to terminate protected pid {pid}"))
        }
        Some(pid) if pid != expected_pid => Err(format!(
            "port owner changed (was pid {expected_pid}, now pid {pid}); not terminating"
        )),
        Some(pid) => Ok(pid),
    }
}

#[cfg(test)]
#[path = "core_process_tests.rs"]
mod tests;
