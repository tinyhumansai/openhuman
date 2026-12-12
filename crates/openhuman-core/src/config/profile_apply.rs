//! Applies the profile a credential change selected to the process: in the
//! order the changes were made, and to the end even if the request that made
//! the change is dropped halfway.

use std::future::Future;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use crate::core::runtime::DispatchCtx;

/// Each credential change takes a ticket when it is made. Its profile is then
/// applied on a task of its own, one change at a time. A change whose request
/// was dropped is skipped when a later change has already been applied; a live
/// request holds the credential lock, so it cannot be overtaken.
#[derive(Default)]
pub(crate) struct ProfileApplier {
    issued: AtomicU64,
    /// The ticket of the last change applied successfully. Held while a change
    /// applies.
    applied: tokio::sync::Mutex<u64>,
}

impl ProfileApplier {
    /// The applier every credential change in this process goes through.
    pub(crate) fn global() -> &'static Arc<Self> {
        static GLOBAL: OnceLock<Arc<ProfileApplier>> = OnceLock::new();
        GLOBAL.get_or_init(Arc::default)
    }

    /// Apply a change made now with `apply`, under `ctx`. The work starts at
    /// once and finishes even if the returned future is dropped. `Ok(None)`
    /// means the change was dropped and a later one was applied first. A change
    /// that fails is not recorded as applied.
    pub(crate) fn apply<T: Send + 'static, E: Send + 'static>(
        self: &Arc<Self>,
        ctx: &DispatchCtx,
        apply: impl Future<Output = Result<T, E>> + Send + 'static,
    ) -> impl Future<Output = Result<Option<Result<T, E>>, String>> + Send + 'static {
        let ticket = self.issued.fetch_add(1, Ordering::SeqCst) + 1;
        let this = Arc::clone(self);
        let dropped = Arc::new(AtomicBool::new(false));
        let caller = Dropped(Arc::clone(&dropped));
        let task = ctx.spawn(async move {
            let mut applied = this.applied.lock().await;
            if *applied > ticket && dropped.load(Ordering::SeqCst) {
                tracing::debug!(
                    ticket,
                    "[credentials] a later profile change was applied first"
                );
                return None;
            }
            let applied_now = apply.await;
            if applied_now.is_ok() {
                *applied = (*applied).max(ticket);
            }
            Some(applied_now)
        });
        async move {
            let _caller = caller;
            task.await
                .map_err(|error| format!("the profile change did not finish: {error}"))
        }
    }
}

/// Marks a change's request as dropped when its future goes away.
struct Dropped(Arc<AtomicBool>);

impl Drop for Dropped {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

#[cfg(test)]
#[path = "profile_apply_tests.rs"]
mod tests;
