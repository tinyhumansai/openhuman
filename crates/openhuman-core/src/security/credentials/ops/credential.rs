//! `auth.set_credential` / `auth.clear_credential`: install or remove the
//! backend credential the core authenticates with.
//!
//! The core never obtains, validates, exchanges or refreshes a credential.
//! A host (the Tauri shell through `openhuman_tinyhumans::session`, the TUI, an embedder,
//! an operator's CLI) hands over a session JWT, a TinyHumans API key or the
//! offline local token together with whatever it already knows about the
//! user, and the core does the things only it can do with that: activate the
//! user's directory, persist the profile, rebind its process globals, start
//! the credential-gated services, open the scheduler gate and scope Sentry.

use crate::core::runtime::DispatchCtx;
use serde::Deserialize;
use serde_json::{json, Value};

use crate::config::Config;
use crate::core::Outcome;
use crate::security::credentials::jwt::decode_jwt_exp;
use crate::security::credentials::responses::AuthStateResponse;
use crate::security::credentials::session_support::{
    build_session_state, load_app_session_profile, local_session_user_id,
    session_token_from_profile, user_id_from_jwt_claims, CredentialKind, SESSION_EXPIRES_AT_META,
};
use crate::security::credentials::{
    api_key, identity, sentry_scope, AuthService, APP_SESSION_PROVIDER, DEFAULT_AUTH_PROFILE_NAME,
};

use super::gated_services::{
    spawn_integrations_cache_warm, start_credential_gated_services, stop_credential_gated_services,
};
use super::user_scope::{
    activate_user_scope, deactivate_user_scope, rebind_after_credential_change, reload_config_or,
};

const LOG_PREFIX: &str = "[credentials][set-credential]";

/// Treat a session token as expired this many seconds before its real `exp`,
/// so an in-flight request cannot race the boundary into a backend 401. Same
/// skew `classify_session_token` applies at use time.
const EXPIRY_SKEW_SECS: i64 = 30;

/// Marks a stored user payload as not yet confirmed against the backend. A
/// host that accepts a JWT while the backend is unreachable stores this
/// placeholder and replaces it with the real `/auth/me` answer later — through
/// a second `set_credential` with the same token, which takes the refresh path.
pub const PENDING_BACKEND_VALIDATION_FIELD: &str = "pendingBackendValidation";

/// Serialises credential mutations so two hosts' callbacks cannot interleave
/// their activation / teardown side effects.
pub(crate) static CREDENTIAL_MUTATION_LOCK: tokio::sync::Mutex<()> =
    tokio::sync::Mutex::const_new(());

/// `auth.set_credential` parameters.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetCredentialRequest {
    /// The secret: a session JWT, an API key, or the local offline token.
    pub token: String,
    /// `"session"`, `"api-key"` or `"local"`. Defaults to classifying `token`
    /// by shape; an API key must be named explicitly.
    #[serde(default)]
    pub kind: Option<String>,
    /// The backend user id. Optional when `user` carries one or the JWT has a
    /// subject claim; required otherwise for a session.
    #[serde(default, alias = "user_id")]
    pub user_id: Option<String>,
    /// The user payload (the host's `/auth/me` answer, or the local user).
    #[serde(default)]
    pub user: Option<Value>,
    /// Normalized backend used by the host to validate this session.
    #[serde(default)]
    pub issuing_backend: Option<String>,
}

fn sanitize_user(user: Option<Value>) -> Option<Value> {
    match user {
        Some(Value::Object(map)) if map.is_empty() => None,
        Some(Value::Null) => None,
        other => other,
    }
}

fn user_id_from_payload(user: Option<&Value>) -> Option<String> {
    user.and_then(crate::security::credentials::jwt::user_id_from_profile_payload)
}

fn normalize_local_user(user: Value, local_user_id: &str) -> Value {
    let mut map = match user {
        Value::Object(map) => map,
        other => return other,
    };
    map.insert("id".to_string(), Value::String(local_user_id.to_string()));
    map.insert("_id".to_string(), Value::String(local_user_id.to_string()));
    Value::Object(map)
}

/// What `set_credential` resolved before touching any state.
struct Resolved {
    kind: CredentialKind,
    token: String,
    user_id: Option<String>,
    user: Option<Value>,
    expires_at: Option<chrono::DateTime<chrono::Utc>>,
}

fn resolve(request: SetCredentialRequest) -> Result<Resolved, String> {
    let token = request.token.trim().to_string();
    if token.is_empty() {
        return Err("token is required".to_string());
    }
    let kind = match request
        .kind
        .as_deref()
        .map(str::trim)
        .filter(|k| !k.is_empty())
    {
        Some(raw) => CredentialKind::parse(raw).ok_or_else(|| {
            format!("unknown credential kind {raw:?}; expected session, api-key or local")
        })?,
        None => CredentialKind::classify(&token),
    };
    let explicit_user_id = request
        .user_id
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    let user = sanitize_user(request.user);

    match kind {
        CredentialKind::ApiKey => Ok(Resolved {
            kind,
            token,
            user_id: None,
            user: None,
            expires_at: None,
        }),
        CredentialKind::Local => {
            let local_id = local_session_user_id();
            let user = user.ok_or_else(|| "local session requires a user payload".to_string())?;
            let user = normalize_local_user(user, &local_id);
            Ok(Resolved {
                kind,
                token,
                user_id: Some(local_id),
                user: Some(user),
                expires_at: None,
            })
        }
        CredentialKind::Session => {
            let expires_at = decode_jwt_exp(&token);
            if let Some(exp) = expires_at {
                if chrono::Utc::now() + chrono::Duration::seconds(EXPIRY_SKEW_SECS) >= exp {
                    return Err(format!(
                        "CREDENTIAL_EXPIRED: session token expired at {}; obtain a fresh one",
                        exp.to_rfc3339()
                    ));
                }
            }
            let user_id = explicit_user_id
                .or_else(|| user_id_from_payload(user.as_ref()))
                .or_else(|| user_id_from_jwt_claims(&token))
                .ok_or_else(|| {
                    "userId required: the token carries no subject claim and no user payload named one"
                        .to_string()
                })?;
            if !crate::config::is_plain_user_id(&user_id) {
                return Err("userId invalid: must be a single path segment".to_string());
            }
            Ok(Resolved {
                kind,
                token,
                user_id: Some(user_id),
                user,
                expires_at,
            })
        }
    }
}

/// Install a backend credential. See the module docs for what the core does
/// with it; see [`SetCredentialRequest`] for what the host must supply.
///
/// Calling it again with the **same token and user** is a cheap refresh: only
/// the stored user payload and expiry are rewritten (no directory activation,
/// no purge, no service restart). A **different user** than the one stored is
/// signed out first so `active_user.toml` never points at one user while
/// another's profile exists.
pub async fn set_credential(
    ctx: &DispatchCtx,
    config: &Config,
    request: SetCredentialRequest,
) -> Result<Outcome<AuthStateResponse>, String> {
    refuse_process_credential_in_saas("set_credential")?;
    let issuing_backend = request.issuing_backend.clone();
    let resolved = resolve(request)?;
    let issuing_backend = if resolved.kind == CredentialKind::Session {
        issuing_backend
            .as_deref()
            .map(crate::security::credentials::session_support::normalize_session_backend)
            .transpose()?
    } else {
        None
    };
    let _mutation = CREDENTIAL_MUTATION_LOCK.lock().await;

    if resolved.kind == CredentialKind::ApiKey {
        let was_authenticated =
            crate::security::credentials::session_support::has_backend_credential(config).await;
        api_key::store_api_key(config, &resolved.token)
            .await
            .map_err(|e| e.to_string())?;
        crate::integrations::composio::invalidate_connected_integrations_cache();
        // API-key-backed runs must not retain a previous session identity in
        // prompt composition or observability scope.
        identity::clear_current_user();
        sentry_scope::clear();
        if !was_authenticated {
            start_credential_gated_services(ctx, config).await;
        } else {
            spawn_integrations_cache_warm(ctx, config);
        }
        crate::platform::llm_gate::set_signed_out(false);
        #[cfg(feature = "channels")]
        crate::channels::session::resume_channel_service();
        tracing::info!(
            domain = "credentials",
            operation = "set_credential",
            "{LOG_PREFIX} api key stored"
        );
        let state = build_session_state(config).await?;
        publish_credential_changed(ctx, CredentialKind::ApiKey.as_str());
        return Ok(Outcome::single_log(state, "api key stored"));
    }

    let user_id = resolved
        .user_id
        .clone()
        .expect("session and local credentials always resolve a user id");
    let mut logs = Vec::new();

    // Refresh vs. install vs. account switch, decided on the stored profile.
    let existing = load_app_session_profile(config).await?;
    let existing_token = session_token_from_profile(existing.as_ref());
    let existing_user_id = existing
        .as_ref()
        .and_then(|p| p.metadata.get("user_id").cloned());
    let same_token = existing_token.as_deref() == Some(resolved.token.as_str());
    let same_user = existing_user_id.as_deref() == Some(user_id.as_str());
    let refresh = same_token && same_user;

    let mut metadata = std::collections::HashMap::new();
    if resolved.kind == CredentialKind::Session {
        let previous_backend = existing
            .as_ref()
            .filter(|_| same_token)
            .and_then(|profile| {
                profile.metadata.get(
                    crate::security::credentials::session_support::SESSION_ISSUING_BACKEND_META,
                )
            });
        if let (Some(previous), Some(issuing)) = (previous_backend, issuing_backend.as_ref()) {
            if previous != issuing {
                return Err("SESSION_BACKEND_MISMATCH: cannot rebind a stored session to a different backend".into());
            }
        }
        if let Some(backend) = previous_backend.cloned().or(issuing_backend) {
            metadata.insert(
                crate::security::credentials::session_support::SESSION_ISSUING_BACKEND_META
                    .to_string(),
                backend,
            );
        }
    }
    if existing_token.is_some() && !same_user {
        tracing::info!(
            domain = "credentials",
            operation = "set_credential",
            "{LOG_PREFIX} credential names a different user than the stored one; clearing the previous session first"
        );
        let cleared = clear_session_credential(ctx, config).await?;
        logs.extend(cleared.logs);
    }
    metadata.insert("user_id".to_string(), user_id.clone());
    if let Some(user) = &resolved.user {
        metadata.insert("user_json".to_string(), user.to_string());
    } else if let Some(previous) = existing
        .as_ref()
        .filter(|_| refresh)
        .and_then(|p| p.metadata.get("user_json").cloned())
    {
        // A refresh without a payload keeps the one already stored.
        metadata.insert("user_json".to_string(), previous);
    }
    if let Some(exp) = resolved.expires_at {
        // Recorded so `require_live_session_token` can reject an expired token
        // locally instead of firing a doomed backend 401 (#3297).
        metadata.insert(SESSION_EXPIRES_AT_META.to_string(), exp.to_rfc3339());
    }

    let effective_config = if refresh {
        logs.push("credential refreshed (same secret, same user)".to_string());
        config.clone()
    } else {
        logs.extend(activate_user_scope(ctx, &user_id).await?);
        // Reload so auth-profiles.json, the encryption key and the workspace
        // resolve to the user-scoped location before the profile is written.
        let effective = reload_config_or(ctx, config).await?;
        if resolved.kind == CredentialKind::Local {
            match crate::config::ops::set_onboarding_completed(ctx, false).await {
                Ok(_) => {
                    logs.push("onboarding left incomplete for local session setup".to_string())
                }
                Err(error) => logs.push(format!(
                    "onboarding setup warning for local session: {error}"
                )),
            }
            logs.push("local session accepted without backend validation".to_string());
        }
        effective
    };

    if !refresh {
        crate::integrations::composio::invalidate_connected_integrations_cache();
        // Rebind before the session is stored. With a storage backend the auth
        // profiles live in the installed backend, and the default backend
        // belongs to the profile (`users/<id>/storage.db`): a session stored
        // first would land in the previous profile's database and read back
        // as absent once the rebind installs this user's. A failed rebind
        // stores nothing, so a retry takes this install path again rather
        // than the refresh fast-path that skips the bind.
        rebind_after_credential_change(ctx, &effective_config, "credential installed").await?;
        logs.push("process globals rebound after credential install".to_string());
    }

    let auth = AuthService::from_config(&effective_config);
    auth.store_provider_token(
        APP_SESSION_PROVIDER,
        DEFAULT_AUTH_PROFILE_NAME,
        &resolved.token,
        metadata,
        true,
    )
    .await
    .map_err(|e| e.to_string())?;
    logs.push(format!("{} credential stored", resolved.kind.as_str()));

    if !refresh {
        start_credential_gated_services(ctx, &effective_config).await;
        logs.push("credential-gated services started".to_string());
    }

    // Open the scheduler gate now that a live credential is in place; workers
    // sleeping in the paused poll loop resume at their next iteration.
    crate::platform::llm_gate::set_signed_out(false);
    #[cfg(feature = "channels")]
    crate::channels::session::resume_channel_service();
    // An API key wins over a session for every backend request. Keep the
    // process identity aligned with that effective credential.
    if api_key::has_api_key(&effective_config).await {
        sentry_scope::clear();
        identity::clear_current_user();
    } else {
        sentry_scope::bind(&user_id);
        identity::set_current_user(resolved.user.clone().or_else(|| {
            existing
                .as_ref()
                .filter(|_| refresh)
                .and_then(|p| p.metadata.get("user_json").cloned())
                .and_then(|raw| serde_json::from_str(&raw).ok())
        }));
    }
    tracing::info!(
        domain = "credentials",
        operation = "set_credential",
        kind = resolved.kind.as_str(),
        refresh,
        "{LOG_PREFIX} credential installed"
    );

    let state = build_session_state(&effective_config).await?;
    publish_credential_changed(ctx, resolved.kind.as_str());
    Ok(Outcome::new(state, logs))
}

/// Remove the stored credential of `kind` — or every credential when `None`.
/// A session (or local) removal runs the sign-out teardown; an API-key removal
/// only closes the scheduler gate when no other credential remains.
pub async fn clear_credential(
    ctx: &DispatchCtx,
    config: &Config,
    kind: Option<CredentialKind>,
) -> Result<Outcome<Value>, String> {
    clear_credential_with(ctx, config, kind, |to, key| async move {
        api_key::store_api_key(&to, &key).await.map(|_| ())
    })
    .await
}

/// [`clear_credential`] with the carry of the API key into the signed-out
/// workspace passed in, so a test can make it fail. Production passes
/// [`api_key::store_api_key`].
pub(crate) async fn clear_credential_with<F, Fut>(
    ctx: &DispatchCtx,
    config: &Config,
    kind: Option<CredentialKind>,
    carry: F,
) -> Result<Outcome<Value>, String>
where
    F: FnOnce(Config, String) -> Fut,
    Fut: std::future::Future<Output = anyhow::Result<()>>,
{
    refuse_process_credential_in_saas("clear_credential")?;
    let _mutation = CREDENTIAL_MUTATION_LOCK.lock().await;
    let mut logs = Vec::new();
    let mut removed_session = false;
    let mut removed_api_key = false;

    // The API key is persisted beside `config`'s state dir, which is the
    // user-scoped directory while a session is active. Deactivating that
    // session moves every process global to the pre-login/signed-out
    // workspace, so a key left in place would be stranded under
    // `users/<id>` while the rest of the process reads `users/local` and
    // reports signed out (#6318). Snapshot it before teardown so it can
    // either be carried forward (a session/local-only clear) or removed
    // outright at its real location (`kind: None` clears everything, but
    // the API-key clear below runs against the post-teardown config and
    // would otherwise miss it).
    let source_api_key = if matches!(
        kind,
        None | Some(CredentialKind::Session) | Some(CredentialKind::Local)
    ) {
        api_key::get_api_key(config)
            .await
            .map_err(|e| e.to_string())?
    } else {
        None
    };

    let mut effective_config = config.clone();
    let mut cleared_source_api_key = false;
    if matches!(
        kind,
        None | Some(CredentialKind::Session) | Some(CredentialKind::Local)
    ) {
        // Remove the key at its source while the source's store is still the
        // installed one. The teardown below rebinds storage, and with the
        // default backend (one database per profile) the signed-out
        // workspace is another database: after it the source copy can no
        // longer be reached, and left behind it would resurrect on the next
        // login to this account (#6318). With a shared store or the
        // per-directory files this is the same record or file the carry below
        // writes again.
        if source_api_key.is_some() {
            cleared_source_api_key = api_key::clear_api_key(config)
                .await
                .map_err(|e| e.to_string())?;
        }

        // A failure from here on puts the key back where it was, but only
        // while that store is still the installed one: profiles follow the
        // installed backend, so after a rebind to another database a write
        // through `config` would land in the signed-out store under this
        // user's secret namespace, where nothing reads it.
        // A teardown can fail before its rebind (the source is still
        // installed) or after it (a later rebind step); the check covers both.
        let source_url = crate::storage::installed_url();
        let failure_key = source_api_key.clone();
        let fail = |reason: &'static str, error: String| async move {
            let Some(key) = failure_key.as_deref() else {
                return error;
            };
            if crate::storage::installed_url() == source_url {
                restore_api_key(config, Some(key), reason).await;
                return error;
            }
            tracing::error!(
                domain = "credentials",
                operation = "clear_credential",
                reason,
                "{LOG_PREFIX} api key lost: the sign-out failed after storage moved off its source"
            );
            format!("{error}; the API key could not be kept and must be entered again")
        };
        let outcome = match clear_session_credential(ctx, config).await {
            Ok(outcome) => outcome,
            Err(error) => return Err(fail("teardown failed", error).await),
        };
        let (removed, signed_out_config) = outcome.value;
        removed_session = removed;
        logs.extend(outcome.logs);

        // The teardown rebound every process global to the signed-out
        // workspace whether or not a session profile was found; follow it so
        // the api-key checks below agree with `auth.get_state`.
        effective_config = signed_out_config;
        if let Some(key) = source_api_key.as_deref() {
            if matches!(
                kind,
                Some(CredentialKind::Session) | Some(CredentialKind::Local)
            ) {
                // A session/local-only clear preserves the key that was
                // actually active: carry it to the signed-out workspace,
                // overwriting whatever the destination already held. This RPC
                // is only removing the session — an unrelated, stale key at
                // the pre-login workspace must never silently outrank the key
                // that was the effective credential a moment ago (#6318).
                if let Err(error) = carry(effective_config.clone(), key.to_string()).await {
                    return Err(fail("carry failed", error.to_string()).await);
                }
                logs.push("api key carried forward to the signed-out workspace".to_string());
            }
        }
    }
    let config = &effective_config;

    if matches!(kind, None | Some(CredentialKind::ApiKey)) {
        removed_api_key = api_key::clear_api_key(config)
            .await
            .map_err(|e| e.to_string())?
            || cleared_source_api_key;
        if removed_api_key {
            crate::integrations::composio::invalidate_connected_integrations_cache();
            logs.push("api key cleared".to_string());
        }
        if !crate::security::credentials::session_support::has_backend_credential(config).await {
            crate::platform::llm_gate::set_signed_out(true);
        } else if removed_api_key {
            // Clearing the preferred API key exposes the surviving session.
            // Restore the session's process identity immediately.
            if let Some(profile) = load_app_session_profile(config).await? {
                if let Some(user_id) = profile.metadata.get("user_id") {
                    sentry_scope::bind(user_id);
                }
                identity::set_current_user(
                    profile
                        .metadata
                        .get("user_json")
                        .and_then(|raw| serde_json::from_str(raw).ok()),
                );
            }
            spawn_integrations_cache_warm(ctx, config);
        }
    }

    // A session-only clear may leave an API key behind. The session teardown
    // deliberately stops the gated services and closes the scheduler gate, so
    // restore the surviving key's runtime after that teardown has completed.
    if removed_session && api_key::has_api_key(config).await {
        start_credential_gated_services(ctx, config).await;
        crate::platform::llm_gate::set_signed_out(false);
        sentry_scope::clear();
        identity::clear_current_user();
        logs.push("credential-gated services restarted for api key".to_string());
    }

    if removed_session || removed_api_key {
        publish_credential_changed(ctx, "cleared");
    }
    Ok(Outcome::new(
        json!({
            "removed": removed_session || removed_api_key,
            "removedSession": removed_session,
            "removedApiKey": removed_api_key,
        }),
        logs,
    ))
}

/// Puts back an API key `clear_credential` took out of its source for a move
/// that then failed, where the process can read it now. Logged rather than
/// returned: the caller reports the error that stopped the move.
pub(crate) async fn restore_api_key(config: &Config, key: Option<&str>, reason: &str) {
    let Some(key) = key else {
        return;
    };
    match api_key::store_api_key(config, key).await {
        Ok(_) => tracing::warn!(
            domain = "credentials",
            operation = "clear_credential",
            reason,
            "{LOG_PREFIX} api key restored after a failed sign-out"
        ),
        Err(error) => tracing::error!(
            domain = "credentials",
            operation = "clear_credential",
            reason,
            %error,
            "{LOG_PREFIX} api key could not be restored after a failed sign-out; it must be entered again"
        ),
    }
}

/// The session teardown: gate closed first so no worker fires at a backend
/// about to be invalidated, then profile removal, socket / workflow-bridge
/// teardown, user-dir deactivation, service stop, rebind to the signed-out
/// workspace, and Sentry / identity clear. Callers hold
/// [`CREDENTIAL_MUTATION_LOCK`].
async fn clear_session_credential(
    ctx: &DispatchCtx,
    config: &Config,
) -> Result<Outcome<(bool, Config)>, String> {
    let mut logs = Vec::new();
    crate::platform::llm_gate::set_signed_out(true);
    #[cfg(feature = "web3")]
    if let Err(error) = crate::modules::web3_service::close_service(config).await {
        tracing::warn!(%error, "{LOG_PREFIX} failed to close Web3 service during sign-out");
        logs.push("Web3 service cleanup will retry on replacement or shutdown".into());
    }
    #[cfg(feature = "web3")]
    if let Err(error) = crate::modules::x402_service::close_service(config).await {
        tracing::warn!(%error, "{LOG_PREFIX} failed to close x402 service during sign-out");
        logs.push("x402 service cleanup will retry on replacement or shutdown".into());
    }
    #[cfg(feature = "web3")]
    if let Err(error) = crate::modules::wallet_service::close_native_wallet_service().await {
        tracing::warn!(%error, "{LOG_PREFIX} failed to close native wallet service during sign-out");
        logs.push("native wallet service cleanup will retry on replacement or shutdown".into());
    }
    identity::clear_current_user();
    // Local/CLI model authentication can outlive an OpenHuman account. The old
    // account's listeners and workspace-bound channel state cannot.
    #[cfg(feature = "channels")]
    crate::channels::session::invalidate_channel_session();

    let removed = AuthService::from_config(config)
        .remove_profile(APP_SESSION_PROVIDER, DEFAULT_AUTH_PROFILE_NAME)
        .await
        .map_err(|e| e.to_string())?;
    if removed {
        crate::integrations::composio::invalidate_connected_integrations_cache();
    }

    // The core process stays alive on sign-out. Tear down its authenticated
    // Socket.IO transport and the user-pinned workflow bridge so neither can
    // keep serving the signed-out account until a later reconnect.
    if let Some(manager) = crate::platform::socket::global_socket_manager() {
        if let Err(error) = manager.disconnect().await {
            tracing::warn!(%error, "{LOG_PREFIX} failed to disconnect backend socket on sign-out");
        }
    }

    deactivate_user_scope()?;
    stop_credential_gated_services(ctx, config).await;

    // Every process-global store must follow the now-active pre-login
    // workspace, or a signed-out caller keeps reading the previous account's
    // context until the process restarts.
    let signed_out_config = ctx
        .load_config()
        .await
        .map_err(|error| format!("failed to resolve signed-out workspace: {error}"))?;
    logs.extend(
        rebind_after_credential_change(ctx, &signed_out_config, "credential cleared").await?,
    );
    logs.push(format!(
        "process globals rebound to signed-out workspace {}",
        signed_out_config.workspace_dir.display()
    ));

    sentry_scope::clear();
    logs.push("session cleared".to_string());
    Ok(Outcome::new((removed, signed_out_config), logs))
}

/// Historical entry point: install a session (or local) credential from a
/// bare token. Same as [`set_credential`] with the kind classified by shape.
pub async fn store_session(
    ctx: &DispatchCtx,
    config: &Config,
    token: &str,
    user_id: Option<String>,
    user: Option<Value>,
) -> Result<Outcome<AuthStateResponse>, String> {
    set_credential(
        ctx,
        config,
        SetCredentialRequest {
            token: token.to_string(),
            kind: None,
            user_id,
            user,
            issuing_backend: None,
        },
    )
    .await
}

/// Historical entry point: sign the session out. Same as
/// [`clear_credential`] for the session kind.
pub async fn clear_session(ctx: &DispatchCtx, config: &Config) -> Result<Outcome<Value>, String> {
    clear_credential(ctx, config, Some(CredentialKind::Session)).await
}

/// A process-wide credential is a single-user concept: installing one
/// activates a user directory and rebinds process globals. A SaaS process
/// keeps one credential per profile instead (`profiles.set_credential`).
fn refuse_process_credential_in_saas(operation: &str) -> Result<(), String> {
    process_credential_refusal(crate::core::runtime::is_saas(), operation)
}

pub(crate) fn process_credential_refusal(saas: bool, operation: &str) -> Result<(), String> {
    if saas {
        tracing::warn!(
            domain = "credentials",
            operation,
            "{LOG_PREFIX} refused: process-wide credentials are not used in SaaS mode"
        );
        return Err(format!(
            "{operation} is not available in SaaS mode; the gateway installs each user's \
             credential through profiles.set_credential"
        ));
    }
    Ok(())
}

/// Tell credential-derived caches (the search module's managed routes) to
/// refresh. Carries only the kind, never the credential.
fn publish_credential_changed(ctx: &DispatchCtx, kind: &str) {
    tracing::debug!(kind, "{LOG_PREFIX} publishing CredentialChanged");
    crate::core::bus::BUS.publish(crate::core::events::DomainEvent::CredentialChanged {
        kind: kind.to_string(),
        tenant: ctx.event_tenant(),
    });
}

#[cfg(test)]
#[path = "credential_tests.rs"]
mod tests;
