//! Process-wide copy of the user's analytics setting, off until a config is published.
//!
//! A settings save always publishes and advances the revision. A config load
//! publishes only when no save completed after the load started, so a load that
//! read the file before an opt-out cannot switch telemetry back on.

use std::sync::{Mutex, MutexGuard, PoisonError};

struct Consent {
    revision: u64,
    granted: bool,
}

/// Held across a settings save and its `publish`, so saves publish in the
/// order their files were committed.
pub static SAVE_ORDER: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

static CONSENT: Mutex<Consent> = Mutex::new(Consent {
    revision: 0,
    granted: false,
});

fn consent() -> MutexGuard<'static, Consent> {
    CONSENT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Record the analytics setting a settings save just stored.
pub fn publish(enabled: bool) {
    let mut consent = consent();
    consent.revision += 1;
    consent.granted = enabled;
    log::debug!(
        "[analytics_consent] publish granted={enabled} revision={}",
        consent.revision
    );
}

/// The revision a config load captures before it reads the config file.
pub fn revision() -> u64 {
    consent().revision
}

/// Record the setting of a config whose load started at `revision`. Ignored
/// when a settings save published after the load started.
pub fn publish_loaded(enabled: bool, revision: u64) {
    let mut consent = consent();
    if consent.revision == revision {
        consent.granted = enabled;
        log::debug!("[analytics_consent] publish_loaded granted={enabled} revision={revision}");
    } else {
        log::debug!(
            "[analytics_consent] publish_loaded rejected load_revision={revision} current_revision={}",
            consent.revision
        );
    }
}

/// Whether telemetry may leave this process.
pub fn granted() -> bool {
    consent().granted
}

#[cfg(test)]
#[path = "analytics_consent_tests.rs"]
mod tests;
