//! Pre-CEF deep-link forwarding for Linux (issue #2359).
//!
//! On Linux, `openhuman://` OAuth callbacks launch a second OpenHuman
//! binary with the URL in argv. That secondary hits
//! `cef_preflight::check_default_cache()` and exits before Builder::setup
//! runs, so tauri-plugin-deep-link never gets a chance to forward the URL.
//!
//! This module fixes the race by:
//!   1. Primary: bind a Unix domain socket at a stable per-user path BEFORE
//!      the CEF preflight check. Queue any arriving URLs until setup() runs.
//!   2. Secondary (URL in argv): connect to the socket, write the URL(s),
//!      and exit(0). CEF preflight is never reached.

#![cfg(target_os = "linux")]

use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};

/// Stable socket path. Uses $XDG_RUNTIME_DIR when available (per-user,
/// per-session tmpfs, cleaned on reboot), falls back to /tmp with UID.
pub(crate) fn socket_path() -> PathBuf {
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from);
    socket_path_for(
        runtime_dir.as_deref(),
        &std::env::temp_dir(),
        nix::unistd::getuid().as_raw(),
    )
}

fn socket_path_for(runtime_dir: Option<&Path>, temp_dir: &Path, uid: u32) -> PathBuf {
    if let Some(dir) = runtime_dir {
        return dir.join("com.openhuman.app-deeplink.sock");
    }
    // Fallback: include UID so multi-user machines don't collide.
    temp_dir.join(format!("com_openhuman_app_deeplink_{uid}.sock"))
}

/// Filter `openhuman://` URLs out of an argv-style iterator. Split out from
/// `extract_deep_link_urls` so the real filtering logic is unit-testable
/// without mutating the process-global `std::env::args()` — mirrors the
/// Windows sibling `collect_deep_link_urls_from_args`.
pub(crate) fn collect_deep_link_urls_from_args<I, S>(args: I) -> Vec<String>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    args.into_iter()
        .skip(1)
        .filter_map(|arg| {
            let arg = arg.as_ref();
            arg.starts_with("openhuman://").then(|| arg.to_string())
        })
        .collect()
}

/// Collect any `openhuman://` URLs from the process argv.
pub(crate) fn extract_deep_link_urls() -> Vec<String> {
    collect_deep_link_urls_from_args(std::env::args())
}

/// Result of `try_forward_deep_links`.
pub(crate) enum ForwardResult {
    /// URLs were written to the primary's socket; caller should exit(0).
    Forwarded,
    /// Deep-link URL found in argv but no primary socket is listening.
    NoPrimary,
    /// A primary owns the socket but its accept queue stayed full through
    /// every connect attempt, so nothing was forwarded.
    PrimaryBusy,
    /// The primary accepted the connection, but forwarding was not confirmed.
    /// The caller must not exit because the deep-link may have been lost.
    ForwardFailed,
    /// No deep-link URLs in argv; this is a normal launch.
    NoUrls,
}

/// Write all deep-link URLs to an IPC stream and ensure buffered data is sent.
/// A successful socket connection alone does not guarantee that the primary
/// received the payload, so every write and the final flush must succeed.
fn write_urls<W: Write>(writer: &mut W, urls: &[String]) -> std::io::Result<()> {
    let payload = urls.join("\n") + "\n";
    writer.write_all(payload.as_bytes())?;
    writer.flush()
}

fn forward_connected_stream<W: Write>(writer: &mut W, urls: &[String]) -> ForwardResult {
    match write_urls(writer, urls) {
        Ok(()) => ForwardResult::Forwarded,
        Err(e) => {
            log::warn!("[deep-link-ipc] secondary: failed to write URL(s): {e}");
            ForwardResult::ForwardFailed
        }
    }
}

/// Try to forward any `openhuman://` URLs in argv to the primary instance.
/// Call this BEFORE the CEF preflight check.
pub(crate) fn try_forward_deep_links() -> ForwardResult {
    let urls = extract_deep_link_urls();
    if urls.is_empty() {
        return ForwardResult::NoUrls;
    }

    try_forward_urls(&urls, &socket_path())
}

fn try_forward_urls(urls: &[String], path: &Path) -> ForwardResult {
    try_forward_urls_as(urls, path, nix::unistd::getuid().as_raw())
}

/// The owner uid of the socket file at `path`, or `None` when it does not
/// exist. The /tmp fallback path is in a shared directory, so another local
/// user can pre-create it.
fn socket_owner(path: &Path) -> Option<u32> {
    use std::os::unix::fs::MetadataExt;
    std::fs::symlink_metadata(path).ok().map(|meta| meta.uid())
}

/// The uid of the process on the other end of a connected socket
/// (`SO_PEERCRED`). Checked on the stream itself, so a socket swapped in at the
/// path between any file check and `connect` cannot receive the URLs.
fn peer_uid(stream: &UnixStream) -> Option<u32> {
    nix::sys::socket::getsockopt(stream, nix::sys::socket::sockopt::PeerCredentials)
        .ok()
        .map(|credentials| credentials.uid())
}

/// Connects without waiting on the listener: a socket whose accept queue is
/// full fails with `WouldBlock` instead of blocking the launch.
fn connect_nonblocking(path: &Path) -> std::io::Result<UnixStream> {
    use nix::sys::socket::{connect, socket, AddressFamily, SockFlag, SockType, UnixAddr};
    use std::os::fd::AsRawFd;

    let fd = socket(
        AddressFamily::Unix,
        SockType::Stream,
        SockFlag::SOCK_NONBLOCK | SockFlag::SOCK_CLOEXEC,
        None,
    )?;
    connect(fd.as_raw_fd(), &UnixAddr::new(path)?)?;
    let stream = UnixStream::from(fd);
    stream.set_nonblocking(false)?;
    Ok(stream)
}

const CONNECT_ATTEMPTS: u32 = 10;
const CONNECT_RETRY_DELAY: Duration = Duration::from_millis(100);

fn connect_with_retry(
    path: &Path,
    attempts: u32,
    mut wait: impl FnMut(),
) -> std::io::Result<UnixStream> {
    let mut result = connect_nonblocking(path);
    for _ in 1..attempts {
        match &result {
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                wait();
                result = connect_nonblocking(path);
            }
            _ => break,
        }
    }
    result
}

fn try_forward_urls_as(urls: &[String], path: &Path, uid: u32) -> ForwardResult {
    try_forward_urls_with(urls, path, uid, CONNECT_ATTEMPTS, || {
        std::thread::sleep(CONNECT_RETRY_DELAY)
    })
}

fn try_forward_urls_with(
    urls: &[String],
    path: &Path,
    uid: u32,
    attempts: u32,
    wait: impl FnMut(),
) -> ForwardResult {
    log::info!(
        "[deep-link-ipc] secondary: found {} deep-link URL(s), trying socket at {}",
        urls.len(),
        path.display()
    );

    match connect_with_retry(path, attempts, wait) {
        Ok(mut stream) => {
            // Only our own primary may receive `openhuman://auth?token=…`.
            if peer_uid(&stream) != Some(uid) {
                log::warn!(
                    "[deep-link-ipc] secondary: socket at {} is held by another user; \
                     not forwarding deep links to it",
                    path.display()
                );
                return ForwardResult::NoPrimary;
            }
            stream.set_write_timeout(Some(Duration::from_secs(2))).ok();
            let result = forward_connected_stream(&mut stream, urls);
            if matches!(result, ForwardResult::Forwarded) {
                log::info!(
                    "[deep-link-ipc] secondary: {} URL(s) forwarded to primary",
                    urls.len()
                );
            }
            result
        }
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
            log::warn!(
                "[deep-link-ipc] secondary: primary at {} is not accepting connections; \
                 deep links not forwarded",
                path.display()
            );
            ForwardResult::PrimaryBusy
        }
        Err(e) => {
            log::info!(
                "[deep-link-ipc] secondary: no primary socket at {} ({e}); \
                 will become primary",
                path.display()
            );
            ForwardResult::NoPrimary
        }
    }
}

// Pending URLs collected before setup() has an app handle.
static PENDING_URLS: OnceLock<Arc<Mutex<Vec<String>>>> = OnceLock::new();
// Live handler installed by drain_pending_urls — dispatches directly to app.
type LiveHandler = Box<dyn Fn(String) + Send + Sync>;
type LiveHandlerSlot = Mutex<Option<LiveHandler>>;
static LIVE_HANDLER: OnceLock<LiveHandlerSlot> = OnceLock::new();

fn pending_queue() -> &'static Arc<Mutex<Vec<String>>> {
    PENDING_URLS.get_or_init(|| Arc::new(Mutex::new(Vec::new())))
}

fn live_handler() -> &'static LiveHandlerSlot {
    LIVE_HANDLER.get_or_init(|| Mutex::new(None))
}

/// Strip query string and fragment from a deep-link URL before logging.
/// OAuth callbacks carry tokens in the query string; logging the raw URL
/// would persist secrets in log files and crash reports.
fn redact_url_for_log(url: &str) -> String {
    url.parse::<url::Url>()
        .map(|mut parsed| {
            parsed.set_query(None);
            parsed.set_fragment(None);
            parsed.to_string()
        })
        .unwrap_or_else(|_| "<invalid deep link>".to_string())
}

fn dispatch_url(url: String) {
    // Try the live handler first.
    if let Ok(guard) = live_handler().lock() {
        if let Some(ref handler) = *guard {
            handler(url);
            return;
        }
    }
    // No live handler yet — queue for drain_pending_urls.
    if let Ok(mut q) = pending_queue().lock() {
        log::debug!(
            "[deep-link-ipc] queued URL (no handler yet): {}",
            redact_url_for_log(&url)
        );
        q.push(url);
    }
}

/// RAII guard: removes the socket file when dropped.
pub(crate) struct DeepLinkSocketGuard {
    path: PathBuf,
}

impl Drop for DeepLinkSocketGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
        log::debug!(
            "[deep-link-ipc] socket cleaned up at {}",
            self.path.display()
        );
    }
}

/// Bind the deep-link socket and start the listener thread.
/// Returns `None` if binding fails (non-fatal — log and continue).
///
/// Uses a bind-first approach to avoid the race where a secondary instance
/// unconditionally removes a live primary's socket file: we only remove the
/// file when we can confirm it is stale (nothing is listening behind it).
pub(crate) fn bind_and_listen() -> Option<DeepLinkSocketGuard> {
    bind_and_listen_as(socket_path(), nix::unistd::getuid().as_raw())
}

fn bind_and_listen_as(path: PathBuf, uid: u32) -> Option<DeepLinkSocketGuard> {
    let listener = match UnixListener::bind(&path) {
        Ok(l) => l,
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
            // Another user's socket is neither our primary nor ours to unlink.
            // One that vanished since `bind` (an old instance exiting) falls
            // through to the rebind below.
            if socket_owner(&path).is_some_and(|owner| owner != uid) {
                log::warn!(
                    "[deep-link-ipc] socket {} is owned by another user; \
                     deep-link forwarding disabled for this session",
                    path.display()
                );
                return None;
            }
            // A socket file already exists.  Probe whether a live primary
            // is behind it before deciding to unlink.
            match connect_nonblocking(&path) {
                Ok(_) => {
                    log::debug!(
                        "[deep-link-ipc] socket {} is live; skipping bind \
                         (primary already running)",
                        path.display()
                    );
                    return None;
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    log::warn!(
                        "[deep-link-ipc] socket {} is live but not accepting; \
                         skipping bind",
                        path.display()
                    );
                    return None;
                }
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused
                    ) =>
                {
                    log::debug!(
                        "[deep-link-ipc] removing stale socket at {}",
                        path.display()
                    );
                    let _ = std::fs::remove_file(&path);
                    match UnixListener::bind(&path) {
                        Ok(l) => l,
                        Err(e2) => {
                            log::warn!(
                                "[deep-link-ipc] failed to bind socket at {} after \
                                 removing stale file — deep-link forwarding from \
                                 secondary instances will not work: {e2}",
                                path.display()
                            );
                            return None;
                        }
                    }
                }
                Err(e) => {
                    log::warn!(
                        "[deep-link-ipc] could not probe socket at {} — deep-link \
                         forwarding from secondary instances will not work: {e}",
                        path.display()
                    );
                    return None;
                }
            }
        }
        Err(e) => {
            log::warn!(
                "[deep-link-ipc] failed to bind socket at {} — deep-link forwarding \
                 from secondary instances will not work: {e}",
                path.display()
            );
            return None;
        }
    };

    let path_clone = path.clone();
    std::thread::Builder::new()
        .name("deep-link-ipc-listener".into())
        .spawn(move || {
            log::info!(
                "[deep-link-ipc] primary: listening on {}",
                path_clone.display()
            );
            for stream in listener.incoming() {
                match stream {
                    Ok(stream) => handle_connection(stream),
                    Err(e) => {
                        log::debug!("[deep-link-ipc] accept error: {e}");
                        // Listener is gone (guard dropped) — stop.
                        break;
                    }
                }
            }
            log::info!("[deep-link-ipc] listener thread exiting");
        })
        .ok();
    Some(DeepLinkSocketGuard { path })
}

fn handle_connection(stream: UnixStream) {
    stream.set_read_timeout(Some(Duration::from_secs(3))).ok();
    let reader = BufReader::new(stream);
    for line in reader.lines() {
        match line {
            Ok(url) if url.starts_with("openhuman://") => {
                log::info!(
                    "[deep-link-ipc] primary: received deep-link URL: {}",
                    redact_url_for_log(&url)
                );
                dispatch_url(url);
            }
            Ok(other) => {
                log::debug!("[deep-link-ipc] primary: ignoring non-deep-link line: {other}");
            }
            Err(e) => {
                log::debug!("[deep-link-ipc] primary: read error: {e}");
                break;
            }
        }
    }
}

/// Drain any URLs queued before setup() ran, then install a live handler
/// that emits `deep-link://new-url` events directly to the app handle.
/// Call this from Builder::setup() after deep-link registration.
pub(crate) fn drain_pending_urls<R: tauri::Runtime>(app: &tauri::AppHandle<R>) {
    use tauri::Emitter;

    // Install the live handler first so future URLs don't queue.
    let app_clone = app.clone();
    if let Ok(mut guard) = live_handler().lock() {
        *guard = Some(Box::new(move |url: String| {
            if let Ok(parsed) = url.parse::<url::Url>() {
                let urls = vec![parsed];
                if let Err(e) = app_clone.emit("deep-link://new-url", &urls) {
                    log::warn!("[deep-link-ipc] failed to emit deep-link event: {e}");
                }
            } else {
                log::warn!("[deep-link-ipc] received malformed deep-link URL");
            }
        }));
    }

    // Drain any URLs that arrived before setup().
    let pending: Vec<String> = pending_queue()
        .lock()
        .map(|mut q| std::mem::take(&mut *q))
        .unwrap_or_default();

    if !pending.is_empty() {
        log::info!(
            "[deep-link-ipc] draining {} queued deep-link URL(s)",
            pending.len()
        );
    }
    for url in pending {
        if let Ok(parsed) = url.parse::<url::Url>() {
            let urls = vec![parsed];
            if let Err(e) = app.emit("deep-link://new-url", &urls) {
                log::warn!("[deep-link-ipc] failed to emit queued deep-link URL: {e}");
            }
        }
    }
}

#[cfg(test)]
#[path = "deep_link_ipc_tests.rs"]
mod tests;
