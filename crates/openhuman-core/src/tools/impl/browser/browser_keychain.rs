//! Origin-bound password placeholders for the browser's `fill` and `type`.
//!
//! An agent that must enter a site's password types the placeholder
//! `{{keychain:<site>}}` instead. The password is swapped in here, at the
//! browser boundary, just before the action goes to TinyComputer, and only
//! when the page it is typed into is on `<site>` (the host itself or a
//! subdomain, over https) and the snapshot the agent acts from lists no
//! frame: a snapshot ref does not say which frame its element is in, so on a
//! page with frames the field may belong to another site. A look-alike page,
//! or a page with a frame, gets nothing: the action is refused and no
//! password is fetched.
//!
//! The password comes from `[browser] keychain_command`, an executable the
//! host configures (never the agent: the settings RPC cannot set it). It is
//! run without a shell as `<command> <page host>` and its standard output is
//! the password. The password never reaches the model: the action the agent
//! sees, the approval gate's summary and every log line carry the
//! placeholder, and the reply TinyComputer sends back has the password
//! replaced before the tool returns it.

use std::time::Duration;

use anyhow::{anyhow, bail, Context};
use serde_json::Value;
use tinycomputer_bus::browser::{Action, ReadRequest, SessionId, Snapshot};
use zeroize::Zeroizing;

use crate::modules::browser::BrowserClient;

const OPEN: &str = "{{keychain:";
const CLOSE: &str = "}}";
/// How long the keychain command may take.
const COMMAND_TIMEOUT: Duration = Duration::from_secs(10);
/// What a password the command prints may be at most.
const MAX_SECRET_BYTES: usize = 1024;
/// What stands in for a password in anything returned to the agent.
pub(super) const MASK: &str = "[keychain]";
/// How many times over a password is looked for escaped: a quoted name in a
/// snapshot tree, inside a JSON reply, inside an error or a pretty-printed
/// tool result.
const ESCAPE_DEPTH: usize = 3;

/// How long a filled password is still masked in what the browser returns.
const REMEMBER_FILLED: Duration = Duration::from_secs(6 * 3600);
/// The most filled passwords remembered at once.
const MAX_REMEMBERED: usize = 64;

/// Passwords typed from the keychain lately, process-wide. A filled field
/// stays on the page: a later snapshot, page read or task step of any
/// session would show what was typed into a text field, so every browser
/// reply is masked against these, not only the fill's own.
type FilledPasswords = std::sync::Mutex<Vec<(std::time::Instant, Zeroizing<String>)>>;

fn filled() -> &'static FilledPasswords {
    static FILLED: std::sync::OnceLock<FilledPasswords> = std::sync::OnceLock::new();
    FILLED.get_or_init(|| std::sync::Mutex::new(Vec::new()))
}

pub(super) fn remember(secret: &Zeroizing<String>) {
    let Ok(mut list) = filled().lock() else {
        return;
    };
    let now = std::time::Instant::now();
    list.retain(|(at, _)| now.duration_since(*at) < REMEMBER_FILLED);
    // Typed again: it counts from now.
    if let Some(entry) = list
        .iter_mut()
        .find(|(_, known)| known.as_str() == secret.as_str())
    {
        entry.0 = now;
        return;
    }
    if list.len() >= MAX_REMEMBERED {
        list.remove(0);
    }
    list.push((now, secret.clone()));
}

/// Whether any password the keychain typed is still remembered: the same
/// list [`redact_filled`] masks with, however old the entry, since a page
/// can keep showing a password long after it was typed.
pub(super) fn any_filled() -> bool {
    let Ok(list) = filled().lock() else {
        // A poisoned list may hold passwords: assume it does.
        return true;
    };
    list.iter().any(|(_, secret)| !secret.is_empty())
}

/// `text` with every password typed from the keychain lately masked.
pub(super) fn redact_filled(text: &str) -> String {
    let Ok(list) = filled().lock() else {
        return text.to_owned();
    };
    list.iter()
        .fold(text.to_owned(), |out, (_, secret)| redact(&out, secret))
}

/// The site a value names when the whole value is one placeholder.
pub(super) fn placeholder_site(value: &str) -> Option<String> {
    let inner = value.trim().strip_prefix(OPEN)?.strip_suffix(CLOSE)?;
    let site = inner.trim().trim_end_matches('.').to_ascii_lowercase();
    let valid = !site.is_empty()
        && site.len() <= 253
        && site.contains('.')
        && site.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        });
    valid.then_some(site)
}

/// Whether any part of a value looks like a placeholder: one that is not the
/// whole value (`pre{{keychain:x}}`) is refused rather than typed literally.
fn mentions_placeholder(value: &str) -> bool {
    value.contains(OPEN)
}

/// The page's host when `page_url` is an https page on `site` or under it.
pub(super) fn host_on_site(page_url: &str, site: &str) -> Option<String> {
    let url = url::Url::parse(page_url).ok()?;
    if url.scheme() != "https" {
        return None;
    }
    let host = url.host_str()?.trim_end_matches('.').to_ascii_lowercase();
    (host == site || host.ends_with(&format!(".{site}"))).then_some(host)
}

/// The page the agent last took a snapshot of, and whether it listed a frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct SeenPage {
    url: String,
    framed: bool,
}

impl SeenPage {
    pub(super) fn of(snapshot: &Snapshot) -> Self {
        Self {
            url: snapshot.url.clone(),
            framed: snapshot
                .refs
                .iter()
                .any(|element| element.role.to_ascii_lowercase().starts_with("iframe")),
        }
    }
}

/// The page host a keychain password may be typed on: `page_url` is an https
/// page on `site`, and the snapshot the agent holds refs from is of that same
/// page and lists no frame.
pub(super) fn fill_host(
    page_url: &str,
    seen: Option<&SeenPage>,
    site: &str,
) -> anyhow::Result<String> {
    let Some(host) = host_on_site(page_url, site) else {
        tracing::warn!(site = %site, "[browser-keychain] refused: the page is not on the placeholder's site");
        bail!("the page is not on {site}; the keychain fills a password only on its own site");
    };
    let Some(seen) = seen.filter(|seen| seen.url == page_url) else {
        tracing::warn!(site = %site, "[browser-keychain] refused: no snapshot of the current page");
        bail!("take a snapshot of this page before filling a keychain password");
    };
    if seen.framed {
        tracing::warn!(site = %site, "[browser-keychain] refused: the page holds a frame");
        bail!("the page on {site} holds a frame; the keychain fills a password only on a page without frames");
    }
    Ok(host)
}

/// The ways `secret` can show in text: as typed, percent-encoded (as in a
/// URL or a form body) or HTML-escaped, and each of those escaped as a JSON
/// string or a quoted Rust string, nested up to [`ESCAPE_DEPTH`] times;
/// longest first, so a longer form is masked whole.
fn shown_forms(secret: &str) -> Vec<Zeroizing<String>> {
    let mut forms: Vec<Zeroizing<String>> = Vec::new();
    for form in encoded_forms(secret) {
        if !form.is_empty() && !forms.contains(&form) {
            forms.push(form);
        }
    }
    let mut level = forms.clone();
    for _ in 0..ESCAPE_DEPTH {
        let mut next = Vec::new();
        for form in &level {
            let quoted = [
                Zeroizing::new(serde_json::to_string(form.as_str()).unwrap_or_default()),
                Zeroizing::new(format!("{:?}", form.as_str())),
            ];
            for quoted in &quoted {
                let escaped = Zeroizing::new(unquoted(quoted).to_owned());
                if !escaped.is_empty() && !forms.contains(&escaped) {
                    forms.push(escaped.clone());
                    next.push(escaped);
                }
            }
        }
        if next.is_empty() {
            break;
        }
        level = next;
    }
    forms.sort_by_key(|form| std::cmp::Reverse(form.len()));
    forms
}

fn encoded_forms(secret: &str) -> Vec<Zeroizing<String>> {
    let percent = urlencoding::encode(secret).into_owned();
    let form_body: String = url::form_urlencoded::byte_serialize(secret.as_bytes()).collect();
    let html = secret
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;");
    let mut forms = vec![
        secret.to_owned(),
        lowercase_escapes(&percent),
        percent,
        lowercase_escapes(&form_body),
        form_body,
        html.replace('\'', "&#39;"),
        html.replace('\'', "&#x27;"),
        html.replace('\'', "&apos;"),
        html,
    ];
    forms.retain(|form| !form.is_empty());
    forms.into_iter().map(Zeroizing::new).collect()
}

fn lowercase_escapes(encoded: &str) -> String {
    let mut out = String::with_capacity(encoded.len());
    let mut chars = encoded.chars();
    while let Some(c) = chars.next() {
        out.push(c);
        if c == '%' {
            for _ in 0..2 {
                if let Some(hex) = chars.next() {
                    out.push(hex.to_ascii_lowercase());
                }
            }
        }
    }
    out
}

fn unquoted(quoted: &str) -> &str {
    quoted
        .strip_prefix('"')
        .and_then(|inner| inner.strip_suffix('"'))
        .unwrap_or_default()
}

/// `text` with `secret`, as typed or escaped, replaced by [`MASK`].
pub(super) fn redact(text: &str, secret: &str) -> String {
    if secret.is_empty() {
        return text.to_owned();
    }
    shown_forms(secret)
        .iter()
        .fold(text.to_owned(), |out, form| {
            out.replace(form.as_str(), MASK)
        })
}

/// A reply with every string that holds `secret` masked.
pub(super) fn redact_value(value: Value, secret: &str) -> Value {
    match value {
        Value::String(text) => Value::String(redact(&text, secret)),
        Value::Array(items) => {
            Value::Array(items.into_iter().map(|v| redact_value(v, secret)).collect())
        }
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(key, v)| (redact(&key, secret), redact_value(v, secret)))
                .collect(),
        ),
        other => other,
    }
}

/// The text field of a fill or type action.
fn typed_text(action: &mut Action) -> Option<&mut String> {
    match action {
        Action::Fill { value, .. } => Some(value),
        Action::Type { text, .. } => Some(text),
        _ => None,
    }
}

/// Runs the keychain command for `host` and returns what it printed.
pub(super) async fn run_command(command: &str, host: &str) -> anyhow::Result<Zeroizing<String>> {
    if !std::path::Path::new(command).is_absolute() {
        bail!("[browser] keychain_command must be an absolute path");
    }
    let child = tokio::process::Command::new(command)
        .arg(host)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .with_context(|| "the keychain command could not start")?;
    let output = tokio::time::timeout(COMMAND_TIMEOUT, child.wait_with_output())
        .await
        .map_err(|_| {
            anyhow!(
                "the keychain command took longer than {}s",
                COMMAND_TIMEOUT.as_secs()
            )
        })?
        .with_context(|| "the keychain command failed")?;
    let stdout = Zeroizing::new(output.stdout);
    if !output.status.success() {
        bail!("the keychain has no password for {host}");
    }
    if stdout.len() > MAX_SECRET_BYTES {
        bail!("the keychain command printed more than a password");
    }
    let text = std::str::from_utf8(&stdout)
        .map_err(|_| anyhow!("the keychain command printed no text"))?;
    let secret = Zeroizing::new(text.trim_end_matches(['\r', '\n']).to_owned());
    if secret.is_empty() || secret.contains(['\r', '\n']) {
        bail!("the keychain command printed no single password");
    }
    Ok(secret)
}

/// Swaps a `{{keychain:<site>}}` placeholder in a fill or type for the
/// password, when the session's page is on that site and the snapshot the
/// agent acts from lists no frame.
/// Returns the password that was typed in, for the caller to mask in the
/// reply; `None` when the action carries no placeholder.
pub(super) async fn substitute(
    client: &BrowserClient,
    session: &SessionId,
    seen: Option<&SeenPage>,
    action: &mut Action,
) -> anyhow::Result<Option<Zeroizing<String>>> {
    let Some(text) = typed_text(action) else {
        return Ok(None);
    };
    let Some(site) = placeholder_site(text) else {
        if mentions_placeholder(text) {
            bail!("a keychain placeholder must be the whole value: {OPEN}<site>{CLOSE}");
        }
        return Ok(None);
    };
    let command = client
        .config()
        .browser
        .keychain_command
        .clone()
        .filter(|command| !command.trim().is_empty())
        .ok_or_else(|| anyhow!("no keychain is configured ([browser] keychain_command)"))?;
    let page = client
        .read_page(
            session,
            ReadRequest {
                max_chars: 1,
                ..ReadRequest::default()
            },
        )
        .await?;
    let host = fill_host(&page.url, seen, &site)?;
    let secret = run_command(&command, &host).await?;
    remember(&secret);
    tracing::info!(site = %site, "[browser-keychain] filled a password from the keychain");
    *text = secret.to_string();
    Ok(Some(secret))
}

#[cfg(test)]
#[path = "browser_keychain_tests.rs"]
mod tests;
