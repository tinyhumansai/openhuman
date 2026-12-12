//! The per-user directory and the process globals that follow it.
//!
//! A credential names a user; the core keeps that user's state under
//! `~/.openhuman/users/<id>/` and points every process-global store
//! (config, core context / memory binding, conversation persistence, cron
//! seeds) at it. These helpers move those pointers when a credential is
//! installed or removed. They know nothing about *how* the credential was
//! obtained — that is the host's business.

use crate::config::schema::profile_layout::users_dir;
use crate::config::{
    checked_user_openhuman_dir, default_root_openhuman_dir, pre_login_user_dir,
    read_active_user_id, write_active_user_id, Config,
};
use crate::core::runtime::DispatchCtx;
use crate::threads::store as conversations;

use crate::credentials::ops::gated_services::is_embedder_host;

const LOG_PREFIX: &str = "[credentials][user-scope]";

/// Whether this process may touch the operator's global
/// `~/.openhuman/active_user.toml` / `users/` tree. An embedder host (the
/// library `Harness`) keeps session state under its own `config_path` scope
/// and must never change which user the operator's real install believes is
/// active purely by virtue of running a library call.
pub(crate) fn operator_user_activation_allowed() -> bool {
    if is_embedder_host() {
        return false;
    }
    let Some(workspace) = std::env::var_os("OPENHUMAN_WORKSPACE").filter(|value| !value.is_empty())
    else {
        return true;
    };
    let Ok(root) = default_root_openhuman_dir() else {
        return false;
    };
    let workspace = std::path::PathBuf::from(workspace);
    let workspace = workspace.canonicalize().unwrap_or(workspace);
    let root = root.canonicalize().unwrap_or(root);
    // An explicit scratch workspace must never switch the operator's real
    // ~/.openhuman active user. Its credential still lives at its own config_path.
    workspace.starts_with(root)
}

#[cfg(test)]
#[path = "user_scope_tests.rs"]
mod tests;

/// What [`activate_user_scope`] changed, so a sign-in that fails before its
/// credential is committed can put it back.
pub(crate) struct UserScopeActivation {
    pub(crate) logs: Vec<String>,
    /// `None` when this host may not touch the operator's active user.
    root_dir: Option<std::path::PathBuf>,
    previous_active: Option<String>,
    /// The user directory, when this activation created it.
    created_dir: Option<std::path::PathBuf>,
}

/// Activate `~/.openhuman/users/<user_id>/` as the current user directory.
///
/// Nothing here is irreversible: the pre-login purge waits for
/// [`complete_user_scope_activation`], after the credential is committed, and
/// [`roll_back_user_scope_activation`] restores the previous active user.
pub(crate) fn activate_user_scope(
    _ctx: &DispatchCtx,
    user_id: &str,
) -> Result<UserScopeActivation, String> {
    let mut activation = UserScopeActivation {
        logs: Vec::new(),
        root_dir: None,
        previous_active: None,
        created_dir: None,
    };
    if !operator_user_activation_allowed() {
        log::debug!("{LOG_PREFIX} embedder host; skipping global user activation for {user_id}");
        return Ok(activation);
    }
    let root_dir = default_root_openhuman_dir().map_err(|error| error.to_string())?;
    let user_dir =
        checked_user_openhuman_dir(&root_dir, user_id).map_err(|error| error.to_string())?;
    // Snapshot before overwriting `active_user.toml` so first activation can be
    // told apart from an in-place account switch.
    activation.previous_active = read_active_user_id(&root_dir);
    std::fs::create_dir_all(users_dir(&root_dir)).map_err(|error| error.to_string())?;
    match std::fs::create_dir(&user_dir) {
        Ok(()) => activation.created_dir = Some(user_dir.clone()),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error.to_string()),
    }
    activation.root_dir = Some(root_dir.clone());
    if let Err(error) = write_active_user_id(&root_dir, user_id) {
        let _ = roll_back_user_scope_activation(activation);
        return Err(error.to_string());
    }
    activation
        .logs
        .push(format!("user directory activated for {user_id}"));
    tracing::info!(user_id = %user_id, user_dir = %user_dir.display(), "{LOG_PREFIX} user-scoped directory activated");
    Ok(activation)
}

/// Finish an activation whose credential is committed. On the very first
/// activation (no previous `active_user.toml`) the anonymous pre-login
/// conversation store is purged so a fresh account never inherits demo or
/// scratch threads from the pre-login bucket (#1157).
pub(crate) async fn complete_user_scope_activation(
    ctx: &DispatchCtx,
    activation: &UserScopeActivation,
) -> Vec<String> {
    let Some(root_dir) = activation.root_dir.as_deref() else {
        return Vec::new();
    };
    if activation.previous_active.is_some() {
        return Vec::new();
    }
    purge_pre_login_threads(ctx, root_dir).await
}

/// The pre-login profile's layout under `root_dir`, detected without creating
/// anything.
fn pre_login_layout(root_dir: &std::path::Path) -> crate::config::schema::ProfileLayout {
    let pre_dir = pre_login_user_dir(root_dir);
    crate::config::schema::ProfileLayout::with_version(
        pre_dir.clone(),
        crate::config::schema::profile_layout::LayoutVersion::detect(&pre_dir),
    )
}

/// Whether `workspace_dir` is the operator's pre-login workspace.
pub(crate) fn is_pre_login_workspace(workspace_dir: &std::path::Path) -> bool {
    operator_user_activation_allowed()
        && default_root_openhuman_dir()
            .is_ok_and(|root| pre_login_layout(&root).workspace_dir == workspace_dir)
}

/// Purges the pre-login conversations and drains the memory deletions queued for them.
pub(crate) async fn purge_pre_login_threads(
    ctx: &DispatchCtx,
    root_dir: &std::path::Path,
) -> Vec<String> {
    let mut logs = Vec::new();
    let layout = pre_login_layout(root_dir);
    let pre_ws = layout.workspace_dir.clone();
    let pinned = crate::storage::config::default_store_exists(&pre_ws);
    let shared = conversations::on_shared_backend(&pre_ws);
    if !pinned && !shared {
        tracing::debug!("{LOG_PREFIX} no pre-login conversation store to purge");
        return logs;
    }
    let config = match Config::load_from_config_path(&layout.config_path, &pre_ws).await {
        Ok(config) => Some(config),
        Err(error) => {
            tracing::debug!(
                error = %error,
                "{LOG_PREFIX} pre-login config unavailable; its memory deletions stay queued"
            );
            None
        }
    };
    if pinned {
        let purged = conversations::purge_workspace_default_threads(ctx, pre_ws.clone());
        record_purge(&mut logs, &pre_ws, "default", purged);
        if let (Some(config), Ok(backend)) =
            (&config, crate::storage::local::workspace_default(&pre_ws))
        {
            let settled = crate::memory::deletion::drain_workspace_on(config, Some(backend)).await;
            tracing::info!(
                settled,
                "{LOG_PREFIX} drained pre-login deletions (default store)"
            );
        }
    }
    if shared {
        let purged = conversations::purge_threads(ctx, pre_ws.clone());
        record_purge(&mut logs, &pre_ws, "shared", purged);
        if let Some(config) = &config {
            let settled = crate::memory::deletion::drain_workspace_on(config, None).await;
            tracing::info!(
                settled,
                "{LOG_PREFIX} drained pre-login deletions (shared backend)"
            );
        }
    }
    logs
}

fn record_purge(
    logs: &mut Vec<String>,
    pre_ws: &std::path::Path,
    store: &str,
    purged: Result<conversations::ConversationPurgeStats, String>,
) {
    match purged {
        Ok(stats) => {
            tracing::info!(
                pre_login_workspace = %pre_ws.display(),
                store,
                threads = stats.thread_count,
                messages = stats.message_count,
                "{LOG_PREFIX} purged pre-login conversation threads after first activation"
            );
            logs.push(format!(
                "purged pre-login conversation history (threads={}, messages={})",
                stats.thread_count, stats.message_count
            ));
        }
        Err(e) => tracing::debug!(
            error = %e,
            pre_login_workspace = %pre_ws.display(),
            store,
            "{LOG_PREFIX} pre-login conversation purge skipped (non-fatal)"
        ),
    }
}

/// Undo an activation whose sign-in failed: the previous user is active again
/// (or none, as before), and a user directory this activation created is
/// removed with whatever the failed sign-in wrote into it.
pub(crate) fn roll_back_user_scope_activation(
    activation: UserScopeActivation,
) -> Result<(), String> {
    let Some(root_dir) = activation.root_dir else {
        return Ok(());
    };
    match &activation.previous_active {
        Some(previous) => write_active_user_id(&root_dir, previous),
        None => crate::config::clear_active_user(&root_dir),
    }
    .map_err(|error| error.to_string())?;
    if let Some(created) = activation.created_dir {
        match std::fs::remove_dir_all(&created) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    tracing::info!("{LOG_PREFIX} user-scoped directory activation rolled back");
    Ok(())
}

/// Clear `active_user.toml` so subsequent config loads fall back to the
/// default (unauthenticated) openhuman directory.
pub(crate) fn deactivate_user_scope() -> Result<(), String> {
    if !operator_user_activation_allowed() {
        return Ok(());
    }
    let root_dir = default_root_openhuman_dir().map_err(|error| error.to_string())?;
    crate::config::clear_active_user(&root_dir).map_err(|error| error.to_string())
}

/// The config that reflects the current `active_user.toml` — reloaded after an
/// activation so credentials, keys and workspaces land in the user-scoped
/// location — or `fallback` when the reload fails.
pub(crate) async fn reload_config_or(
    ctx: &DispatchCtx,
    _fallback: &Config,
) -> Result<Config, String> {
    ctx.load_config().await.map_err(|error| error.to_string())
}

/// Point every process-global store at `config`'s workspace after a
/// credential change: cron seeds (including memory's cron jobs), the core
/// context, the security policy, the approval gate, conversation persistence,
/// the process-global cost tracker and the workspace hooks. Returns log lines
/// for the RPC outcome.
pub(crate) async fn rebind_after_credential_change(
    ctx: &DispatchCtx,
    config: &Config,
    _reason: &str,
) -> Result<Vec<String>, String> {
    // On a task of its own and in order with every other credential change, so a
    // dropped request still finishes it and an older change never lands last.
    let (task_ctx, profile) = (ctx.clone(), config.clone());
    crate::config::profile_apply::ProfileApplier::global()
        .apply(ctx, async move { apply_profile(&task_ctx, &profile).await })
        .await?
        .unwrap_or_else(|| {
            Ok(vec![
                "a later credential change was applied instead".to_owned()
            ])
        })
}

async fn apply_profile(ctx: &DispatchCtx, config: &Config) -> Result<Vec<String>, String> {
    let mut logs = Vec::new();
    // Storage first: the default backend belongs to the workspace, and every
    // store below reaches it through the installed slot, so a different user's
    // workspace must have its own backend installed before any of them runs.
    // A failed reopen is an error, never a quiet continue on the previous
    // user's backend.
    if let Some(rebound) =
        crate::storage::rebind::rebind(config).map_err(|error| format!("{error:#}"))?
    {
        logs.push(format!(
            "storage moved from {} to {}",
            rebound.from, rebound.to
        ));
    }
    // Housekeeping, as at boot: a TinyFlows that cannot load must not undo a
    // sign-in whose credential is already stored.
    if let Err(error) = crate::cron::seed::prune_retired_jobs(config) {
        log::warn!("[cron] failed to prune retired jobs after a credential change: {error}");
        logs.push(format!("retired cron jobs not pruned: {error}"));
    }
    crate::core::runtime::context::CoreContext::rebind_default_workspace_with_config(
        &config.workspace_dir,
        Some(&config.config_path),
    )
    .map_err(|error| error.to_string())?;
    // The process policy follows the profile too: its Privacy Mode and
    // autonomy settings, not the ones the previous profile booted with. It is
    // installed right after the gate's rebind, on the same blocking thread, so
    // a dropped request cannot leave the previous profile's policy in place.
    let install_policy = |config: &Config| {
        crate::security::live_policy::install_from_config(config);
    };
    match crate::security::approval::ApprovalGate::try_global() {
        Some(gate) => {
            gate.rebind_off_the_caller_runtime(config.clone(), install_policy)
                .await
                .map_err(|error| error.to_string())?;
            logs.push("approval gate bound to active workspace".to_string());
        }
        None => install_policy(config),
    }
    logs.push("security policy loaded from the active profile".to_string());
    if let Err(error) = crate::cron::system_jobs::ensure_memory_jobs(config) {
        logs.push(format!("memory cron jobs not seeded: {error}"));
    }
    logs.push(format!(
        "core context bound to workspace {}",
        config.workspace_dir.display()
    ));
    conversations::register_conversation_persistence_subscriber(config.workspace_dir.clone());
    logs.push("conversation persistence bound to active workspace".to_string());
    crate::platform::cost::rebind_global(config.cost.clone(), &config.workspace_dir);
    logs.push("cost tracker bound to active workspace".to_string());
    crate::hooks::init(ctx, config).await;
    logs.push("hooks loaded from the active profile".to_string());
    Ok(logs)
}
