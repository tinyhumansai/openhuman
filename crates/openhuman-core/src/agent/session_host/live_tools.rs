//! The tool surface a live voice session runs with.
//!
//! A live session borrows its tools from an ordinary session host so a spoken
//! request reaches exactly what a typed one on the same agent would: the same
//! registry, the same visible (policy-allowed) names and the same fail-closed
//! tool policy. See `agent::tinyagents::live_harness`.

use std::sync::Arc;

use crate::agent::session_host::types::OpenHumanSessionHost;
use crate::agent::tinyagents::live_harness::LiveToolSurface;
use crate::agent::tinyagents::ToolPolicyEnforcement;

impl OpenHumanSessionHost {
    /// The durable tools, the visible names and the tool policy of this
    /// session, for a live voice session. Synthesised delegation tools are
    /// left out: a delegate needs the parent turn's execution context, which a
    /// live session (no model loop on this side) does not have.
    pub(crate) fn live_tool_surface(&self) -> LiveToolSurface {
        let allowed = self
            .visible_tool_names
            .iter()
            .filter(|name| self.tools.iter().any(|tool| tool.name() == name.as_str()))
            .cloned()
            .collect();
        LiveToolSurface {
            tool_hooks: self.host_env.hooks.tool_hooks().to_vec(),
            tool_sets: vec![Arc::clone(&self.tools)],
            allowed,
            tool_policy: Some(ToolPolicyEnforcement {
                policy: self.tool_policy.clone(),
                session: self.tool_policy_session.clone(),
                agent_definition_id: self.agent_definition_id.clone(),
                channel: self.event_channel.clone(),
            }),
            has_thread: self.thread_id.is_some(),
            dispatch: crate::core::runtime::DispatchCtx::from_weak(self.host_env.core.as_ref()),
            security_policy: self.live_security_policy(),
            config: self.runtime_config.clone(),
            agent_id: self.agent_definition_id.clone(),
        }
    }
}

impl OpenHumanSessionHost {
    /// The policy this session's tools were built with, so the gate's answers
    /// reach the tools. A host with none recorded uses its hosted base's, or
    /// one rebuilt from the same settings, so the tier still binds.
    fn live_security_policy(&self) -> Arc<crate::security::SecurityPolicy> {
        if let Some(policy) = &self.tools_security_policy {
            return Arc::clone(policy);
        }
        match &self.hosted_base {
            Some(base) => Arc::clone(&base.security_policy),
            None => policy_from_settings(self.runtime_config.as_deref()),
        }
    }
}

/// The policy for a session with no recorded one, rebuilt from its settings
/// (the defaults when it has none).
fn policy_from_settings(
    config: Option<&crate::config::Config>,
) -> Arc<crate::security::SecurityPolicy> {
    tracing::warn!("[voice-live] no hosted base: live tools use a policy rebuilt from settings");
    let default;
    let config = match config {
        Some(config) => config,
        None => {
            default = crate::config::Config::default();
            &default
        }
    };
    Arc::new(crate::security::SecurityPolicy::from_config(
        &config.autonomy,
        &config.workspace_dir,
        &config.action_dir,
    ))
}

#[cfg(test)]
#[path = "live_tools_tests.rs"]
mod tests;
