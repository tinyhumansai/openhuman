//! Loopback HTTP listener for OAuth / magic-link callbacks (RFC 8252).
//!
//! Used as the preferred desktop redirect target ahead of the `openhuman://`
//! deep link: the frontend asks the shell for a callback URL, hands it to the
//! backend as `redirectUri`, and waits for the `loopback-oauth-callback` Tauri
//! event.
//!
//! Two kinds of listener, both bound on `127.0.0.1` and `::1`:
//!
//! - The shell's own sign-in port ([`SIGN_IN_PORT`], else an ephemeral one) is
//!   bound on the first sign-in and held until the process exits. Each
//!   [`start_loopback_oauth_listener`] call without a port only arms a new
//!   attempt (state nonce + deadline) on it.
//! - A caller-chosen port lives for one attempt: it is released on the
//!   state-matching `/auth` request, on `timeout_secs`, or when superseded.
//!
//! Starting either kind supersedes the other's attempt. Only `/auth` is
//! honored: other paths get a 404, and an `/auth` request whose `state=` does
//! not match a live attempt gets a 400. On Linux a connection from a process of
//! another OS user gets a 403 before its request is read.

use std::net::SocketAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use rand::RngCore;
use serde::Serialize;
use tauri::Emitter;

use crate::AppRuntime;
type AppHandle = tauri::AppHandle<AppRuntime>;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::oneshot;
use tokio::time::timeout;

mod sockets;
use sockets::LoopbackSockets;

const LOOPBACK_CALLBACK_EVENT: &str = "loopback-oauth-callback";
const SIGN_IN_PORT: u16 = 53824;
const READ_BUFFER_BYTES: usize = 8 * 1024;
const PER_CONNECTION_READ_TIMEOUT: Duration = Duration::from_secs(5);

struct ActiveListener {
    id: u64,
    tx: oneshot::Sender<()>,
    done: Option<tauri::async_runtime::JoinHandle<()>>,
}

static NEXT_LISTENER_ID: AtomicU64 = AtomicU64::new(1);
static ACTIVE_LISTENER: Mutex<Option<ActiveListener>> = Mutex::new(None);

/// One pending callback: the nonce it must echo and when it stops counting.
struct Attempt {
    state: String,
    deadline: Instant,
}

type AttemptSlot = Arc<Mutex<Option<Attempt>>>;

/// The held sign-in listener: its port and the attempt its accept task serves.
struct SignIn {
    port: u16,
    attempt: AttemptSlot,
}

static SIGN_IN: Mutex<Option<SignIn>> = Mutex::new(None);

fn arm(slot: &AttemptSlot, state: String, lifetime: Duration) {
    *slot.lock().unwrap_or_else(PoisonError::into_inner) = Some(Attempt {
        state,
        deadline: Instant::now() + lifetime,
    });
}

fn disarm_sign_in() {
    if let Some(sign_in) = SIGN_IN
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
    {
        *sign_in
            .attempt
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = None;
    }
}

/// Bind `port`, or an ephemeral port when it is taken (stale openhuman, second
/// instance, unrelated service). The backend `redirectUri` allowlist restricts
/// host but not port.
fn bind_or_ephemeral(port: u16) -> Result<LoopbackSockets, String> {
    LoopbackSockets::bind(port).or_else(|primary_err| {
        log::warn!("[loopback-oauth] {primary_err}; retrying on an ephemeral port");
        LoopbackSockets::bind(0)
            .map_err(|err| format!("{primary_err}; ephemeral fallback also failed: {err}"))
    })
}

/// The held sign-in listener's port and attempt slot. Binds on the first call
/// and returns the new sockets for the caller to serve; later calls return
/// the same port and no sockets.
fn hold_sign_in(
    held: &Mutex<Option<SignIn>>,
    port: u16,
) -> Result<(u16, AttemptSlot, Option<LoopbackSockets>), String> {
    let mut held = held.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(sign_in) = held.as_ref() {
        return Ok((sign_in.port, sign_in.attempt.clone(), None));
    }
    let sockets = bind_or_ephemeral(port)?;
    let port = sockets.port();
    let attempt = AttemptSlot::default();
    *held = Some(SignIn {
        port,
        attempt: attempt.clone(),
    });
    Ok((port, attempt, Some(sockets)))
}

#[cfg(target_os = "linux")]
use openhuman_rpc::loopback_peer::peer_is_current_user;

#[cfg(not(target_os = "linux"))]
fn peer_is_current_user(_local: SocketAddr, _peer: SocketAddr) -> bool {
    true
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct StartResult {
    /// Full redirect URI the backend should redirect to, e.g.
    /// `http://127.0.0.1:53824/auth`. State is appended by the caller.
    pub redirect_uri: String,
    /// State nonce the backend must echo back as `?state=<value>`.
    pub state: String,
}

#[derive(Serialize, Clone)]
struct CallbackPayload {
    /// Full callback URL including query string. Frontend re-uses the existing
    /// `handleAuthDeepLink` parser by converting it to an `openhuman://` URL.
    url: String,
}

/// Signal the active listener to stop and return its join handle so the caller
/// can await its full teardown — critical when re-binding a fixed port, since
/// macOS releases the socket only after the owning task drops the listener.
fn take_active_listener() -> Option<tauri::async_runtime::JoinHandle<()>> {
    if let Ok(mut guard) = ACTIVE_LISTENER.lock() {
        if let Some(mut active) = guard.take() {
            let _ = active.tx.send(());
            return active.done.take();
        }
    }
    None
}

fn cancel_active_listener() {
    let _ = take_active_listener();
}

fn install_active_listener(
    id: u64,
    tx: oneshot::Sender<()>,
    done: tauri::async_runtime::JoinHandle<()>,
) {
    if let Ok(mut guard) = ACTIVE_LISTENER.lock() {
        if let Some(mut old) = guard.replace(ActiveListener {
            id,
            tx,
            done: Some(done),
        }) {
            let _ = old.tx.send(());
            // The previous listener's join handle is dropped here without an
            // await — only the new-start path needs to await teardown. Stray
            // installs (none today) would simply leak the wait, not break.
            old.done.take();
        }
    }
}

/// Only clear the global slot if it still belongs to this listener's id.
/// A superseded listener's exit must NOT wipe out the newer sender installed
/// by the start that cancelled it.
fn clear_active_listener(id: u64) {
    if let Ok(mut guard) = ACTIVE_LISTENER.lock() {
        if guard.as_ref().map(|active| active.id) == Some(id) {
            *guard = None;
        }
    }
}

fn random_state_nonce() -> String {
    let mut bytes = [0u8; 16];
    rand::rng().fill_bytes(&mut bytes);
    hex::encode(bytes)
}

/// Parse the request target (path + query) out of an HTTP/1.x request head.
fn parse_request_target(head: &str) -> Option<&str> {
    let first_line = head.split("\r\n").next()?;
    let mut parts = first_line.split_whitespace();
    let method = parts.next()?;
    let target = parts.next()?;
    if method.eq_ignore_ascii_case("GET") {
        Some(target)
    } else {
        None
    }
}

/// Return the value of `state=` in a query string, if present.
fn extract_state(query: &str) -> Option<&str> {
    query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(k, _)| *k == "state")
        .map(|(_, v)| v)
}

/// Outcome of classifying one HTTP request against the loopback accept loop.
/// Extracted so routing logic can be unit-tested without a live `AppHandle`.
#[derive(Debug, PartialEq)]
enum RequestOutcome {
    /// `/auth` matched and state is valid. Caller should send 200, emit callback.
    AuthCallback { callback_url: String },
    /// `/auth` matched but `state=` did not match a live attempt. Caller sends 400.
    StateMismatch,
    /// Path is not `/auth`. Caller sends 404.
    NotFound,
    /// Method is not GET. Caller sends 405.
    MethodNotAllowed,
}

/// Classify one HTTP/1.x request received by the loopback accept loop.
fn classify_request(head: &str, expected_state: Option<&str>, bound_port: u16) -> RequestOutcome {
    let target = match parse_request_target(head) {
        Some(t) => t.to_string(),
        None => return RequestOutcome::MethodNotAllowed,
    };

    let (path, query) = match target.split_once('?') {
        Some((p, q)) => (p, q),
        None => (target.as_str(), ""),
    };

    if path != "/auth" {
        return RequestOutcome::NotFound;
    }

    match extract_state(query) {
        Some(s) if Some(s) == expected_state => {
            let callback_url = format!("http://127.0.0.1:{bound_port}{target}");
            RequestOutcome::AuthCallback { callback_url }
        }
        _ => RequestOutcome::StateMismatch,
    }
}

const SUCCESS_BODY: &str = "<!doctype html><meta charset=utf-8><title>Signed in</title>\
<body style=\"font-family:system-ui;display:flex;align-items:center;justify-content:center;height:100vh;margin:0;color:#1c1c1e;background:#f5f5f7\">\
<div style=\"text-align:center\"><h2 style=\"margin:0 0 8px\">You're signed in.</h2>\
<p style=\"margin:0;color:#6e6e73\">You can close this tab and return to OpenHuman.</p></div>\
<script>setTimeout(function(){window.close()},250)</script></body>";

const FAILURE_BODY: &str = "<!doctype html><meta charset=utf-8><title>Sign-in not completed</title>\
<body style=\"font-family:system-ui;display:flex;align-items:center;justify-content:center;height:100vh;margin:0;color:#1c1c1e;background:#f5f5f7\">\
<div style=\"text-align:center\"><h2 style=\"margin:0 0 8px\">Sign-in was not completed.</h2>\
<p style=\"margin:0;color:#6e6e73\">No credentials were received. Return to OpenHuman to try again.</p></div></body>";

/// Whether a state-matched callback actually delivered a credential. OpenRouter's
/// Deny redirects back with nothing but the echoed `state=`, and an OAuth error
/// carries `error=`; neither may show the "signed in" page. Only a non-empty
/// `code` (OAuth / PKCE) or `token` (backend login) counts as a credential.
fn callback_carries_credential(query: &str) -> bool {
    let pairs: Vec<(&str, &str)> = query.split('&').filter_map(|p| p.split_once('=')).collect();
    !pairs.iter().any(|(k, _)| *k == "error")
        && pairs
            .iter()
            .any(|(k, v)| matches!(*k, "code" | "token") && !v.is_empty())
}

/// Page served for a state-matched callback: success only when it carried a credential.
fn callback_body(query: &str) -> &'static str {
    if callback_carries_credential(query) {
        SUCCESS_BODY
    } else {
        log::warn!("[loopback-oauth] callback carried no credential (denied or error)");
        FAILURE_BODY
    }
}

fn http_response(status: &str, body: &str) -> Vec<u8> {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {len}\r\nConnection: close\r\nCache-Control: no-store\r\n\r\n{body}",
        len = body.len(),
    )
    .into_bytes()
}

/// Classify `head` against the slot's attempt while it is live; a matching
/// callback consumes the attempt.
fn take_matching(slot: &AttemptSlot, head: &str, bound_port: u16) -> RequestOutcome {
    let mut attempt = slot.lock().unwrap_or_else(PoisonError::into_inner);
    let live = attempt
        .as_ref()
        .filter(|attempt| Instant::now() < attempt.deadline)
        .map(|attempt| attempt.state.as_str());
    let outcome = classify_request(head, live, bound_port);
    if matches!(outcome, RequestOutcome::AuthCallback { .. }) {
        *attempt = None;
    }
    outcome
}

#[tauri::command]
pub async fn start_loopback_oauth_listener(
    app: AppHandle,
    port: Option<u16>,
    timeout_secs: u64,
) -> Result<StartResult, String> {
    let state = random_state_nonce();
    let lifetime = Duration::from_secs(timeout_secs.max(1));
    let emit = move |url: String| {
        if let Err(err) = app.emit(LOOPBACK_CALLBACK_EVENT, CallbackPayload { url }) {
            log::warn!("[loopback-oauth] emit callback event failed: {err}");
        }
    };

    let bound_port = match port {
        None => {
            cancel_active_listener();
            let (bound_port, attempt, sockets) = hold_sign_in(&SIGN_IN, SIGN_IN_PORT)?;
            arm(&attempt, state.clone(), lifetime);
            if let Some(sockets) = sockets {
                log::info!("[loopback-oauth] holding sign-in port {bound_port}");
                tauri::async_runtime::spawn(serve(
                    sockets,
                    attempt,
                    peer_is_current_user,
                    emit,
                    Lifetime::Held,
                ));
            }
            bound_port
        }
        Some(port) => {
            disarm_sign_in();
            // The previous listener's task must end before its port is free.
            if let Some(done) = take_active_listener() {
                let _ = done.await;
            }
            let sockets = bind_or_ephemeral(port)?;
            let bound_port = sockets.port();
            log::info!("[loopback-oauth] listening on port {bound_port}");

            let attempt = AttemptSlot::default();
            arm(&attempt, state.clone(), lifetime);
            let (cancel_tx, cancel_rx) = oneshot::channel::<()>();
            let listener_id = NEXT_LISTENER_ID.fetch_add(1, Ordering::Relaxed);
            let done = tauri::async_runtime::spawn(async move {
                let run = serve(
                    sockets,
                    attempt,
                    peer_is_current_user,
                    emit,
                    Lifetime::OneAttempt,
                );
                tokio::select! {
                    _ = cancel_rx => {
                        log::debug!("[loopback-oauth] cancelled by new start or explicit stop");
                    }
                    finished = timeout(lifetime, run) => match finished {
                        Ok(()) => log::info!("[loopback-oauth] listener finished"),
                        Err(_) => log::warn!(
                            "[loopback-oauth] listener timed out after {}s",
                            lifetime.as_secs()
                        ),
                    },
                }
                clear_active_listener(listener_id);
            });
            install_active_listener(listener_id, cancel_tx, done);
            bound_port
        }
    };

    Ok(StartResult {
        redirect_uri: format!("http://127.0.0.1:{bound_port}/auth"),
        state,
    })
}

#[tauri::command]
pub async fn stop_loopback_oauth_listener() -> Result<(), String> {
    disarm_sign_in();
    cancel_active_listener();
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum Lifetime {
    /// Keep serving after a completed callback.
    Held,
    /// Return after the first completed callback.
    OneAttempt,
}

/// Answer connections on `sockets`, passing each completed callback URL to
/// `emit`. `peer_allowed` gets the accepted connection's local and peer
/// addresses.
async fn serve(
    sockets: LoopbackSockets,
    attempt: AttemptSlot,
    peer_allowed: impl Fn(SocketAddr, SocketAddr) -> bool,
    emit: impl Fn(String),
    lifetime: Lifetime,
) {
    let bound_port = sockets.port();
    loop {
        let sockets::Accepted {
            stream: mut socket,
            local,
            peer,
        } = match sockets.accept().await {
            Ok(accepted) => accepted,
            Err(err) => {
                log::warn!("[loopback-oauth] accept failed: {err}");
                continue;
            }
        };
        if !peer.ip().is_loopback() {
            log::warn!("[loopback-oauth] rejecting non-loopback peer {peer}");
            let _ = socket.shutdown().await;
            continue;
        }
        if !peer_allowed(local, peer) {
            log::warn!("[loopback-oauth] refusing {peer} -> {local}: not this user's process");
            let _ = socket
                .write_all(&http_response("403 Forbidden", "forbidden"))
                .await;
            continue;
        }

        let mut buf = vec![0u8; READ_BUFFER_BYTES];
        let read = match timeout(PER_CONNECTION_READ_TIMEOUT, socket.read(&mut buf)).await {
            Ok(Ok(n)) => n,
            Ok(Err(err)) => {
                log::debug!("[loopback-oauth] read error from {peer}: {err}");
                continue;
            }
            Err(_) => {
                log::debug!("[loopback-oauth] read timeout from {peer}");
                continue;
            }
        };
        if read == 0 {
            continue;
        }

        let head = String::from_utf8_lossy(&buf[..read]);
        match take_matching(&attempt, &head, bound_port) {
            RequestOutcome::MethodNotAllowed => {
                let _ = socket
                    .write_all(&http_response(
                        "405 Method Not Allowed",
                        "method not allowed",
                    ))
                    .await;
            }
            RequestOutcome::NotFound => {
                let _ = socket
                    .write_all(&http_response("404 Not Found", "not found"))
                    .await;
            }
            RequestOutcome::StateMismatch => {
                log::warn!("[loopback-oauth] /auth without a live attempt's state — ignoring");
                let _ = socket
                    .write_all(&http_response("400 Bad Request", FAILURE_BODY))
                    .await;
            }
            RequestOutcome::AuthCallback { callback_url } => {
                let query = callback_url.split_once('?').map_or("", |(_, q)| q);
                let body = callback_body(query);
                let _ = socket.write_all(&http_response("200 OK", body)).await;
                let _ = socket.flush().await;
                // Emitted even without a credential so the frontend leaves its
                // pending state instead of waiting for the timeout.
                emit(callback_url);
                if lifetime == Lifetime::OneAttempt {
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "loopback_oauth_tests.rs"]
mod tests;
