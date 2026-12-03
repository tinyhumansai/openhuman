//! Process-global, hot-swappable [`SecurityPolicy`].
//!
//! `SecurityPolicy` is otherwise built once per agent session (see
//! `channels::runtime::startup`) and shared immutably to every tool. That makes
//! a runtime change to the `[autonomy]` block (via `config.update_autonomy_settings`)
//! invisible until a fresh session starts. This module holds the *current*
//! policy in a process-global cell so that:
//!
//! - new sessions always [`install`] (and therefore read) the latest policy, and
//! - [`reload_from`] swaps the shared policy the moment the config is saved, so
//!   [`current`] reflects the new access mode immediately.
//!
//! A future change can have tools read [`current`] per-call for true mid-turn
//! hot-swap; today the swap is observed at the next session boundary, which
//! matches how permission-mode changes are conventionally applied between turns.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock, RwLock};

use super::SecurityPolicy;
use crate::config::PrivacyMode;

struct LiveState {
    policy: RwLock<Arc<SecurityPolicy>>,
    workspace_dir: RwLock<PathBuf>,
    action_dir: RwLock<PathBuf>,
    /// Stored Privacy Mode so an autonomy-only [`reload_from`] preserves the
    /// active mode (autonomy config carries no privacy field) and a later
    /// [`reload_privacy`] can swap it without rebuilding from a full `Config`.
    privacy_mode: RwLock<PrivacyMode>,
    generation: AtomicU64,
}

static STATE: OnceLock<LiveState> = OnceLock::new();

/// Install `policy` as the process-global live policy and remember
/// `workspace_dir` so later reloads rebuild against the same workspace.
/// Idempotent: later calls overwrite the stored policy (e.g. a new session
/// starting with a freshly loaded config). Returns the same `Arc` for chaining.
pub fn install(
    policy: Arc<SecurityPolicy>,
    workspace_dir: PathBuf,
    action_dir: PathBuf,
) -> Arc<SecurityPolicy> {
    let state = STATE.get_or_init(|| LiveState {
        policy: RwLock::new(Arc::clone(&policy)),
        workspace_dir: RwLock::new(workspace_dir.clone()),
        action_dir: RwLock::new(action_dir.clone()),
        privacy_mode: RwLock::new(policy.privacy_mode),
        generation: AtomicU64::new(0),
    });
    let Ok(mut policy_guard) = state.policy.write() else {
        return policy;
    };
    *policy_guard = Arc::clone(&policy);
    if let Ok(mut guard) = state.workspace_dir.write() {
        *guard = workspace_dir;
    }
    if let Ok(mut guard) = state.action_dir.write() {
        *guard = action_dir;
    }
    // Seed the stored privacy mode from the installed policy so later
    // autonomy-only reloads preserve it. `get_or_init` only runs the closure on
    // first install, so re-seed here on every install too.
    if let Ok(mut guard) = state.privacy_mode.write() {
        *guard = policy.privacy_mode;
    }
    log::debug!(
        "[privacy][live_policy] installed policy with privacy_mode={:?}",
        policy.privacy_mode
    );
    policy
}

/// Build the policy `config` describes (its autonomy, workspace, action
/// directory and Privacy Mode) and [`install`] it. Boot calls this, and so does
/// every change of the signed-in user, so the process never answers one user's
/// calls with another profile's policy.
pub fn install_from_config(config: &crate::config::Config) -> Arc<SecurityPolicy> {
    let policy = SecurityPolicy::from_config(
        &config.autonomy,
        &config.workspace_dir,
        &config.action_dir,
    )
    .with_privacy_mode(config.privacy.mode);
    install(
        Arc::new(policy),
        config.workspace_dir.clone(),
        config.action_dir.clone(),
    )
}

#[cfg(any(test, feature = "test-keyring-consent"))]
thread_local! {
    /// Test-only, **thread-scoped** [`PrivacyMode`] override. When set it wins
    /// over the process-global policy in [`current_privacy_mode`].
    ///
    /// The egress-enforcement gate (privacy epic S7, #4441) reads
    /// [`current_privacy_mode`] on every integration / network / composio /
    /// embedding call. The process-global live policy is shared across the whole
    /// test binary, so a test that installed `LocalOnly` into it would flake any
    /// *other* parallel test whose tool happens to read the mode during that
    /// window. This thread-local lets a single test exercise the gate under a
    /// specific mode WITHOUT mutating the shared global — `#[tokio::test]` runs on
    /// a current-thread runtime, so the tool's inline read observes the override
    /// on the same thread while sibling tests on their own threads are unaffected.
    static TEST_PRIVACY_MODE: std::cell::Cell<Option<PrivacyMode>> =
        const { std::cell::Cell::new(None) };
}

#[cfg(test)]
thread_local! {
    /// Test-only, thread-scoped live-policy override. Approval-gate tests run
    /// in parallel on separate `#[tokio::test]` current-thread runtimes, so a
    /// process-global override can otherwise make an unrelated test observe a
    /// transient `auto_approve_all` value and skip the park it is waiting for.
    static TEST_POLICY_OVERRIDE: std::cell::RefCell<Option<Arc<SecurityPolicy>>> =
        const { std::cell::RefCell::new(None) };
}

/// RAII guard that restores the previous thread-local privacy override on drop.
#[cfg(any(test, feature = "test-keyring-consent"))]
#[must_use = "the override lasts only while the guard is alive"]
pub struct TestPrivacyGuard(Option<PrivacyMode>);

#[cfg(any(test, feature = "test-keyring-consent"))]
impl Drop for TestPrivacyGuard {
    fn drop(&mut self) {
        TEST_PRIVACY_MODE.with(|c| c.set(self.0));
    }
}

/// Override [`current_privacy_mode`] for the current thread until the returned
/// guard drops. Test-only; needs no `TEST_ENV_LOCK` because it never touches the
/// process-global policy.
///
/// Also test support for downstream crates (the hosted embedder's egress guard
/// tests), so they can drive a restrictive mode deterministically whether or not
/// TinySecurity is staged. Not built into the product (`test-keyring-consent` is
/// a test-only feature).
#[cfg(any(test, feature = "test-keyring-consent"))]
pub fn test_privacy_scope(mode: PrivacyMode) -> TestPrivacyGuard {
    let prev = TEST_PRIVACY_MODE.with(|c| c.replace(Some(mode)));
    TestPrivacyGuard(prev)
}

/// RAII guard returned by [`install_scoped`]. Restores the calling test
/// thread's prior policy override on drop, including on panic/unwind.
#[cfg(test)]
pub(crate) struct TestPolicyGuard {
    prev_policy: Option<Arc<SecurityPolicy>>,
}

#[cfg(test)]
impl Drop for TestPolicyGuard {
    fn drop(&mut self) {
        TEST_POLICY_OVERRIDE.with(|current| {
            current.replace(self.prev_policy.take());
        });
    }
}

/// Override [`current`] for the calling test thread for the duration of the
/// returned guard. This deliberately does not mutate process-global state:
/// sibling tests that call [`current`] must never observe the scoped policy.
/// The path arguments mirror [`install`] so tests can use the same call shape;
/// paths are already carried by `policy` and do not need separate storage for
/// this read-only override.
#[cfg(test)]
pub(crate) fn install_scoped(
    policy: Arc<SecurityPolicy>,
    _workspace_dir: PathBuf,
    _action_dir: PathBuf,
) -> TestPolicyGuard {
    let prev_policy = TEST_POLICY_OVERRIDE.with(|current| current.replace(Some(policy)));
    TestPolicyGuard { prev_policy }
}

/// The current live Privacy Mode, if a policy has been [`install`]ed. Falls back
/// to [`PrivacyMode::Standard`] when no policy is installed (e.g. a CLI
/// invocation that never started a session runtime) — i.e. no egress
/// restriction by default.
pub fn current_privacy_mode() -> PrivacyMode {
    // Test-only per-thread override (see `TEST_PRIVACY_MODE`) wins so a test can
    // drive the egress gate without mutating the shared process-global policy.
    #[cfg(any(test, feature = "test-keyring-consent"))]
    if let Some(mode) = TEST_PRIVACY_MODE.with(|c| c.get()) {
        return mode;
    }
    current().map(|p| p.privacy_mode).unwrap_or_default()
}

/// The current live policy, if one has been [`install`]ed this process.
pub fn current() -> Option<Arc<SecurityPolicy>> {
    #[cfg(test)]
    if let Some(policy) = TEST_POLICY_OVERRIDE.with(|current| current.borrow().clone()) {
        return Some(policy);
    }

    STATE
        .get()
        .and_then(|s| s.policy.read().ok().map(|g| Arc::clone(&g)))
}

/// The policy a call should be answered against: `ctx`'s agent's own policy
/// when it carries one, else the process-global [`current`] policy.
pub fn effective_in(ctx: &crate::core::runtime::DispatchCtx) -> Option<Arc<SecurityPolicy>> {
    if let Some(policy) = ctx.agent_policy() {
        return Some(policy);
    }
    if let Some(agent) = crate::core::runtime::agent_scope::current_agent_id() {
        tracing::trace!(
            agent_id = %agent,
            "[security:live_policy] agent context carries no policy; using the process policy"
        );
    }
    current()
}

/// Reload counter — incremented on every [`reload_from`]. Observability/tests.
pub fn generation() -> u64 {
    STATE
        .get()
        .map_or(0, |s| s.generation.load(Ordering::Relaxed))
}

/// Rebuild the policy from `autonomy_config` against the stored workspace dir
/// and swap it in, bumping the generation counter. No-op if nothing has been
/// installed yet (e.g. a CLI invocation that never started a session runtime).
/// A test thread holding an `install_scoped` policy owns its policy, so its
/// reloads never reach the process-global one that sibling tests read.
pub fn reload_from(autonomy_config: &crate::config::AutonomyConfig) {
    #[cfg(test)]
    if TEST_POLICY_OVERRIDE.with(|current| current.borrow().is_some()) {
        tracing::trace!("[security:live_policy] reload skipped for scoped test policy");
        return;
    }
    let Some(state) = STATE.get() else {
        return;
    };
    // Serialize the read/modify/write with privacy and action-directory swaps.
    // Holding this guard while reading the stored fields prevents a concurrent
    // setter from being overwritten by a stale policy clone.
    let Ok(mut policy_guard) = state.policy.write() else {
        tracing::warn!("[security:live_policy] policy write lock poisoned; reload skipped");
        return;
    };
    let workspace = state
        .workspace_dir
        .read()
        .map(|g| g.clone())
        .unwrap_or_default();
    let action = state
        .action_dir
        .read()
        .map(|g| g.clone())
        .unwrap_or_default();
    // `from_config` builds with the `Standard` default; re-apply the stored
    // privacy mode so an autonomy-only change does not silently reset egress
    // posture (autonomy config carries no privacy field).
    let stored_privacy = state.privacy_mode.read().map(|g| *g).unwrap_or_default();
    let rebuilt = Arc::new(
        SecurityPolicy::from_config(autonomy_config, &workspace, &action)
            .with_privacy_mode(stored_privacy),
    );
    *policy_guard = rebuilt;
    drop(policy_guard);
    let gen = state.generation.fetch_add(1, Ordering::Relaxed) + 1;
    tracing::info!(
        generation = gen,
        privacy_mode = ?stored_privacy,
        "[security:live_policy] SecurityPolicy reloaded after autonomy config change"
    );
}

/// Swap the active Privacy Mode on the process-global live policy and rebuild
/// the current policy around it, bumping the generation counter. Called by
/// `config.set_privacy_mode` (#4435) so a Settings-driven mode change takes
/// effect for the inference chokepoint immediately, without a core restart.
///
/// Clones the in-flight policy and swaps only `privacy_mode`, preserving every
/// other access setting (mirrors [`set_action_dir`]). Also updates the stored
/// mode so a subsequent [`reload_from`] keeps it. Returns the new generation, or
/// `Err` if no policy is installed yet (typically a CLI-only invocation).
pub fn reload_privacy(new_mode: PrivacyMode) -> Result<u64, String> {
    let Some(state) = STATE.get() else {
        return Err(
            "[security:live_policy] no policy installed yet — cannot update privacy_mode".into(),
        );
    };
    let mut policy_guard = state
        .policy
        .write()
        .map_err(|e| format!("[security:live_policy] policy write lock poisoned: {e}"))?;
    let mut privacy_guard = state
        .privacy_mode
        .write()
        .map_err(|e| format!("[security:live_policy] privacy_mode lock poisoned: {e}"))?;
    *privacy_guard = new_mode;
    *policy_guard = Arc::new((**policy_guard).clone().with_privacy_mode(new_mode));
    drop(privacy_guard);
    drop(policy_guard);
    let gen = state.generation.fetch_add(1, Ordering::Relaxed) + 1;
    tracing::info!(
        generation = gen,
        privacy_mode = ?new_mode,
        "[security:live_policy] SecurityPolicy reloaded after privacy mode change"
    );
    Ok(gen)
}

/// Swap the agent action sandbox root on the process-global live policy.
///
/// Updates the stored `action_dir` (so a subsequent [`reload_from`] keeps the
/// new root) and rebuilds the current policy with `new` as its `action_dir`,
/// bumping the generation counter. Unlike [`reload_from`], this does not need
/// the `[autonomy]` block: it clones the in-flight policy and swaps only the
/// action root, preserving every other access setting. No-op if nothing has
/// been [`install`]ed yet.
///
/// Used by `config::update_agent_paths` so a UI-set action directory takes
/// effect for new sessions immediately, without a core restart.
pub fn set_action_dir(new: PathBuf) {
    let Some(state) = STATE.get() else {
        tracing::debug!(
            "[security:live_policy] set_action_dir called before install; no live policy to swap"
        );
        return;
    };

    let Ok(mut policy_guard) = state.policy.write() else {
        if let Ok(mut action_guard) = state.action_dir.write() {
            *action_guard = new.clone();
        }
        {
            tracing::warn!(
                action_dir = %new.display(),
                "[security:live_policy] set_action_dir: policy lock poisoned; \
                 action_dir stored but live policy not swapped — next reload_from will reconcile"
            );
        }
        return;
    };
    if let Ok(mut action_guard) = state.action_dir.write() {
        *action_guard = new.clone();
    }
    let mut next = (**policy_guard).clone();
    next.action_dir = new.clone();
    *policy_guard = Arc::new(next);
    drop(policy_guard);
    let generation = state.generation.fetch_add(1, Ordering::Relaxed) + 1;
    tracing::info!(
        generation,
        action_dir = %new.display(),
        "[security:live_policy] SecurityPolicy action_dir swapped after agent-paths change"
    );
}

#[cfg(test)]
#[path = "live_policy_tests.rs"]
mod tests;
