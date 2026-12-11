//! One turn at a time per hosted profile.
//!
//! A profile's chat turns, relayed-message turns and scheduled cron runs all
//! work the same conversation state, memory and workspace, and the host cannot
//! order them from outside because the cron sweep runs inside OpenHuman. Each
//! of them therefore takes the profile's gate for the whole turn
//! ([`acquire`]): turns of one profile queue behind each other, turns of
//! different profiles never contend.
//!
//! A profile holds at most [`MAX_QUEUED_TURNS`] turns at the gate, the running
//! one included; a turn past that is refused with [`ProfileBusy`] instead of
//! waiting.
//!
//! Work with no profile (the desktop, single-user embedded agents) is not
//! gated.
//!
//! The gate is a process-wide table keyed by profile id; an entry lives for
//! the life of the process.

use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use tokio::sync::{Mutex as AsyncMutex, OwnedMutexGuard};

/// The most turns one profile may hold at its gate: the running turn plus the
/// ones waiting behind it.
pub const MAX_QUEUED_TURNS: usize = 8;

/// A turn refused because its profile already holds [`MAX_QUEUED_TURNS`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileBusy;

impl std::fmt::Display for ProfileBusy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("this profile has too many turns waiting; retry later")
    }
}

impl std::error::Error for ProfileBusy {}

#[derive(Default)]
struct Gate {
    lock: Arc<AsyncMutex<()>>,
    queued: AtomicUsize,
}

/// One place in a profile's queue, released on drop whether the turn ran or
/// gave up waiting.
struct Place(Arc<Gate>);

impl Drop for Place {
    fn drop(&mut self) {
        self.0.queued.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Held for the duration of one turn; dropping it lets the next one start.
pub struct TurnGuard {
    _lock: OwnedMutexGuard<()>,
    _place: Place,
}

fn gates() -> &'static Mutex<HashMap<String, Arc<Gate>>> {
    static GATES: OnceLock<Mutex<HashMap<String, Arc<Gate>>>> = OnceLock::new();
    GATES.get_or_init(Default::default)
}

/// Wait for `profile`'s turn gate, or refuse at once when the profile already
/// holds [`MAX_QUEUED_TURNS`] turns.
pub async fn acquire_profile(profile: &str) -> Result<TurnGuard, ProfileBusy> {
    let gate = {
        let mut gates = gates().lock().unwrap_or_else(|e| e.into_inner());
        Arc::clone(gates.entry(profile.to_owned()).or_default())
    };
    let queued = gate.queued.fetch_add(1, Ordering::AcqRel);
    let place = Place(Arc::clone(&gate));
    if queued >= MAX_QUEUED_TURNS {
        log::warn!(
            "[profiles][turn_gate] profile={profile} refused a turn: {queued} already queued"
        );
        return Err(ProfileBusy);
    }
    let lock = Arc::clone(&gate.lock).lock_owned().await;
    Ok(TurnGuard {
        _lock: lock,
        _place: place,
    })
}

/// Wait for the gate of the profile the calling task runs for, or return
/// `None` at once when it runs for no profile.
pub async fn acquire(
    ctx: &crate::core::runtime::DispatchCtx,
) -> Result<Option<TurnGuard>, ProfileBusy> {
    let Some(profile) = ctx.tenant().ok().and_then(|tenant| tenant.profile) else {
        return Ok(None);
    };
    acquire_profile(&profile).await.map(Some)
}

#[cfg(test)]
#[path = "turn_gate_tests.rs"]
mod tests;
