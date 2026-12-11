# registry

User-facing agent registry. Owns the `agent_registry` RPC namespace: the
merged list of shipped default agents and user-authored custom agents, their
enable/disable state, and their tool visibility policy. This is a config
layer over the harness: the tool-calling loop and prompt/runtime
implementation live in [`agent/harness`](../harness/), and the definitions
the harness runs come from [`agents/`](agents/) below.

## Files

- [`types.rs`](types.rs): wire types. `AgentRegistryConfig` (the persisted
  `entries: Vec<AgentRegistryEntry>`, stored at `Config.agent_registry`),
  `AgentRegistryEntry` (id, name, description, `source: AgentRegistrySource`,
  `Default` vs `Custom`, enabled, model, optional system prompt,
  `tool_allowlist`/`tool_denylist`, `subagents: AgentSubagentPolicy`
  allowlist, tags, free-form metadata), `AgentRegistryPatch` (partial
  update), `AgentToolInfo` (tool-picker row). `AgentSubagentPolicy` also
  deserializes from a legacy bare list of ids. `AgentRegistryEntry::validate`
  enforces non-blank id/name/description and an ASCII `[A-Za-z0-9_-]` id
  charset for both the entry and its subagent allowlist.
- [`defaults.rs`](defaults.rs): `default_agents()` loads the built-ins from
  [`agents::load_builtins`](agents/loader.rs) and maps each `AgentDefinition`
  to a `Default`-sourced registry entry (tier becomes the single tag,
  `ToolScope::Wildcard` renders as `["*"]`). `definition_from_registry_entry`
  is the inverse: it synthesizes an `AgentDefinition` from a *custom* entry
  (one with no shipped harness definition) so a custom agent runs through the
  same `Agent::from_config_for_agent` factory path as a built-in, with a real
  tool belt instead of a persona-only completion. Every harness-only field
  (`omit_*`, temperature, iteration policy, sandbox mode, tier) takes the
  harness's own safe worker default; see the function's doc comment for the
  exact mapping and why an empty `tool_allowlist` must stay `Named(vec![])`
  rather than collapsing to `Wildcard`.
- [`ops.rs`](ops.rs): config-backed CRUD. `list_agents`, `get_agent`,
  `upsert_custom_agent` (rejects ids that collide with a default),
  `update_agent` (copies the default into config on first edit; refuses to
  disable `orchestrator`), `set_agent_enabled`, `remove_agent`,
  `merge_entries` (defaults overlaid with persisted config entries,
  default-first), `available_tools`, `find_custom_in_config` (synchronous,
  matches only *enabled* `Custom` entries, used by the agent factory on a
  harness-registry miss). It reads and writes through
  `config::rpc::load_config_with_timeout` and `Config::save`. Tool listing
  (`available_tools`) builds an `orchestrator` session and reads its durable
  tool registry (`durable_tool_specs_arc()`), so it lists every registered
  tool, including `Deferred` ones the orchestrator reaches through
  `tool_search` and packed ones behind `use_skill`, not only the schemas it
  advertises per turn.
- [`schemas.rs`](schemas.rs): `ControllerSchema`/`RegisteredController`
  definitions for namespace `agent_registry`: `list`, `get`,
  `available_tools`, `create_custom`, `upsert_custom`, `update`,
  `set_enabled`, `remove`. Registered through
  `all_agent_registry_registered_controllers` in [`core/all.rs`](../../core/all.rs).
- [`rpc.rs`](rpc.rs): request/response payload types and the `*_rpc` handler
  functions that [`schemas.rs`](./schemas.rs) wires up, delegating into [`ops.rs`](./ops.rs).
- [`snapshot.rs`](snapshot.rs): the `agent.registry_snapshot` controller's
  schema and handler (a read-only `CapabilityRegistry` projection) plus
  `local_catalog_models_from_config`, the local-model catalog overlay.
  [`agent_runs/schemas.rs`](../agent_runs/schemas.rs) lists it in the `agent`
  namespace's catalogue order.
- [`tools.rs`](tools.rs): backwards-compatible re-export of
  `agent::orchestration::tools::*`; nothing in the tree imports it any more.
- [`agents/`](agents/): the built-in agent archetypes and their loader.

## `agents/`

Each built-in agent owns a subfolder with an `agent.toml` (id, `when_to_use`,
model, tool scope, sandbox mode, iteration cap, tier, `omit_*` flags, parsed
through `tinyagents_definition::parse_str` into `AgentDefinition`), and a
`prompt.rs` that exposes `pub fn build(&PromptContext) -> anyhow::Result<String>`.
Most builders include their archetype from a sibling `prompt.md`; the two flow
builders receive their archetype text from TinyFlows Copilot through an
explicit prompt context value. Builders append runtime-dependent sections such
as the rendered tool list and workspace to that archetype.
Every archetype uses the shared sub-agent turn graph.

[`agents/loader.rs`](agents/loader.rs) owns the `BUILTINS` slice and
`load_builtins`, which parses each `agent.toml`, sets the dynamic-prompt marker
and stores its prompt callback in `AgentDefinition.extensions.prompt_builder`,
stamps `DefinitionSource::Builtin`, and checks that the folder id matches the
TOML id. It then calls `DefinitionSet::validate_tier_hierarchy`: a `worker`
may not list any agent-id subagent, and `chat -> chat` / `reasoning -> reasoning`
delegation is rejected (the pair rule is `validate_tier_transition` in the
owner definition crate; unknown subagent ids are tolerated here).
`BUILTINS` is also the registration point for archetypes that live with
other domains: `skill_setup`
([`skills/catalog/agent/`](../../skills/catalog/agent/), feature `skills`), and
`workflow_builder` and `flow_discovery` ([`agents/`](./agents/), feature `flows`).
Workspace-level overrides (`<workspace_dir>/agents/*.toml`, with a
`~/.openhuman/agents/` fallback) are loaded separately by
`tinyagents_definition::DefinitionSet::load_dirs` and replace built-ins on id collision;
`AgentDefinitionRegistry::load` re-runs the owner validation after that
merge.

The shipped archetypes in this directory:

| Archetype | Role |
| --- | --- |
| `image_agent` | Image generation/edit specialist |
| `morning_briefing` | Proactive scheduled daily summary (tasks, calendar, email, skills) on a named, read-only tool belt |
| `orchestrator` | Default user-facing `chat`-tier agent; direct-first, delegates only when it materially helps |
| `presentation_agent` (feature `documents`) | Builds decks from evidence; owns grounding/citations/image verification |
| `summarizer` | Runtime-dispatched only: compresses oversized tool results for the orchestrator |
| `task_manager_agent` | Task-source/workflow/artifact specialist: proactive feeds, workflow bundles, artifacts |
| `trigger_reactor` | One or two tool calls in direct reaction to an external trigger, no planning |
| `trigger_triage` | Classifies an external trigger into drop/acknowledge/react/escalate; never acts |
| `video_agent` | Video generation/animation specialist |
| `vision_agent` | Read-only image understanding: describe, OCR, locate UI elements |

The orchestrator's chat delegates (its `[subagents]` allowlist) are
`task_manager_agent`, `vision_agent`,
`image_agent`, `video_agent`, `presentation_agent`, `skill_setup`,
`workflow_builder` and `flow_discovery`. The retired workflow-run planner and
critic archetypes are no longer built-ins. Everything else is runtime-only.

The single-belt specialists that used to sit here (`code_executor`,
`crypto_agent`, `settings_agent`, `scheduler_agent`, `mcp_agent`,
`tools_agent`, `help`, `tool_maker`, `skill_creator`, `context_scout`,
`integrations_agent`, `skill_executor`, `researcher`) were removed. Their
playbooks are now inline skill guides on tool packs (`coding`, `web3`,
`system`, `scheduling`, `docs`, `mcp`) that the orchestrator loads with
`use_skill`, and their tools are `Deferred`, so `tool_search` finds them
too; see [`tools/toolpacks/README.md`](../../tools/toolpacks/README.md#inline-skill-guides).
Running an installed skill is the orchestrator's own `run_workflow`.

`presentation_agent` stays compiled but
`builtin_enabled` drops it from `load_builtins` without `documents`, in
lockstep with its `generate_presentation` tool.

The orchestrator picks tools at request time through the shared tool-search
ranker (Jev when a decision-model credential is installed, BM25 otherwise);
see [`tinyagents/README.md`](../tinyagents/README.md) and
[the Jev page](../../../../../docs/gitbooks/en/developing/jev.md) for how that
ranking works.

## Host definition fields

`AgentExt` ([`host_definition.rs`](host_definition.rs)) holds the OpenHuman-only
fields an agent TOML may author beside the portable TinyAgents ones:
`omit_identity`, `omit_memory_context`, `omit_safety_preamble`,
`tokenjuice_compression`, `refresh_prompt_on_resume`, `memory_block`,
`searches_connected_mcp`, `scheduled_actions`, `scheduled_workspace`,
`sandbox_filesystem_only`, and `browser_view_only`.

`searches_connected_mcp = true` puts connected MCP servers' tools in the
agent's deferred catalogue. Configured MCP server tools follow the belt
(`admits_configured_mcp_tool`): a wildcard belt or this opt-in takes every one,
a named belt the ones it lists (in `tools` or `extra_tools`) plus the deferred ones when it lists
`tool_search`, and a `read_only` definition none, of either kind.

`scheduled_actions = true` lets a cron job that names this agent in `agent_id`
use acting tools without a person's approval. It is honoured only with an
explicit `[tools] named = [...]` scope (never the wildcard), outside SaaS mode,
and for the job's own root run. Its sub-agents stay read-only, except a direct
child whose own definition also sets it, names its tools, is sandboxed and runs
in the root's workspace; a grandchild never acts. Default `false`.
See [`cron/README.md`](../cron/README.md#scheduled-actions-opt-in).

`scheduled_workspace` roots a cron run of the agent at a directory of its own
(relative paths resolve against `action_dir`), so its shell and file tools work
there and a sandboxed shell asks for that root rather than the whole action
dir. See [`cron/README.md`](../cron/README.md#scheduled-workspace).

`browser_view_only = true` gives the agent a browser for reading the web, not
for acting as whoever the host's browser profile is signed in as. The `browser`
tool gives it only `open`, `snapshot`, `read_page`, `get_text`, `get_title`,
`get_url`, `wait`, `hover`, `scroll`, `is_visible`, `list_downloads`, `close`
and a `find` that reads text or hovers. Every other action is refused with a
tool error, before the approval gate and `[browser] unattended_actions` (which
cannot re-allow it): clicks, typing, key presses, tasks (starting, continuing
or cancelling one), `confirm_pending`, downloads, and any action added to the
tool later until it is listed in `browser_view_only.rs`. Its `browser` and `browser_open` sessions open on a fresh
profile whatever `[browser] profile_mode` says, and pool under their own keys,
so a view-only run never attaches to, waits for or reuses the persistent
profile or a session opened on it. It only tightens: a run is view-only when its
own definition sets the flag or its parent run is view-only, and a child cannot
clear it (unlike `sandbox_filesystem_only`, a child's own `true` counts).
Default `false`.

A sub-agent runs under its own definition's `sandbox_mode`, but its shell is
never looser than its parent's: under a run whose shell is jailed (its own
`sandbox_mode = "sandboxed"`, or a run above it), a child's shell commands run
in the jail too, whatever the child's own mode. The child's mode still applies
to everything else, so a `read_only` child stays read-only. The run context
keeps this in `inherited_sandbox`.

## Called by

- `core/all.rs`: registers the `agent_registry` controllers under
  `DomainGroup::Agent`.
- [`config/schema/`](../../config/schema/): `Config.agent_registry: AgentRegistryConfig` is the
  persisted store every `ops.rs` function reads and writes.
- [`host_definition.rs`](./host_definition.rs): seeds the
  process-global `AgentDefinitionRegistry` from `agents::load_builtins()`;
  TinyAgents validates the merged hierarchy when workspace overrides load.
- [`agent/session_host/builder/factory.rs`](../agent/session_host/builder/factory.rs):
  `Agent::from_config_for_agent` falls back to `find_custom_in_config` +
  `definition_from_registry_entry` when an id is not in the harness registry.
- [`snapshot.rs`](./snapshot.rs): `agent.registry_snapshot`
  enumerates `load_builtins()`.
- `flows/` (`ops/inference_readiness.rs`, `ops/builder_gates.rs`,
  `builder_tools/kind_reads.rs`, `tinyflows/caps/agent.rs`): resolve a flow
  `agent` node's `agent_ref` through `list_agents`/`get_agent`/`find_custom_in_config`.

## Tests

[`defaults_tests.rs`](./defaults_tests.rs), [`ops_tests.rs`](./ops_tests.rs), [`schemas_tests.rs`](./schemas_tests.rs), [`types_tests.rs`](./types_tests.rs);
under `agents/`: `loader_tests.rs` (+ `loader_tests_orchestrator_tier_tests.rs`,
`loader_tests_builtin_registration_tests.rs`, `loader_tests_specialist_agents_tests.rs`)
and a `prompt_tests.rs` beside almost every archetype's `prompt.rs`.

## Further reading

- [Parent module README](../README.md)
- [Agent harness architecture](../../../../../docs/gitbooks/en/developing/architecture/agent-harness.md)
- [The orchestrator](../../../../../docs/gitbooks/en/features/orchestration.md)
