//! TinyChannels callback runtimes shared by the hosted relay turns of one
//! account.
//!
//! Each account (trusted tenant and provider) keeps one callback runtime while
//! any of its turns is open; every turn registers its own scoped callback on it
//! and is routed by turn id. A turn beyond the runtime's output capacity, or an
//! account beyond the relay's runtime budget, waits for a slot.

use std::collections::HashMap;
use std::sync::{Arc, Weak};

use tinybus::module::{ModuleClient, ModuleObjectClient};
use tokio::sync::{Mutex, OwnedSemaphorePermit, Semaphore};

use super::progressive::{RelayProgressiveTransport, RelayTurns};
use crate::modules::channel_runtime::ChannelRuntimeLease;

/// Runtimes the hosted relay may hold at once, leaving the rest of the
/// module's runtime capacity to configured providers and other replies.
const MAX_RUNTIMES: usize = 8;
/// Open hosted outputs one TinyChannels runtime accepts.
const MAX_TURNS_PER_RUNTIME: usize = 16;

type AccountRuntime = Arc<Mutex<Weak<SharedRuntime>>>;

/// The runtime budget and the per-account shared runtimes of one host.
pub(crate) struct HostedRuntimes {
    budget: Arc<Semaphore>,
    accounts: std::sync::Mutex<HashMap<String, AccountRuntime>>,
}

impl Default for HostedRuntimes {
    fn default() -> Self {
        Self {
            budget: Arc::new(Semaphore::new(MAX_RUNTIMES)),
            accounts: Default::default(),
        }
    }
}

struct SharedRuntime {
    lease: ChannelRuntimeLease,
    turns: RelayTurns,
    turn_slots: Arc<Semaphore>,
}

/// One hosted turn's registration on its account's shared runtime. Dropping
/// it unregisters the turn and frees its output slot.
pub(crate) struct HostedTurn {
    runtime: Arc<SharedRuntime>,
    turn_id: String,
    _slot: OwnedSemaphorePermit,
}

impl HostedTurn {
    pub(crate) fn object(&self) -> &ModuleObjectClient {
        self.runtime.lease.object()
    }
}

impl Drop for HostedTurn {
    fn drop(&mut self) {
        self.runtime.turns.remove(&self.turn_id);
    }
}

impl HostedRuntimes {
    /// Register `transport` on the shared runtime of `account`, waiting while
    /// the runtime or the relay's runtime budget is saturated.
    pub(crate) async fn acquire(
        &self,
        client: ModuleClient,
        account: &str,
        transport: RelayProgressiveTransport,
    ) -> anyhow::Result<HostedTurn> {
        let runtime = self.shared_runtime(client, account).await?;
        let slot = Arc::clone(&runtime.turn_slots).acquire_owned().await?;
        let turn_id = transport.turn_id().to_owned();
        runtime.turns.insert(transport)?;
        tracing::debug!("[channels::relay] hosted turn registered on shared runtime");
        Ok(HostedTurn {
            runtime,
            turn_id,
            _slot: slot,
        })
    }

    async fn shared_runtime(
        &self,
        client: ModuleClient,
        account: &str,
    ) -> anyhow::Result<Arc<SharedRuntime>> {
        let cell = {
            let mut accounts = self.accounts.lock().unwrap_or_else(|e| e.into_inner());
            accounts.retain(|_, cell| {
                Arc::strong_count(cell) > 1
                    || cell
                        .try_lock()
                        .is_ok_and(|runtime| runtime.strong_count() > 0)
            });
            Arc::clone(accounts.entry(account.to_owned()).or_default())
        };
        let mut current = cell.lock().await;
        if let Some(runtime) = current.upgrade() {
            return Ok(runtime);
        }
        let budget = Arc::clone(&self.budget).acquire_owned().await?;
        let turns = RelayTurns::default();
        let lease =
            ChannelRuntimeLease::open_with_budget(client, turns.clone(), Some(budget)).await?;
        tracing::debug!("[channels::relay] shared hosted runtime opened");
        let runtime = Arc::new(SharedRuntime {
            lease,
            turns,
            turn_slots: Arc::new(Semaphore::new(MAX_TURNS_PER_RUNTIME)),
        });
        *current = Arc::downgrade(&runtime);
        Ok(runtime)
    }
}
