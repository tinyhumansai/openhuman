//! Process-wide copy of the user's analytics setting, off until a config is published.

use std::sync::atomic::{AtomicBool, Ordering};

static GRANTED: AtomicBool = AtomicBool::new(false);

/// Record the analytics setting of the config that was just loaded or saved.
pub fn publish(enabled: bool) {
    GRANTED.store(enabled, Ordering::SeqCst);
}

/// Whether telemetry may leave this process.
pub fn granted() -> bool {
    GRANTED.load(Ordering::SeqCst)
}

#[cfg(test)]
#[path = "analytics_consent_tests.rs"]
mod tests;
