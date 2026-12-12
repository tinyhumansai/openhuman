//! iMessage local-database scanner.
//!
//! Reads `~/Library/Messages/chat.db` on macOS (read-only) and files one
//! document per `(chat_identifier, day)` group in memory's brain, under the
//! `imessage` source, with an `openhuman.memory_brain_ingest` JSON-RPC call.
//!
//! Unlike the webview scanners this needs no CEF / CDP / DOM / IDB — iMessage
//! persists everything in a local SQLite file. One tick is enough; no
//! fast/full split.
//!
//! macOS-only. On other platforms the scanner is a no-op.

#[cfg(target_os = "macos")]
use std::path::PathBuf;
#[cfg(target_os = "macos")]
use std::sync::{Arc, OnceLock};
#[cfg(target_os = "macos")]
use std::time::Duration;

#[cfg(target_os = "macos")]
use parking_lot::Mutex;
#[cfg(target_os = "macos")]
use serde_json::json;
#[cfg(target_os = "macos")]
use tauri::{AppHandle, Runtime};
#[cfg(target_os = "macos")]
use tokio::time::sleep;

/// Shared HTTP client reused across scanner ticks. `reqwest::Client` holds a
/// connection pool and bundles rustls roots at construction — creating one
/// per ingest call burns CPU and fragments keep-alive reuse.
#[cfg(target_os = "macos")]
static HTTP_CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

#[cfg(target_os = "macos")]
fn http_client() -> &'static reqwest::Client {
    HTTP_CLIENT.get_or_init(|| {
        crate::core_rpc::core_client_builder()
            .timeout(Duration::from_secs(10))
            .build()
            .unwrap_or_else(|_| reqwest::Client::new())
    })
}

/// Cap on rows read for a single day's rebuild — chat.db one-day slice is
/// almost always tiny, but we guard against pathological group chats.
#[cfg(target_os = "macos")]
const MAX_MESSAGES_PER_DAY_REBUILD: usize = 5000;

#[cfg(target_os = "macos")]
mod chatdb;
#[cfg(target_os = "macos")]
mod tick;

#[cfg(target_os = "macos")]
const SCAN_INTERVAL: Duration = Duration::from_secs(60);
#[cfg(target_os = "macos")]
const MAX_MESSAGES_PER_TICK: usize = 2000;

/// Registry tracking one scanner per "account". iMessage effectively has one
/// account per macOS user, but we keep the registry shape symmetric with
/// the webview scanners for future multi-account support.
#[cfg(target_os = "macos")]
pub struct ScannerRegistry {
    inner: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
}

#[cfg(target_os = "macos")]
impl ScannerRegistry {
    pub fn new() -> Self {
        Self {
            inner: Mutex::new(None),
        }
    }

    /// Spawn the scanner loop if not already running. Idempotent.
    pub fn ensure_scanner<R: Runtime>(self: Arc<Self>, app: AppHandle<R>, account_id: String) {
        let mut guard = self.inner.lock();
        if guard.is_some() {
            return;
        }
        let handle = tauri::async_runtime::spawn(run_scanner(app, account_id));
        *guard = Some(handle);
    }

    /// Abort the long-lived local database scanner during app shutdown.
    pub fn shutdown(&self) {
        if let Some(handle) = self.inner.lock().take() {
            handle.abort();
            log::info!("[imessage] scanner aborted");
        }
    }
}

#[cfg(target_os = "macos")]
async fn run_scanner<R: Runtime>(app: AppHandle<R>, account_id: String) {
    log::info!(
        "[imessage] scanner up account={} interval={:?}",
        account_id,
        SCAN_INTERVAL
    );

    let db_path = match chat_db_path() {
        Some(p) => p,
        None => {
            log::warn!("[imessage] cannot resolve chat.db path — scanner exiting");
            return;
        }
    };

    // Restore cursor from disk so a crash/restart doesn't re-ingest history.
    let cursor_path = cursor_file_path(&app, &account_id);
    let mut last_rowid: i64 = read_cursor(&cursor_path).unwrap_or(0);
    log::info!(
        "[imessage][{}] cursor restored rowid={} path={:?}",
        account_id,
        last_rowid,
        cursor_path
    );

    let deps = tick::HttpDeps;
    loop {
        let input = tick::TickInput {
            db_path: db_path.clone(),
            last_rowid,
            account_id: account_id.clone(),
        };
        match tick::run_single_tick(input, &deps).await {
            Ok(outcome) => {
                if outcome.skipped_unconnected {
                    log::debug!("[imessage] not connected — skipping tick");
                } else {
                    log::info!(
                        "[imessage][{}] tick ok attempted={} ingested={} cursor={}{}",
                        account_id,
                        outcome.groups_attempted,
                        outcome.groups_ingested,
                        outcome.new_rowid,
                        if outcome.had_group_failure {
                            " (group failure — cursor held)"
                        } else {
                            ""
                        }
                    );
                    if !outcome.had_group_failure && outcome.new_rowid != last_rowid {
                        last_rowid = outcome.new_rowid;
                        if let Err(e) = write_cursor(&cursor_path, last_rowid) {
                            log::warn!("[imessage] cursor persist failed err={}", e);
                        }
                    }
                }
            }
            Err(e) => {
                let msg = e.to_string();
                // Cloud-mode users have no local core sidecar, so the local
                // RPC token is never initialized — every tick would otherwise
                // spam WARN. Drop those to debug; everything else stays loud.
                if msg.contains("core RPC token is not initialized") {
                    log::debug!("[imessage] local core not running — skipping tick");
                } else {
                    log::warn!("[imessage] tick failed err={}", msg);
                }
            }
        }

        sleep(SCAN_INTERVAL).await;
    }
}

/// Match a chat identifier against the user-configured allowlist.
///
/// Semantics:
/// - empty list → allow everything (no filter configured)
/// - contains `*` → allow everything
/// - otherwise → exact match on `chat_id` against any entry (whitespace-trimmed)
#[cfg(target_os = "macos")]
fn chat_allowed(chat_id: &str, allowed: &[String]) -> bool {
    if allowed.is_empty() {
        return true;
    }
    let chat_trim = chat_id.trim();
    allowed
        .iter()
        .map(|s| s.trim())
        .any(|entry| entry == "*" || entry.eq_ignore_ascii_case(chat_trim))
}

/// Ask the core for the current iMessage config via JSON-RPC.
///
/// Returns:
/// - `Ok(Some(allowed_contacts))` when iMessage is connected (allow-list may
///   be empty = "all chats")
/// - `Ok(None)` when iMessage is not connected / config absent
/// - `Err(_)` on transport or parse errors (caller should retry next tick)
#[cfg(target_os = "macos")]
async fn fetch_imessage_gate() -> anyhow::Result<Option<Vec<String>>> {
    let url = crate::core_rpc::core_rpc_url_value();
    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "openhuman.config_get",
        "params": {}
    });
    let req = crate::core_rpc::apply_auth(http_client().post(&url)).map_err(anyhow::Error::msg)?;
    let res = req.json(&body).send().await?;
    if !res.status().is_success() {
        anyhow::bail!("config_get http {}", res.status());
    }
    let v: serde_json::Value = res.json().await?;
    // JSON-RPC envelope is `{"result": {"logs": [...], "result": <Outcome body>}}`
    // so the config lives at `/result/result/config/...`, not `/result/config/...`.
    let imessage = v
        .pointer("/result/result/config/channels_config/imessage")
        .cloned();
    let Some(imessage) = imessage else {
        return Ok(None);
    };
    if imessage.is_null() {
        return Ok(None);
    }
    let contacts = imessage
        .get("allowed_contacts")
        .and_then(|c| c.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(|s| s.trim().to_string()))
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    Ok(Some(contacts))
}

/// Collect `(chat_identifier, anchor_unix_seconds)` pairs touched by a set
/// of new messages — one entry per unique (chat, local-day).
#[cfg(target_os = "macos")]
fn unique_chat_day_keys(messages: &[chatdb::Message]) -> Vec<(String, i64)> {
    use std::collections::HashMap;
    let mut seen: HashMap<(String, String), i64> = HashMap::new();
    for m in messages {
        let Some(chat) = m.chat_identifier.clone() else {
            continue;
        };
        let secs = apple_ns_to_unix(m.date_ns);
        let ymd = seconds_to_ymd(secs);
        seen.entry((chat, ymd)).or_insert(secs);
    }
    seen.into_iter()
        .map(|((chat, _ymd), anchor_secs)| (chat, anchor_secs))
        .collect()
}

/// Path where the last-seen ROWID cursor is persisted, per account.
#[cfg(target_os = "macos")]
fn cursor_file_path<R: Runtime>(app: &AppHandle<R>, account_id: &str) -> PathBuf {
    let base = tauri::Manager::path(app)
        .app_data_dir()
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join(format!("imessage-cursor-{}.txt", account_id))
}

#[cfg(target_os = "macos")]
fn read_cursor(path: &std::path::Path) -> Option<i64> {
    std::fs::read_to_string(path).ok()?.trim().parse().ok()
}

#[cfg(target_os = "macos")]
fn write_cursor(path: &std::path::Path, rowid: i64) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, rowid.to_string())
}

#[cfg(target_os = "macos")]
fn chat_db_path() -> Option<PathBuf> {
    std::env::var("HOME")
        .ok()
        .map(|home| PathBuf::from(home).join("Library/Messages/chat.db"))
}

/// Apple stores message.date as nanoseconds since 2001-01-01 00:00:00 UTC.
/// Return unix-epoch seconds.
#[cfg(target_os = "macos")]
fn apple_ns_to_unix(ns: i64) -> i64 {
    const APPLE_EPOCH_OFFSET: i64 = 978_307_200;
    ns / 1_000_000_000 + APPLE_EPOCH_OFFSET
}

#[cfg(target_os = "macos")]
fn seconds_to_ymd(secs: i64) -> String {
    // Local timezone — users inspect memory docs by their calendar day, not UTC.
    use chrono::{Local, TimeZone};
    Local
        .timestamp_opt(secs, 0)
        .single()
        .map(|dt| dt.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| "unknown".into())
}

/// Compute the `[start, end)` Apple-epoch-nanosecond half-open interval that
/// covers the local calendar day containing `secs` (unix seconds). Used by
/// `read_chat_day` so we can rebuild the full transcript for a given day.
#[cfg(target_os = "macos")]
fn local_day_bounds_apple_ns(secs: i64) -> (i64, i64) {
    use chrono::{Duration as ChronoDuration, Local, TimeZone};
    const APPLE_EPOCH_OFFSET: i64 = 978_307_200;
    let dt = Local
        .timestamp_opt(secs, 0)
        .single()
        .unwrap_or_else(|| Local.timestamp_opt(0, 0).unwrap());
    let start_of_day = dt
        .date_naive()
        .and_hms_opt(0, 0, 0)
        .and_then(|n| Local.from_local_datetime(&n).single())
        .map(|d| d.timestamp())
        .unwrap_or(secs);
    let end_of_day = start_of_day + ChronoDuration::days(1).num_seconds();
    let start_apple = (start_of_day - APPLE_EPOCH_OFFSET) * 1_000_000_000;
    let end_apple = (end_of_day - APPLE_EPOCH_OFFSET) * 1_000_000_000;
    (start_apple, end_apple)
}

/// Best-effort extraction of message body from the `attributedBody` blob
/// (NSKeyedArchiver / typedstream format used by newer macOS Messages).
/// We scan for printable UTF-8 runs of at least 2 chars, picking the
/// longest — good enough for plain-text recall even without a full
/// typedstream decoder. Returns None if nothing plausible is found.
#[cfg(target_os = "macos")]
fn extract_text_from_attributed_body(blob: &[u8]) -> Option<String> {
    let mut runs: Vec<Vec<u8>> = Vec::new();
    let mut cur: Vec<u8> = Vec::new();
    for &b in blob {
        // ASCII printable + common whitespace only. We deliberately drop
        // high-bit bytes (they're usually typedstream framing — 0x81/0x84
        // etc.) because keeping them produces invalid-UTF-8 runs that get
        // dropped later anyway. Tradeoff: loses emoji / non-Latin glyphs
        // stored in attributedBody. A proper typedstream decoder is a
        // follow-up; for memory recall on plain-text messages this is the
        // 80/20 fix.
        let printable = (0x20..=0x7e).contains(&b) || b == b'\n' || b == b'\t';
        if printable {
            cur.push(b);
        } else if cur.len() >= 2 {
            runs.push(std::mem::take(&mut cur));
        } else {
            cur.clear();
        }
    }
    if cur.len() >= 2 {
        runs.push(cur);
    }
    // Pick the longest run that decodes as valid UTF-8 and isn't an
    // obvious typedstream type marker (e.g. "NSString", "NSMutableString",
    // "NSDictionary", "iI"/"NSObject" header bytes).
    let ignored_markers = [
        "NSString",
        "NSMutableString",
        "NSAttributedString",
        "NSMutableAttributedString",
        "NSDictionary",
        "NSMutableDictionary",
        "NSObject",
        "NSArray",
        "NSMutableArray",
        "NSNumber",
        "NSData",
        "streamtyped",
    ];
    runs.into_iter()
        .filter_map(|r| String::from_utf8(r).ok())
        .filter(|s| {
            let trimmed = s.trim();
            trimmed.len() >= 2 && !ignored_markers.contains(&trimmed)
        })
        .max_by_key(|s| s.len())
        .map(|s| s.trim().to_string())
}

#[cfg(target_os = "macos")]
fn format_transcript(messages: &[chatdb::Message]) -> String {
    let mut out = String::new();
    for m in messages {
        let sender = if m.is_from_me {
            "me".to_string()
        } else {
            m.handle_id.clone().unwrap_or_else(|| "unknown".into())
        };
        let body = message_body(m);
        let text = body.replace('\n', " ");
        if text.is_empty() {
            // Pure attachment / reaction with no recoverable text — keep
            // the envelope so the timeline stays complete but mark it.
            let ts = apple_ns_to_unix(m.date_ns);
            out.push_str(&format!("[{}] {}: [non-text]\n", ts, sender));
            continue;
        }
        let ts = apple_ns_to_unix(m.date_ns);
        out.push_str(&format!("[{}] {}: {}\n", ts, sender, text));
    }
    out
}

/// Return the best available body for a message: prefer `text`, then fall
/// back to a heuristic string extracted from `attributedBody` (the binary
/// body that newer macOS versions use when `text` is NULL).
#[cfg(target_os = "macos")]
fn message_body(m: &chatdb::Message) -> String {
    if let Some(t) = m.text.as_deref() {
        if !t.is_empty() {
            return t.to_string();
        }
    }
    if let Some(blob) = m.attributed_body.as_deref() {
        if let Some(decoded) = extract_text_from_attributed_body(blob) {
            return decoded;
        }
    }
    String::new()
}

#[cfg(target_os = "macos")]
async fn ingest_group(_account_id: &str, key: &str, transcript: String) -> anyhow::Result<()> {
    let (chat_id, day) = key.split_once(':').unwrap_or((key, ""));
    let url = crate::core_rpc::core_rpc_url_value();

    let body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "openhuman.memory_brain_ingest",
        "params": {
            "text": transcript,
            "source": "imessage",
            "title": format!("Messages — {} — {}", chat_id, day),
        }
    });

    let req = crate::core_rpc::apply_auth(http_client().post(&url)).map_err(anyhow::Error::msg)?;
    let res = req.json(&body).send().await?;

    if !res.status().is_success() {
        anyhow::bail!("core rpc {}: {}", res.status(), res.text().await?);
    }
    // A JSON-RPC failure (memory off, an unknown method) arrives as a 200.
    let reply: serde_json::Value = res.json().await?;
    if let Some(error) = reply.get("error") {
        let message = error
            .get("message")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("unknown error");
        anyhow::bail!("memory_brain_ingest failed: {message}");
    }

    log::info!("[imessage] memory upsert ok day={}", day);
    Ok(())
}

// Non-macOS stub so the rest of the app compiles unchanged.
#[cfg(not(target_os = "macos"))]
pub struct ScannerRegistry;

#[cfg(not(target_os = "macos"))]
impl ScannerRegistry {
    pub fn new() -> Self {
        Self
    }
    pub fn shutdown(&self) {}
}

#[cfg(all(test, target_os = "macos"))]
#[path = "imessage_scanner_tests.rs"]
mod tests;
