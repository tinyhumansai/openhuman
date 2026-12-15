//! The process's storage backend on the `tinystoragedrivers` ports.
//!
//! One URL picks where all durable state lives: `OPENHUMAN_STORAGE_URL`, else
//! `[storage] url` in `config.toml` ([`crate::config::StorageConfig`]), else
//! the default, `sqlite:<workspace>/storage` ([`config::default_url`]). There
//! is no second layout: the per-domain `.db` files, JSONL transcripts and JSON
//! stores older installs wrote are imported once, read-only, by [`import`].
//!
//! The host opens the URL once at startup ([`open`]) and installs it
//! ([`install_for_url`]); domains reach it through [`installed`] and bind
//! their records to an agent with [`scope_for_agent`]. The session store is
//! TinyAgents' `DriverSessionStores` over this backend, so transcripts, turn
//! states, records, the run ledger and journals live in it, one scope per
//! agent. The default follows the workspace, so a different workspace is a
//! different database: [`rebind`] re-resolves and reinstalls it when the
//! desktop switches user.
//!
//! With nothing installed (a unit test, an embedder that skipped the host
//! boot) a domain falls back to the same default for its own workspace,
//! opened lazily ([`local`]); a SaaS process never does and refuses instead.
//!
//! Drivers are Cargo features of this crate: `storage-sqlite`,
//! `storage-mongodb`, `storage-file` (memory is always available). A URL for a
//! driver the build does not carry fails at [`open`] naming the feature, so a
//! misconfigured deployment stops at boot instead of at its first write.

pub mod agents;
pub mod blob_sweep;
pub mod boot;
mod claim_bound;
pub mod config;
pub mod documents;
pub mod fence;
pub mod fenced_backend;
mod fenced_ports;
pub mod import;
pub mod import_state;
mod inspection;
pub mod journal_maintenance;
pub mod layout;
pub mod lease;
mod lease_documents;
mod lease_local;
pub mod local;
pub mod rebind;
pub mod replace_file;
pub mod schema;
pub mod schema_support;
pub(crate) use inspection::probe_directory_writable;
pub mod scope;
#[cfg(feature = "legacy-import")]
pub mod scope_move;
pub mod secrets;
pub mod sessions;
pub mod state_kv;
#[cfg(test)]
pub mod test_support;

pub use scope::{
    scope_for_agent, scope_for_module, scope_for_profile, tenant_scope, ParsedScope, Principal,
    Scope, Tenant,
};

use std::future::Future;
#[cfg(test)]
use std::sync::Mutex;
use std::sync::{mpsc, Arc, LazyLock, OnceLock, RwLock};

/// SQLite bindings re-exported by the storage driver crate, for the
/// consumers that open a SQLite file that is not a storage backend: the
/// read-only legacy importers ([`import`], which open the old per-domain files
/// on a scratch copy). `SqliteNative` cannot stand in for them: it
/// opens the driver's own database with the driver's schema, not an arbitrary
/// foreign file, and its `run_blocking` hands the closure a `rusqlite`
/// connection anyway. The core has no `rusqlite` dependency of its own,
/// tinystoragedrivers owns the one copy; the re-export goes when the importers
/// do (the one-time legacy import window closes).
pub use tinystoragedrivers::{
    CollectionSpec, Precondition, StorageBackend, StorageConfig as StorageUrl, StorageError,
};
pub use tinystoragedrivers_api::{DocumentStore, Storage};

/// Read-only legacy importers use SQLite to consume historical files. The
/// process storage API remains the `StorageBackend` facade above.
#[cfg(feature = "legacy-import")]
pub use tinystoragedrivers_connect::sqlite::rusqlite;

/// Typed conveniences for document consumers, including a bounded cursor
/// walk for callers that need every matching record.
#[async_trait::async_trait]
pub trait DocumentStoreExt: tinystoragedrivers_api::DocumentStoreExt {
    /// Read every record matching `query`, following the driver's cursor until
    /// the final page. Each request is bounded to 256 documents.
    async fn query_all(
        &self,
        collection: &str,
        query: &tinystoragedrivers_types::Query,
    ) -> Result<Vec<tinystoragedrivers_types::Versioned<serde_json::Value>>, StorageError> {
        let mut page_query = query.clone();
        page_query.limit = Some(256);
        page_query.cursor = None;
        let mut records = Vec::new();
        loop {
            let page = self.query(collection, &page_query).await?;
            records.extend(page.items);
            let Some(cursor) = page.next else {
                break;
            };
            page_query.cursor = Some(cursor);
        }
        Ok(records)
    }
}

impl<T: tinystoragedrivers_api::DocumentStoreExt + ?Sized> DocumentStoreExt for T {}

type StorageTask = Box<dyn FnOnce(&tokio::runtime::Runtime) + Send>;

/// Dedicated runtime for synchronous domain surfaces that bridge to the
/// asynchronous storage ports. Keeping it on its own thread also permits a
/// synchronous facade to be called while the caller is on a current-thread
/// Tokio runtime.
struct Blocking {
    tasks: mpsc::Sender<StorageTask>,
}

thread_local! {
    static ON_STORAGE_RUNTIME: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl Blocking {
    fn new() -> anyhow::Result<Self> {
        let (tasks, receiver) = mpsc::channel::<StorageTask>();
        let (started, ready) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("openhuman-storage".to_owned())
            .spawn(move || {
                // The bridge thread can be idle in `receiver.recv()` between
                // sync calls. A current-thread runtime would stop polling its
                // background tasks during that interval, so use a small
                // multithread runtime dedicated to storage work.
                let runtime = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .on_thread_start(|| {
                        // Futures spawned from a bridge request may be
                        // polled on runtime workers rather than the owner
                        // thread, and must obey the same re-entrancy guard.
                        ON_STORAGE_RUNTIME.with(|active| active.set(true));
                    })
                    .build();
                match runtime {
                    Ok(runtime) => {
                        if started.send(Ok(())).is_err() {
                            return;
                        }
                        while let Ok(task) = receiver.recv() {
                            task(&runtime);
                        }
                    }
                    Err(error) => {
                        let _ = started.send(Err(error.to_string()));
                    }
                }
            })?;
        ready
            .recv()
            .map_err(|error| anyhow::anyhow!("storage runtime failed to start: {error}"))?
            .map_err(anyhow::Error::msg)?;
        Ok(Self { tasks })
    }

    fn run<T, F>(&self, future: F) -> Result<T, StorageError>
    where
        F: Future<Output = Result<T, StorageError>> + Send + 'static,
        T: Send + 'static,
    {
        if ON_STORAGE_RUNTIME.with(std::cell::Cell::get) {
            return Err(StorageError::backend(
                "synchronous storage bridge cannot be re-entered from its own runtime",
            ));
        }
        let (reply, result) = mpsc::sync_channel(1);
        // Spawn rather than `block_on` on the owner thread: a request may
        // await work on another runtime (a module's) that itself makes a
        // bridge call from a thread outside this runtime. Serialising requests
        // on the owner thread would queue that call behind the request waiting
        // for it and deadlock. Workers carry the re-entrancy guard.
        self.tasks
            .send(Box::new(move |runtime| {
                runtime.spawn(async move {
                    let _ = reply.send(future.await);
                });
            }))
            .map_err(|error| StorageError::backend(format!("storage bridge stopped: {error}")))?;
        // A caller on a multi-thread runtime's worker hands that worker off
        // while it waits. Otherwise enough concurrent callers park every
        // worker, and a request whose future needs a task on the caller's
        // runtime (a lock it holds, a reply it sends) never completes. A
        // current-thread runtime cannot hand off and keeps blocking as before.
        // Not callable inside a `LocalSet`: tokio refuses `block_in_place` there,
        // and has no public check to fall back on.
        let wait = || result.recv();
        let received =
            match tokio::runtime::Handle::try_current().map(|handle| handle.runtime_flavor()) {
                Ok(tokio::runtime::RuntimeFlavor::MultiThread) => tokio::task::block_in_place(wait),
                _ => wait(),
            };
        received
            .map_err(|error| StorageError::backend(format!("storage bridge stopped: {error}")))?
    }
}

use crate::config::schema::storage::redact_url;
use crate::config::Config;

/// The environment variable that overrides `[storage] url`.
pub const STORAGE_URL_VAR: &str = "OPENHUMAN_STORAGE_URL";

/// An installed backend with what the host said about it. The three change
/// together under the [`Slot`]'s lock, so a reader never pairs one backend
/// with another's URL or driver.
struct Installed {
    backend: Arc<dyn StorageBackend>,
    /// The URL it was opened from, when installed by URL ([`install_for_url`]).
    /// [`rebind`] compares against it; a backend installed without one (a
    /// test's, an embedder's own) is never rebound.
    url: Option<String>,
    /// Its driver name, when the host said which one it installed. Unlike
    /// `url` it is also known for a backend installed with
    /// [`install_with_driver`], and it never makes [`rebind`] manage the
    /// backend.
    driver: Option<String>,
}

/// A holder for one backend. The process has exactly one ([`BACKEND`]);
/// tests make their own, so they never change what other tests in the same
/// process see.
#[derive(Default)]
struct Slot(RwLock<Option<Installed>>);

impl Slot {
    /// Replaces the backend, its URL and its driver in one write.
    fn install_described(
        &self,
        backend: Arc<dyn StorageBackend>,
        url: Option<String>,
        driver: Option<String>,
    ) -> Option<Arc<dyn StorageBackend>> {
        self.install_described_at_checkpoint(backend, url, driver, || {})
    }

    fn install_described_at_checkpoint(
        &self,
        backend: Arc<dyn StorageBackend>,
        url: Option<String>,
        driver: Option<String>,
        checkpoint: impl FnOnce(),
    ) -> Option<Arc<dyn StorageBackend>> {
        let mut installed = self
            .0
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        checkpoint();
        installed
            .replace(Installed {
                backend,
                url,
                driver,
            })
            .map(|previous| previous.backend)
    }

    fn read<T>(&self, field: impl FnOnce(&Installed) -> Option<T>) -> Option<T> {
        self.0
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .as_ref()
            .and_then(field)
    }

    fn installed(&self) -> Option<Arc<dyn StorageBackend>> {
        self.read(|installed| Some(Arc::clone(&installed.backend)))
    }

    fn installed_url(&self) -> Option<String> {
        self.read(|installed| installed.url.clone())
    }

    fn installed_driver(&self) -> Option<String> {
        self.read(|installed| installed.driver.clone())
    }

    #[cfg(test)]
    fn try_installed_url(&self) -> Result<Option<String>, ()> {
        self.0
            .try_read()
            .map(|slot| slot.as_ref().and_then(|installed| installed.url.clone()))
            .map_err(|_| ())
    }

    fn clear(&self) -> bool {
        self.0
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
            .is_some()
    }
}

static BACKEND: LazyLock<Slot> = LazyLock::new(Slot::default);

/// The libtest thread (named after its test) that installed the slot, under
/// `cfg(test)`. Unit tests share one process and run in parallel; without this,
/// a backend one test installs becomes every concurrent test's storage
/// ([`local::backend_for`] prefers the slot), and their rows mix and vanish
/// when the installer restores it (MAIN-57).
#[cfg(test)]
static SLOT_OWNER: Mutex<Option<String>> = Mutex::new(None);

#[cfg(test)]
fn set_slot_owner(owner: Option<String>) {
    *SLOT_OWNER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = owner;
}

/// Whether the installed slot belongs to the calling test. A slot a test
/// installed is hidden from the other tests' threads; one installed off a test
/// thread (a runtime worker, the storage bridge) stays visible to all, as in
/// production.
#[cfg(test)]
fn slot_visible_here() -> bool {
    let owner = SLOT_OWNER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone();
    let Some(owner) = owner.filter(|owner| is_test_thread(owner)) else {
        return true;
    };
    match std::thread::current().name() {
        Some(name) if is_test_thread(name) => name == owner,
        _ => true,
    }
}

/// libtest names each test's thread after its path (`module::tests::name`).
///
/// Assumes no other thread is named with `::`: runtime workers, the storage
/// bridge and the module runtime are not. A test that spawns a helper thread
/// with such a name makes it a "different test", so the helper stops seeing
/// the slot its installer test set, and that installer test fails.
#[cfg(test)]
fn is_test_thread(name: &str) -> bool {
    name.contains("::")
}

/// The URL the installed backend was opened from, if the host installed it by
/// URL.
pub fn installed_url() -> Option<String> {
    #[cfg(test)]
    if !slot_visible_here() {
        return None;
    }
    BACKEND.installed_url()
}

/// The driver name of the installed backend (`mongodb`, `sqlite`, `memory`,
/// `file`), when the host said which one it installed.
pub fn installed_driver() -> Option<String> {
    #[cfg(test)]
    if !slot_visible_here() {
        return None;
    }
    BACKEND.installed_driver()
}

/// The storage URL a host opens at startup: [`STORAGE_URL_VAR`], else
/// `config`'s `[storage] url`, else the default for `config`'s workspace
/// ([`config::default_url`]). `None` only in SaaS mode with nothing
/// configured: a SaaS process has no workspace-local state to default to.
pub fn configured_url(config: &Config) -> Option<String> {
    url_from(std::env::var(STORAGE_URL_VAR).ok(), config)
}

/// [`configured_url`] with the environment read made explicit, so the rule
/// is testable without mutating process-wide state.
pub fn url_from(env: Option<String>, config: &Config) -> Option<String> {
    match config::mode_from(env, config) {
        config::StorageMode::Url(url) => Some(url),
        config::StorageMode::Default if crate::core::runtime::mode::is_saas() => None,
        config::StorageMode::Default => Some(config::default_url(&config.workspace_dir)),
    }
}

/// The URL the operator named (`OPENHUMAN_STORAGE_URL`, else `[storage] url`),
/// with no default applied. For hosts with no workspace (a stateless embed)
/// that must be told where to store things.
pub fn explicit_url(config: &Config) -> Option<String> {
    match config::mode(config) {
        config::StorageMode::Url(url) => Some(url),
        config::StorageMode::Default => None,
    }
}

/// Parses and opens the backend `url` names, its writes fenced by the
/// process's lease fences ([`fence`]).
///
/// # Errors
///
/// An unparseable URL, a driver this build was compiled without (the error
/// names the Cargo feature), or a backend that cannot be reached.
pub async fn open(url: &str) -> Result<Arc<dyn StorageBackend>, StorageError> {
    let parsed = StorageUrl::parse(url)?;
    tracing::info!(
        target: "openhuman::storage",
        driver = parsed.driver(),
        url = %redact_url(url),
        "[storage] opening the configured backend"
    );
    // Every opened backend checks the process's lease fences on write; with
    // no fence registered (every single-user host) that is a pass-through.
    let backend =
        connect_on_storage_runtime(move || async move { tinystoragedrivers::open(&parsed).await })
            .await??;
    boot::prepare_and_migrate(&backend).await?;
    Ok(fenced_backend::wrap(backend))
}

/// The process's storage runtime: two worker threads that live as long as the
/// process. A driver connected here starts its connection-time background tasks
/// (MongoDB's connection pool and monitors) here, off the host runtime, so
/// callers parked on [`block_on`] cannot starve them. Cleanup tasks registered
/// by later object drops can run on the internal [`block_on`] runtime instead.
fn storage_runtime() -> Result<&'static tokio::runtime::Runtime, StorageError> {
    static RUNTIME: OnceLock<Result<tokio::runtime::Runtime, String>> = OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .thread_name("openhuman-storage")
                .enable_all()
                .build()
                .map_err(|error| format!("cannot build the storage runtime: {error}"))
        })
        .as_ref()
        .map_err(|error| StorageError::backend(error.clone()))
}

/// Runs `connect` on the storage runtime and returns what it built.
///
/// # Errors
///
/// When the storage runtime cannot start or `connect` panics.
pub(crate) async fn connect_on_storage_runtime<F, Fut, T>(connect: F) -> Result<T, StorageError>
where
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    let runtime = storage_runtime()?;
    tracing::debug!(
        target: "openhuman::storage",
        "[storage] connecting on the storage runtime"
    );
    runtime
        .spawn(async move { connect().await })
        .await
        .map_err(|error| {
            StorageError::backend(format!("connecting on the storage runtime failed: {error}"))
        })
}

/// Makes `backend` the process's storage backend; returns the previous one.
pub fn install(backend: Arc<dyn StorageBackend>) -> Option<Arc<dyn StorageBackend>> {
    install_described(backend, None, None)
}

/// [`install`] with the URL and driver recorded in the same write as the
/// backend, so a concurrent [`rebind`] never sees the backend without its URL.
fn install_described(
    backend: Arc<dyn StorageBackend>,
    url: Option<String>,
    driver: Option<String>,
) -> Option<Arc<dyn StorageBackend>> {
    #[cfg(test)]
    set_slot_owner(std::thread::current().name().map(str::to_owned));
    let previous = BACKEND.install_described(backend, url, driver);
    // What was recorded described the previous backend.
    agents::reset_recorded();
    // Agents derived before the backend existed still need recording.
    agents::record_live();
    previous
}

/// [`install`] for a backend [`open`]ed from `url`, remembering the URL so
/// [`rebind`] can tell when the workspace's default has moved.
pub fn install_for_url(
    url: &str,
    backend: Arc<dyn StorageBackend>,
) -> Option<Arc<dyn StorageBackend>> {
    let driver = StorageUrl::parse(url).ok().map(|u| u.driver().to_string());
    install_described(backend, Some(url.to_string()), driver)
}

/// [`install`] for a backend `driver` opened, remembering the driver name so
/// [`installed_is_shared`] can tell whether other processes may write to it.
/// Use it when the backend was opened from a URL the host does not want
/// [`rebind`] to manage; [`install_for_url`] records the driver from its URL.
pub fn install_with_driver(
    driver: &str,
    backend: Arc<dyn StorageBackend>,
) -> Option<Arc<dyn StorageBackend>> {
    install_described(backend, None, Some(driver.to_string()))
}

/// The installed backend, when the host configured one.
pub fn installed() -> Option<Arc<dyn StorageBackend>> {
    #[cfg(test)]
    if !slot_visible_here() {
        return None;
    }
    BACKEND.installed()
}

/// Removes the installed backend; returns whether there was one.
pub fn clear() -> bool {
    agents::reset_recorded();
    let cleared = BACKEND.clear();
    // Only after the backend is gone, so other tests never see it in between.
    #[cfg(test)]
    set_slot_owner(None);
    cleared
}

/// The storage scope of the current call: the tenant's profile
/// ([`scope_for_profile`]) when the work runs for one, else the acting
/// agent's ([`scope_for_agent`], `CoreContext::session_agent`), else
/// [`Scope::local`] — except in SaaS mode, where only a profile scope is
/// handed out: a call with no profile (or no task scope at all) is refused
/// rather than given a bucket other users could share.
///
/// # Errors
///
/// In SaaS mode, when the current task serves no profile.
pub fn current_scope() -> Result<Scope, StorageError> {
    let saas = crate::core::runtime::mode::is_saas();
    match crate::core::runtime::DispatchCtx::ambient().tenant() {
        Ok(tenant) => scope_from(tenant.profile.as_deref(), tenant.agent.as_deref(), saas),
        Err(no_tenant) => Err(StorageError::invalid_input(no_tenant.to_string())),
    }
}

/// [`current_scope`] with its inputs made explicit, so the rule is testable
/// without a booted context or a locked mode.
///
/// # Errors
///
/// When `saas` and there is no `profile`.
pub fn scope_from(
    profile: Option<&str>,
    agent: Option<&str>,
    saas: bool,
) -> Result<Scope, StorageError> {
    match (profile, agent) {
        (Some(profile), _) => Ok(scope_for_profile(profile)),
        (None, _) if saas => Err(StorageError::invalid_input(
            "no profile in SaaS mode; refusing a shared storage scope",
        )),
        (None, Some(agent)) => Ok(scope_for_agent(agent)),
        (None, None) => Ok(Scope::local()),
    }
}

/// The installed backend bound to [`current_scope`], or `None` when no backend
/// is installed.
///
/// # Errors
///
/// When the scope cannot be resolved ([`current_scope`]) or the backend
/// refuses it.
pub fn current_scoped() -> Result<Option<Storage>, StorageError> {
    let Some(backend) = installed() else {
        return Ok(None);
    };
    let scope = current_scope()?;
    backend.for_scope(&scope.to_storage_scope()).map(Some)
}

/// Runs `future` to completion from synchronous code, on one dedicated
/// runtime thread shared by every caller in the process.
///
/// For domain stores whose API is synchronous (most of the core's), so they
/// can call the async storage ports. The backend [`open`] returns runs on the
/// storage runtime, but `future` may still need a task on the caller's
/// runtime (a lock it holds, a reply it sends). So a caller on a multi-thread
/// runtime worker hands that worker off with `block_in_place` while it waits,
/// and the runtime keeps running however many callers are parked here. A
/// caller on a current-thread runtime, or outside any runtime, blocks its
/// thread instead. Not callable inside a tokio `LocalSet`, where
/// `block_in_place` panics.
///
/// # Errors
///
/// When the bridge cannot start, or `future` called back into it.
pub fn block_on<T, F>(future: F) -> Result<T, StorageError>
where
    F: Future<Output = Result<T, StorageError>> + Send + 'static,
    T: Send + 'static,
{
    static BRIDGE: OnceLock<Result<Blocking, String>> = OnceLock::new();
    let bridge = BRIDGE
        .get_or_init(|| Blocking::new().map_err(|error| error.to_string()))
        .as_ref()
        .map_err(|error| StorageError::backend(error.clone()))?;
    bridge.run(future)
}

/// [`block_on`] for a future whose error is an `anyhow::Error` — the stores
/// tinyflows puts on the ports return those, with typed errors (such as
/// `FlowUpdateError`) a caller may downcast, so they pass through unchanged.
///
/// # Errors
///
/// The future's own error, or the bridge's when it cannot start.
pub fn block_on_anyhow<T, F>(future: F) -> anyhow::Result<T>
where
    F: Future<Output = anyhow::Result<T>> + Send + 'static,
    T: Send + 'static,
{
    block_on(async move { Ok(future.await) })?
}

/// Whether a backend with this driver name may be shared by several
/// processes at once. A MongoDB database can be; SQLite files, the memory
/// driver and plain files belong to the one process that opened them.
///
/// Boot-time recovery (interrupting in-flight turns, reaping orphaned runs)
/// is only sound on a backend no other process can be writing to.
pub fn driver_is_shared(driver: &str) -> bool {
    driver == "mongodb"
}

/// Whether an opened backend makes a compare-and-swap
/// (`Precondition::Version` / `Absent`) atomic across processes, which a
/// [`lease::DocumentLeases`] needs to exclude other nodes. The driver says so
/// itself with [`tinystoragedrivers::Capability::SharedAcrossProcesses`], and
/// tinystoragedrivers' `conformance::run_shared` proves the claim per driver.
pub fn backend_has_cross_process_cas(backend: &dyn StorageBackend) -> bool {
    backend
        .for_scope(&Scope::cluster())
        .ok()
        .is_some_and(|storage| {
            storage
                .documents()
                .capabilities()
                .contains(tinystoragedrivers::Capability::CrossProcessCas)
        })
}

/// The same answer from a driver name alone, for the boot guard, which judges
/// a configured URL before anything is opened (so it has no backend to ask).
/// It must agree with [`backend_has_cross_process_cas`]: MongoDB and SQLite
/// claim `SharedAcrossProcesses`; the memory driver lives in one process and
/// the file driver checks versions in-process only. A test opens a real
/// backend per driver and pins the two together.
pub fn driver_has_cross_process_cas(driver: &str) -> bool {
    matches!(driver, "mongodb" | "sqlite")
}

/// Whether the installed backend may be shared with other processes; `false`
/// when none is installed or its driver is unknown. Judged by the driver the
/// host recorded at install ([`install_for_url`], [`install_with_driver`]), so
/// it holds however the backend was opened. See [`driver_is_shared`].
pub fn installed_is_shared() -> bool {
    installed_driver().as_deref().is_some_and(driver_is_shared)
}

/// A stable key for a legacy import source (a workspace directory), for the
/// marker document and once-per-process key of an importer. Two workspaces
/// that share one explicit backend and scope must each import their own legacy
/// files, so a marker names its source.
pub fn source_key(source: &std::path::Path) -> String {
    use sha2::Digest;
    let digest = sha2::Sha256::digest(source.to_string_lossy().as_bytes());
    hex::encode(&digest[..8])
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "host_migration_tests.rs"]
mod host_migration_tests;
