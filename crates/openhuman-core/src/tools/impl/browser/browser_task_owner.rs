//! Which conversation started each browser task. A task id is only a handle:
//! continuing or cancelling a task also needs the starting conversation's key.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::Instant;
use tinycomputer_bus::agent::TaskId;

pub(super) const MAX_OWNED_TASKS: usize = 256;

type Owners = HashMap<String, (String, Instant)>;

static OWNERS: OnceLock<Mutex<Owners>> = OnceLock::new();

fn owners() -> MutexGuard<'static, Owners> {
    OWNERS
        .get_or_init(Default::default)
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Records `owner` for `id`, dropping the oldest record when full. A dropped
/// id is refused to everyone.
fn insert_bounded(owners: &mut Owners, id: &TaskId, owner: &str, now: Instant) {
    if !owners.contains_key(&id.0) && owners.len() >= MAX_OWNED_TASKS {
        let oldest = owners
            .iter()
            .min_by_key(|(_, (_, at))| *at)
            .map(|(key, _)| key.clone());
        if let Some(oldest) = oldest {
            owners.remove(&oldest);
        }
    }
    owners.insert(id.0.clone(), (owner.to_owned(), now));
}

pub(super) fn claim(id: &TaskId, owner: &str) {
    insert_bounded(&mut owners(), id, owner, Instant::now());
}

pub(super) fn owns(id: &TaskId, owner: &str) -> bool {
    owners().get(&id.0).is_some_and(|(held, _)| held == owner)
}

pub(super) fn release(id: &TaskId) {
    owners().remove(&id.0);
}

#[cfg(test)]
#[path = "browser_task_owner_tests.rs"]
mod tests;
