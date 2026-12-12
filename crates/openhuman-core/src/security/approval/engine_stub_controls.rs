//! The knobs a test turns on the [`StubEngine`].

use super::*;

impl StubEngine {
    /// Make every later `check` fail, as a module that cannot answer does.
    pub(crate) fn refuse_checks(&self, refuse: bool) {
        self.refuse.store(refuse, Ordering::SeqCst);
    }

    /// Make every later `check` ask for a person, whatever the posture says.
    pub(crate) fn always_pending(&self, pending: bool) {
        self.always_pending.store(pending, Ordering::SeqCst);
    }

    /// Make every later `reserve` fail.
    /// Hold every `check` after its prompt is delivered until the caller drops it.
    pub(crate) fn hold_after_delivery(&self, hold: bool) {
        self.hold_after_delivery.store(hold, Ordering::SeqCst);
    }

    /// Hold every `decide` until the caller drops it.
    pub(crate) fn hold_decides(&self, hold: bool) {
        self.hold_decides.store(hold, Ordering::SeqCst);
    }

    /// Make every later `decide` and `cancel` wait until `signal` is notified.
    pub(crate) fn decide_waits_for(&self, signal: Arc<tokio::sync::Notify>) {
        *self
            .decide_waits_for
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(signal);
    }

    pub(crate) fn fail_reserve(&self, fail: bool) {
        self.fail_reserve.store(fail, Ordering::SeqCst);
    }

    /// Make every terminal audit write fail.
    pub(crate) fn fail_record_execution(&self, fail: bool) {
        self.fail_record_execution.store(fail, Ordering::SeqCst);
    }
}
