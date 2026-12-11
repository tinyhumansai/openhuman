use std::collections::HashSet;

/// A user-toggleable tool *family*: one UI toggle that controls a set of Rust
/// tool `name()` values, plus whether that family ships enabled by default.
///
/// `default_enabled` mirrors the frontend tool catalog
/// (`app/src/utils/toolDefinitions.ts` `defaultEnabled`) and decides a family
/// the saved selection does not mention (see
/// [`filter_tools_by_user_preference`]).
struct ToolFamily {
    /// UI toggle ID stored in app state.
    id: &'static str,
    /// Rust tool `name()` values this family controls.
    rust_names: &'static [&'static str],
    /// Whether this family is enabled by default (catalog parity).
    default_enabled: bool,
}

/// Maps UI-level tool toggle IDs (stored in app state) to the Rust tool
/// `name()` values they control. Tools not covered by any mapping entry
/// are always retained — only tools that appear here are filterable.
const TOOL_FAMILIES: &[ToolFamily] = &[
    ToolFamily {
        id: "shell",
        rust_names: &["shell", "shell_process"],
        default_enabled: true,
    },
    // detect_tools / install_tool are filterable but not surfaced in the
    // default-ON catalog, so they stay opt-in (default-OFF).
    ToolFamily {
        id: "detect_tools",
        rust_names: &["detect_tools"],
        default_enabled: false,
    },
    ToolFamily {
        id: "install_tool",
        rust_names: &["install_tool"],
        default_enabled: false,
    },
    ToolFamily {
        id: "git_operations",
        rust_names: &["git_operations"],
        default_enabled: true,
    },
    ToolFamily {
        id: "file_read",
        rust_names: &["file_read", "read_diff", "csv_export"],
        default_enabled: true,
    },
    ToolFamily {
        id: "file_write",
        rust_names: &["file_write"],
        default_enabled: true,
    },
    ToolFamily {
        id: "image_info",
        rust_names: &["image_info"],
        default_enabled: true,
    },
    ToolFamily {
        id: "browser_open",
        rust_names: &["browser_open"],
        default_enabled: false,
    },
    ToolFamily {
        id: "browser",
        rust_names: &["browser"],
        default_enabled: false,
    },
    ToolFamily {
        id: "http_request",
        rust_names: &["http_request"],
        default_enabled: false,
    },
    ToolFamily {
        id: "web_search",
        rust_names: &["web_search_tool", "web_answer_tool", "web_contents_tool"],
        default_enabled: true,
    },
    ToolFamily {
        id: "memory",
        rust_names: &["memory"],
        default_enabled: true,
    },
    ToolFamily {
        id: "cron",
        rust_names: &[
            "cron_add",
            "cron_list",
            "cron_remove",
            "cron_update",
            "cron_run",
            "cron_runs",
        ],
        default_enabled: true,
    },
    ToolFamily {
        id: "schedule",
        rust_names: &["schedule"],
        default_enabled: true,
    },
    // Self-update tools (issue #1435). Filterable so the onboarding
    // tool-toggle surface can default them off and let users opt in.
    // `update_check` is read-only; `update_apply` is gated by both the
    // tool-level autonomy check and `config.update.rpc_mutations_enabled`.
    ToolFamily {
        id: "update",
        rust_names: &["update_check", "update_apply"],
        default_enabled: false,
    },
    ToolFamily {
        id: "workflow_manage",
        rust_names: &[
            "create_skill",
            "install_workflow_from_url",
            "uninstall_workflow",
        ],
        default_enabled: false,
    },
    // keep until v0.66 (review after 2027-01-11): persisted opt-in snapshots need
    // a one-shot skill_manage -> workflow_manage migration before retirement.
    // Legacy alias: pre-rename `enabled_tool_names` snapshots stored this
    // family as `skill_manage`. Retain it (same rust_names) so users who had
    // already opted in keep these default-OFF tools enabled after the
    // skills→workflows rename instead of silently losing them.
    ToolFamily {
        id: "skill_manage",
        rust_names: &[
            "create_skill",
            "install_workflow_from_url",
            "uninstall_workflow",
        ],
        default_enabled: false,
    },
    ToolFamily {
        id: "service_lifecycle",
        rust_names: &[
            "service_start",
            "service_stop",
            "service_restart",
            "service_shutdown",
            "service_install",
            "service_uninstall",
            "daemon_host_prefs_set",
        ],
        default_enabled: false,
    },
    ToolFamily {
        id: "mcp_manage",
        rust_names: &["mcp_registry_uninstall"],
        default_enabled: false,
    },
    ToolFamily {
        id: "workspace_manage",
        rust_names: &[
            "workspace_update_persona",
            "workspace_reset_persona",
            "workspace_init",
        ],
        default_enabled: false,
    },
    // Task & workflow productivity — overextending tools (agent-tool
    // expansion). Only the destructive/persistent-config mutators are listed
    // here so the onboarding toggle surface can default them OFF and let users
    // opt in; the read-only + bounded-write siblings (e.g. `list_artifacts`,
    // `task_source_fetch`) are intentionally NOT listed, so they
    // are always-retained infrastructure. Grouped one toggle per risk family.
    ToolFamily {
        id: "agent_workflow_uninstall",
        rust_names: &["agent_workflow_uninstall"],
        default_enabled: false,
    },
    // The toggle id predates the tool's rename to `delete_artifact`; it stays
    // so a user's saved choice keeps applying.
    ToolFamily {
        id: "artifact_delete",
        rust_names: &["delete_artifact"],
        default_enabled: false,
    },
    ToolFamily {
        id: "task_source_manage",
        rust_names: &[
            "task_source_add",
            "task_source_update",
            "task_source_remove",
        ],
        default_enabled: false,
    },
];

/// All Rust tool names that are filterable (union of all mapping values).
/// Any tool whose name is NOT in this set is infrastructure and always retained.
fn all_filterable_tool_names() -> HashSet<&'static str> {
    TOOL_FAMILIES
        .iter()
        .flat_map(|fam| fam.rust_names.iter().copied())
        .collect()
}

/// Resolve a Rust tool `name()` to the [`ToolFamily`] that owns it. Returns
/// `None` for infrastructure tools that no mapping entry covers.
fn family_for_rust_name(name: &str) -> Option<&'static ToolFamily> {
    TOOL_FAMILIES
        .iter()
        .find(|fam| fam.rust_names.contains(&name))
}

/// Expand persisted tool-preference entries into Rust tool `name()` values.
///
/// Accepts both formats we may find in app state:
/// - Rust tool names (new format)
/// - UI toggle IDs (legacy / partial-rollout format)
///
/// Unknown entries are ignored.
// keep until v0.66 (review after 2027-01-11): persisted app-state opt-in keys
// need a one-shot rename before this alias can be removed safely.
const LEGACY_ALIASES: &[(&str, &str)] = &[("skill_manage", "workflow_manage")];

fn expand_enabled_tool_names(enabled_tool_names: &[String]) -> HashSet<String> {
    let mut expanded = HashSet::new();
    for entry in enabled_tool_names {
        let resolved = LEGACY_ALIASES
            .iter()
            .find(|(old, _)| *old == entry.as_str())
            .map(|(_, new)| *new)
            .unwrap_or(entry.as_str());
        if let Some(fam) = TOOL_FAMILIES.iter().find(|fam| fam.id == resolved) {
            for name in fam.rust_names {
                expanded.insert((*name).to_string());
            }
            continue;
        }

        if TOOL_FAMILIES
            .iter()
            .flat_map(|fam| fam.rust_names.iter().copied())
            .any(|name| name == entry)
        {
            expanded.insert(entry.clone());
        }
    }
    expanded
}

/// The user's saved tool choices: the switches turned on and the switches
/// turned off in Settings → Tools (or seeded by onboarding).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ToolSelection {
    pub(crate) enabled: Vec<String>,
    pub(crate) disabled: Vec<String>,
}

impl ToolSelection {
    /// Reads the saved selection from app state. `config.browser.enabled`
    /// counts as turning the browser family on, unless the user turned it off.
    pub(crate) fn load(config: &crate::config::Config) -> Self {
        let tasks = match crate::desktop::app_state::load_stored_app_state(config) {
            Ok(stored) => stored.onboarding_tasks.unwrap_or_default(),
            Err(e) => {
                log::warn!("[tool-filter] failed to load app state for tool filtering: {e}");
                Default::default()
            }
        };
        let mut selection = Self {
            enabled: tasks.enabled_tools,
            disabled: tasks.disabled_tools,
        };
        if config.browser.enabled && selection.is_configured() {
            selection
                .enabled
                .extend(["browser".to_string(), "browser_open".to_string()]);
        }
        selection
    }

    /// `false` until the user (or onboarding) has saved a selection.
    pub(crate) fn is_configured(&self) -> bool {
        !self.enabled.is_empty() || !self.disabled.is_empty()
    }

    /// Stable text form for comparing two selections.
    pub(crate) fn signature(&self) -> String {
        let mut enabled = self.enabled.clone();
        let mut disabled = self.disabled.clone();
        enabled.sort();
        enabled.dedup();
        disabled.sort();
        disabled.dedup();
        format!("on={};off={}", enabled.join(","), disabled.join(","))
    }
}

/// Retain only the tools the saved selection allows.
///
/// With no saved selection the filter is a no-op. Otherwise, for each
/// filterable tool: a switched-off family is removed, a switched-on family is
/// kept, and a family the selection does not mention falls back to its
/// default, so a default-ON family added after the selection was saved stays
/// available while a default-OFF family stays opt-in. Tools outside every
/// family are always kept.
pub(crate) fn filter_tools_by_user_preference(
    tools: &mut Vec<Box<dyn tinytools::Tool>>,
    selection: &ToolSelection,
) {
    if !selection.is_configured() {
        return;
    }

    let filterable = all_filterable_tool_names();
    let allowed = expand_enabled_tool_names(&selection.enabled);
    let denied = expand_enabled_tool_names(&selection.disabled);

    let before = tools.len();
    tools.retain(|tool| {
        let name = tool.name();
        if !filterable.contains(name) {
            return true;
        }
        if denied.contains(name) {
            return false;
        }
        if allowed.contains(name) {
            return true;
        }
        family_for_rust_name(name).is_some_and(|fam| fam.default_enabled)
    });
    let after = tools.len();

    if before != after {
        log::debug!(
            "[tool-filter] filtered tools by user preference: {} → {} tools ({} removed)",
            before,
            after,
            before - after
        );
    }
}

#[cfg(test)]
#[path = "user_filter_tests.rs"]
mod tests;
