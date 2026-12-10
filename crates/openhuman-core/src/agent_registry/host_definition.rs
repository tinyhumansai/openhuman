//! Host side of the agent-definition vocabulary.
//!
//! The portable record (`AgentDefinition<X>`), its model/tool/tier/iteration
//! vocabulary, the TOML loader and the layered [`DefinitionSet`] live in
//! `tinyagents-definition`. OpenHuman keeps only what it owns here: the
//! [`AgentExt`] extension slot (prompt omissions, TokenJuice profile, the MCP
//! flag and the runtime-only prompt builder), the process-wide and per-context
//! [`AgentDefinitionRegistry`], and path resolution for user definitions
//! (`<workspace>/agents`, `$OPENHUMAN_HOME/agents`).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use anyhow::Result;
use parking_lot::RwLock;
use serde::{Deserialize, Serialize};
use tinyagents_definition::{
    DefinitionSet, DefinitionSource, DefinitionValidation, ModelSpec, SubagentEntry,
};
use tinyjuice_bus::types::AgentTokenjuiceCompression;

use crate::agent_registry::types::{AgentRegistryEntry, AgentRegistrySource};

#[cfg(test)]
#[path = "host_definition_tests.rs"]
mod tests;

/// Sentinel used to represent an explicit zero-tool scope.
pub const NO_TOOLS_SENTINEL: &str = "__no_tools__";

/// Returns whether a visible-tool set represents an explicit zero-tool scope.
pub fn is_empty_tool_scope(visible: &std::collections::HashSet<String>) -> bool {
    visible.is_empty() || (visible.len() == 1 && visible.contains(NO_TOOLS_SENTINEL))
}

/// Whether a session of `definition` takes the configured MCP server tool
/// `name`. A wildcard belt or the connected-MCP opt-in
/// ([`AgentExt::searches_connected_mcp`]) takes every one. A named belt takes
/// the ones it lists in `tools` or `extra_tools`, plus the `deferred` ones when
/// it lists `tool_search`, as it does every other deferred registration. A
/// read-only definition takes none.
pub fn admits_configured_mcp_tool(
    definition: &AgentDefinition,
    name: &str,
    deferred: bool,
) -> bool {
    if definition.sandbox_mode == tinyagents_definition::SandboxMode::ReadOnly {
        return false;
    }
    if definition.extensions.searches_connected_mcp {
        return true;
    }
    match &definition.tools {
        tinyagents_definition::ToolScope::Wildcard => true,
        tinyagents_definition::ToolScope::Named(names) => names
            .iter()
            .chain(&definition.extra_tools)
            .any(|listed| listed == name || (deferred && listed == tinytools::TOOL_SEARCH_NAME)),
    }
}

/// Builder function for a function-driven system prompt. Built-in agents only;
/// the portable definition carries an inert `PromptSource::Dynamic(())` marker
/// and the executable builder rides in [`AgentExt::prompt_builder`].
pub type PromptBuilder = fn(&crate::agent::prompts::PromptContext<'_>) -> anyhow::Result<String>;

/// An agent definition with OpenHuman's host fields.
pub type AgentDefinition = tinyagents_definition::AgentDefinition<AgentExt>;

fn true_() -> bool {
    true
}

/// OpenHuman-only authored and runtime fields of an [`AgentDefinition`].
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentExt {
    /// Strip the parent's identity section from the prompt.
    #[serde(default = "true_")]
    pub omit_identity: bool,
    /// Do not inject the compiled memory context as the first user message.
    #[serde(default = "true_")]
    pub omit_memory_context: bool,
    /// Keep this agent's turns out of long-term memory: no conversation
    /// turn is logged and no per-turn pack is recalled. For helper agents
    /// (writers, judges, reviewers) whose transcripts are not the user's
    /// conversation and would only crowd what recall brings back to the
    /// agents that do use memory. Off unless the definition names it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub omit_memory_log: bool,
    /// Strip the standard safety preamble.
    #[serde(default = "true_")]
    pub omit_safety_preamble: bool,
    /// Per-agent TokenJuice tool-result compression profile. `auto` keeps
    /// compression on for normal agents and resolves coding-model agents to
    /// `light`; see [`AgentExt::tokenjuice_for`].
    #[serde(default)]
    pub tokenjuice_compression: AgentTokenjuiceCompression,
    /// Whether this agent's threads take up the prompt it renders now when
    /// they resume, rather than replay the one recorded on their transcript.
    ///
    /// Off by default: a resumed thread reuses its recorded system messages
    /// verbatim, which keeps the provider's prefix cache warm across a
    /// restart, so prompt edits reach only new threads. On, the prompt is
    /// rendered again on every resumed turn, and a thread whose recorded
    /// prompt differs continues under the current one with its conversation
    /// intact: the session seals the transcript generation it was on and
    /// carries the conversation into the next, and that turn's user message
    /// opens with a one-time note that the instructions changed, so the model
    /// does not hold to what it said under the old ones. An unchanged prompt
    /// writes nothing. A composed prompt also refreshes when the live state it
    /// renders changes (connected integrations, skills, AGENTS.md), never
    /// before the session has read its integrations.
    #[serde(default)]
    pub refresh_prompt_on_resume: bool,
    /// A memory block at the end of the system prompt: what long-term
    /// memory knows about the user, rendered when a transcript generation
    /// starts and re-sent verbatim until the next one
    /// (`agent/session_host/runtime_session/memory_block.rs`). `None` sends
    /// none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub memory_block: Option<MemoryBlock>,
    /// Whether this agent's turns can search and call the tools of every
    /// connected MCP server (deferred, through `tool_search`).
    #[serde(default)]
    pub searches_connected_mcp: bool,
    /// Whether a cron job that runs this agent may use acting tools (shell,
    /// file writes, external effects) without a person's approval.
    ///
    /// Off by default: a scheduled turn is read-only. On, it takes effect only
    /// when the definition also names its tools explicitly
    /// (`[tools] named = [...]`, never the wildcard) and the job names this
    /// agent in `agent_id`; the run then executes under
    /// `TrustedAutomationSource::CronActions`. Sub-agents the run spawns stay
    /// read-only, except a direct child (depth 1) whose own definition also
    /// sets this flag, names its tools, is `sandbox_mode = "sandboxed"` and
    /// runs in the root's workspace
    /// (`agent::subagent_host::ops::scheduled_actions_grant`); a grandchild
    /// never acts. The autonomy tier, TinySecurity's command analysis and
    /// protected-path floor, the agent's sandbox, the browser's allowed
    /// websites and its forced checkpoint before payment all still apply.
    /// Ignored in SaaS mode. See `cron::origin::scheduled_actions_enabled`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub scheduled_actions: bool,
    /// The directory a cron run of this agent is rooted at, so its shell and
    /// file tools work there rather than in the process-wide `action_dir`.
    ///
    /// A relative path resolves against `action_dir`. Each run resolves it
    /// again (symlinks followed) and refuses to start when it does not name an
    /// existing directory, overlaps the core workspace, or holds the core's
    /// credentials. The run carries it as its workspace descriptor
    /// (`RunContext::with_workspace`), the same mechanism `agent.chat`'s `cwd`
    /// and sub-agent worktrees use, so a sandboxed shell asks for this root
    /// read-write instead of the whole action dir. Unset keeps the run on
    /// `action_dir`. See `cron::scheduler::workspace_root`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheduled_workspace: Option<String>,
    /// Let this agent's sandboxed shell run in a files-only jail.
    ///
    /// A sandboxed spawn normally asks TinySecurity for an executor that enforces
    /// both its file grants and its network rule, so where the only jail is
    /// Landlock (a container without user namespaces) every command is refused.
    /// An agent whose shell already gets the host network may opt in: its plan
    /// then asks only for the files (TinySecurity contract 2.2,
    /// `SandboxPlanOptions2::filesystem_only`), and Landlock may serve it. Files
    /// stay jailed to the run's root; the network is the host's. The option is
    /// sent only for the operator's own agent spawn with the host network, and
    /// the module admits it only for a trusted operator source outside SaaS, so
    /// it never reaches text the host did not author. It is read from the
    /// definition of a session's root run. A sub-agent's run keeps whatever its
    /// parent's run had (`OpenHumanRunContext::child` carries it), and the
    /// sub-agent's own definition value is not applied, not even for a child
    /// granted scheduled actions: files-only also gives the shell the host
    /// network, and a child must not get more of it than its root. Channel
    /// turns never get it. Off unless the definition names it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sandbox_filesystem_only: bool,
    /// Give this agent a view-only browser: it may read the web, not act on it.
    ///
    /// The `browser` tool then refuses every action that can change a page or
    /// act for the signed-in account (`click`, `fill`, `type`, `press`,
    /// `select`, `check`, `double_click`, `find` that clicks or fills, `task`,
    /// `task_continue`, `confirm_pending`, `wait_download`), before the
    /// approval gate and `[browser] unattended_actions`, which cannot re-allow
    /// them. It may still open, read, look, scroll, hover, wait and close. Its
    /// sessions, and `browser_open`'s, use a fresh profile whatever
    /// `[browser] profile_mode` says, pooled apart from the persistent
    /// profile's. It only tightens a run tree: a run is view-only when its own
    /// definition sets this or its parent run is view-only, and a child never
    /// clears it (`OpenHumanRunContext::tighten_browser_view_only`). Off unless
    /// the definition names it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub browser_view_only: bool,
    /// Function-driven system prompt, set with `PromptSource::Dynamic(())`.
    /// Runtime only: never serialised and not authorable in TOML.
    #[serde(skip)]
    pub prompt_builder: Option<PromptBuilder>,
    /// Original builtin archetype whose prompt is loaded through TinyFlows.
    /// Runtime only: actor ids may change when an embedder clones a builtin.
    #[serde(skip)]
    pub tinyflows_prompt_owner: Option<String>,
}

/// The memory block an agent's system prompt ends with; see
/// [`AgentExt::memory_block`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MemoryBlock {
    /// The most tokens the block may take, markers and instruction included.
    pub max_tokens: u32,
}

impl Default for AgentExt {
    fn default() -> Self {
        Self {
            omit_identity: true,
            omit_memory_context: true,
            omit_memory_log: false,
            omit_safety_preamble: true,
            tokenjuice_compression: AgentTokenjuiceCompression::default(),
            refresh_prompt_on_resume: false,
            memory_block: None,
            searches_connected_mcp: false,
            scheduled_actions: false,
            scheduled_workspace: None,
            sandbox_filesystem_only: false,
            browser_view_only: false,
            prompt_builder: None,
            tinyflows_prompt_owner: None,
        }
    }
}

impl AgentExt {
    /// Resolve the authored TokenJuice profile to the concrete per-call policy
    /// for an agent whose model pin is `model`.
    pub fn tokenjuice_for(&self, model: &ModelSpec) -> AgentTokenjuiceCompression {
        match self.tokenjuice_compression {
            AgentTokenjuiceCompression::Auto => match model {
                ModelSpec::Hint(hint) if hint.trim().eq_ignore_ascii_case("coding") => {
                    AgentTokenjuiceCompression::Light
                }
                _ => AgentTokenjuiceCompression::Full,
            },
            other => other,
        }
    }
}

/// Whether two definitions serialise identically, which covers every authored
/// field (the process-local `source` and `prompt_builder` are not serialised).
fn same_definition(a: &AgentDefinition, b: &AgentDefinition) -> bool {
    match (serde_json::to_value(a), serde_json::to_value(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// Host accessor on the portable [`AgentDefinition`].
pub trait AgentDefinitionExt {
    /// The prompt builder behind a `PromptSource::Dynamic(())` marker.
    fn prompt_fn(&self) -> Result<PromptBuilder>;
}

impl AgentDefinitionExt for AgentDefinition {
    fn prompt_fn(&self) -> Result<PromptBuilder> {
        self.extensions.prompt_builder.ok_or_else(|| {
            anyhow::anyhow!(
                "agent `{}` declares a dynamic prompt but has no builder",
                self.id
            )
        })
    }
}

/// Directories scanned for user definitions, in override order: the workspace
/// `agents/` folder, then `$OPENHUMAN_HOME/agents` (or `~/.openhuman/agents`).
fn user_definition_dirs(workspace: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![workspace.join("agents")];
    if let Some(home) = user_home_agents_dir() {
        dirs.push(home);
    }
    dirs
}

fn user_home_agents_dir() -> Option<PathBuf> {
    if let Ok(custom) = std::env::var("OPENHUMAN_HOME") {
        return Some(PathBuf::from(custom).join("agents"));
    }
    match crate::config::default_root_openhuman_dir() {
        Ok(dir) => Some(dir.join("agents")),
        Err(error) => {
            tracing::debug!(
                error = %error,
                "[agent-definition-loader] resolving root openhuman dir failed"
            );
            None
        }
    }
}

/// In-memory registry of all known [`AgentDefinition`]s.
///
/// One singleton instance is initialised at startup via
/// [`AgentDefinitionRegistry::init_global`]. Built-ins are registered
/// unconditionally; custom TOML definitions (if a workspace is provided) are
/// loaded next and override built-ins on `id` collision.
#[derive(Debug, Default)]
pub struct AgentDefinitionRegistry {
    set: DefinitionSet<AgentExt>,
}

static GLOBAL: RwLock<Option<Arc<AgentDefinitionRegistry>>> = RwLock::new(None);

/// Pristine registry captured at initialisation, before any user-authored
/// entry is overlaid. [`Self::apply_registry_entries`] rebuilds every refresh
/// from this base, so a removed entry — or an empty refresh — restores the
/// harness policy instead of leaving a stale overlay in the process registry.
static PRISTINE: RwLock<Option<Arc<AgentDefinitionRegistry>>> = RwLock::new(None);

impl AgentDefinitionRegistry {
    /// Build a registry containing only the built-in definitions.
    pub fn builtins_only() -> Self {
        let mut reg = Self::default();
        for def in crate::agent_registry::agents::load_builtins()
            .expect("built-in agent TOML must always parse")
        {
            reg.insert(def);
        }
        #[cfg(test)]
        for def in [
            crate::agent::harness::test_support::test_main_def(),
            crate::agent::harness::test_support::test_inherit_echo_def(),
            crate::agent::harness::test_support::test_inherit_parallel_worker_def(),
        ] {
            reg.insert(def);
        }
        reg
    }

    /// Built-ins plus any custom TOML definitions found under
    /// `<workspace>/agents/*.toml` and the user-global agents directory.
    /// Custom definitions override built-ins on `id` collision; files that
    /// fail to parse are logged and skipped, and the merged spawn hierarchy is
    /// re-validated.
    pub fn load(workspace: &Path) -> Result<Self> {
        let mut reg = Self::builtins_only();
        let dirs = user_definition_dirs(workspace);
        let dir_refs: Vec<&Path> = dirs.iter().map(PathBuf::as_path).collect();
        reg.set
            .load_dirs(&dir_refs, DefinitionValidation::NonemptyInlinePrompt)
            .map_err(|e| {
                anyhow::anyhow!(
                    "agent registry rejected after merging workspace overrides from {}: {}",
                    workspace.display(),
                    e
                )
            })?;
        Ok(reg)
    }

    /// Resolve the default workspace via [`crate::config::Config::load_or_init`]
    /// and load from it. Must NOT be called from an existing tokio runtime.
    pub async fn load_for_default_workspace() -> Result<Self> {
        let config = crate::config::Config::load_or_init().await?;
        Self::load(&config.workspace_dir)
    }

    /// Insert (or replace) a definition by id.
    pub fn insert(&mut self, def: AgentDefinition) {
        self.set.insert(def);
    }

    /// Look up a definition by id.
    pub fn get(&self, id: &str) -> Option<&AgentDefinition> {
        self.set.get(id)
    }

    /// All definitions, in insertion order.
    pub fn list(&self) -> Vec<&AgentDefinition> {
        self.set.list()
    }

    /// Number of registered definitions.
    pub fn len(&self) -> usize {
        self.set.len()
    }

    /// True when the registry has no definitions.
    pub fn is_empty(&self) -> bool {
        self.set.is_empty()
    }

    /// Whether this registry is exactly the built-in set: the same ids and
    /// contents as [`Self::builtins_only`], and no definition loaded from a
    /// file or synthesized from a user entry. SaaS boot refuses anything else.
    pub fn holds_builtins_only(&self) -> bool {
        let builtins = Self::builtins_only();
        self.len() == builtins.len()
            && self.list().iter().all(|def| {
                def.source == DefinitionSource::Builtin
                    && builtins
                        .get(&def.id)
                        .is_some_and(|builtin| same_definition(def, builtin))
            })
    }

    /// Initialise the global registry. Subsequent calls are no-ops.
    pub fn init_global(workspace: &Path) -> Result<()> {
        let mut global = GLOBAL.write();
        if global.is_some() {
            tracing::debug!("[agent_defs] global registry already initialised; ignoring");
            return Ok(());
        }
        let registry = Self::load(workspace)?;
        tracing::info!(
            "[agent_defs] global registry initialised with {} definitions",
            registry.len()
        );
        let registry = Arc::new(registry);
        *PRISTINE.write() = Some(Arc::clone(&registry));
        *global = Some(registry);
        Ok(())
    }

    /// Initialise the global registry with builtins only (no workspace scan).
    /// No-op when already initialised.
    pub fn init_global_builtins() -> Result<()> {
        let mut global = GLOBAL.write();
        if global.is_none() {
            let registry = Arc::new(Self::builtins_only());
            *PRISTINE.write() = Some(Arc::clone(&registry));
            *global = Some(registry);
        }
        Ok(())
    }

    /// Replace the process registry outright. Prefer [`Self::init_global`]
    /// for startup; this exists for [`Self::apply_registry_entries`] and tests.
    pub fn set_global(registry: Arc<Self>) {
        *GLOBAL.write() = Some(registry);
    }

    /// The process registry, if initialised.
    pub fn global() -> Option<Arc<Self>> {
        GLOBAL.read().clone()
    }

    /// Clones the durable process registry for a host capability bundle.
    pub fn global_arc() -> Option<Arc<Self>> {
        Self::global()
    }

    /// Resolve definitions from an explicitly supplied core before falling
    /// back to the process registry. Execution paths with a live parent must
    /// pass that parent's core so concurrent tenant/run contexts cannot read
    /// another invocation's ambient catalogue.
    pub fn for_core_context(
        core: Option<Arc<crate::core::runtime::CoreContext>>,
    ) -> Option<Arc<Self>> {
        core.and_then(|core| core.definitions())
            .or_else(Self::global_arc)
    }

    /// The catalogue sub-agent lookups resolve through: the ambient agent
    /// context's own registry when it carries one, else the process registry.
    pub fn current() -> Option<Arc<Self>> {
        crate::core::runtime::CoreContext::current()
            .and_then(|ctx| ctx.definitions())
            .or_else(Self::global_arc)
    }

    /// A copy of this registry with `definitions` added, replacing any
    /// definition with the same id.
    pub fn with_definitions(&self, definitions: impl IntoIterator<Item = AgentDefinition>) -> Self {
        Self {
            set: self.set.with_definitions(definitions),
        }
    }

    /// A copy of this registry with one user-authored registry entry overlaid:
    /// the harness definition stays the base, the entry's `subagents.allowlist`
    /// wins. Custom agents ship no harness definition, so an enabled
    /// `Custom`-source entry is synthesized into a runnable definition and
    /// added. Returns `None` for ids the harness does not know and that are
    /// not enabled custom entries.
    pub fn with_entry_overlay(&self, entry: &AgentRegistryEntry) -> Option<Self> {
        self.overlay_entry(entry)
            .map(|def| self.with_definitions([def]))
    }

    /// Re-apply user-authored registry entries to the process registry.
    ///
    /// `agent_registry_*` mutations (notably `update_agent`) persist to the
    /// config file, but the process registry — what `spawn_async_subagent`'s
    /// enum and the dispatch allowlist read — is otherwise built once from
    /// the shipped definitions. Without this refresh the registry keeps
    /// serving the compiled `subagents` policy until the next restart (#6934).
    ///
    /// No-op when the global was never initialised. The write lock is held
    /// across read, overlay, and store so concurrent updates cannot each
    /// start from the same stale registry and overwrite one another. Every
    /// refresh rebuilds from the pristine harness definitions, so an entry
    /// removed from the list — including an empty refresh — restores the
    /// original policy instead of leaving a stale overlay behind.
    pub fn apply_registry_entries(entries: &[AgentRegistryEntry]) {
        let mut global = GLOBAL.write();
        let base = PRISTINE.read().clone().or_else(|| global.clone());
        let Some(base) = base else {
            return;
        };
        let overlaid: Vec<AgentDefinition> = entries
            .iter()
            .filter_map(|entry| base.overlay_entry(entry))
            .collect();
        let applied = overlaid.len();
        let next = Arc::new(base.with_definitions(overlaid));
        tracing::debug!(
            "[agent_defs] refreshed process registry from {} entries ({} applied)",
            entries.len(),
            applied
        );
        *global = Some(next);
    }

    /// Overlay one registry entry onto its harness definition, if present.
    /// Custom agents ship no harness definition, so an enabled `Custom`-source
    /// entry is synthesized into a runnable definition instead — otherwise a
    /// custom id the parent allowlist permits resolves to nothing at spawn.
    /// Mirrors [`crate::agent_registry::find_custom_in_config`]: disabled
    /// entries stay unresolvable, and `Default`-source ids the harness does
    /// not know are still skipped.
    fn overlay_entry(&self, entry: &AgentRegistryEntry) -> Option<AgentDefinition> {
        let Some(base) = self.get(&entry.id) else {
            if entry.enabled && matches!(entry.source, AgentRegistrySource::Custom) {
                return Some(crate::agent_registry::definition_from_registry_entry(entry));
            }
            return None;
        };
        let mut def = base.clone();
        def.subagents = entry
            .subagents
            .allowlist
            .iter()
            .cloned()
            .map(SubagentEntry::AgentId)
            .collect();
        Some(def)
    }
}
