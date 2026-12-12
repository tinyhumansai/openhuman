//! Whole-tool grants kept in step with the `autonomy.auto_approve` list.

use std::sync::Arc;

use super::engine::Variant;
use super::gate::ApprovalGate;
use crate::config::Config;
use crate::core::runtime::DispatchCtx;

/// A build without the TinySecurity module holds no grants.
const HOLDS_GRANTS: bool = cfg!(any(feature = "security-module", test));

impl ApprovalGate {
    /// Revoke the standard-scope whole-tool grant of every tool in `tools`.
    pub(crate) fn revoke_tool_grants_by_name(
        &self,
        ctx: &DispatchCtx,
        tools: &[String],
    ) -> anyhow::Result<()> {
        if !HOLDS_GRANTS {
            return Ok(());
        }
        for entry in self.list_tool_trust(ctx)? {
            if tools.contains(&entry.tool) {
                self.revoke_tool_trust_by_id(ctx, &entry.request_id)?;
            }
        }
        Ok(())
    }

    /// Record a standard-scope whole-tool grant for every tool in `tools`. A
    /// tool the engine does not accept is logged and skipped.
    pub(crate) fn grant_tools(&self, ctx: &DispatchCtx, tools: &[String]) {
        self.grant_tools_for(ctx, self.config_snapshot(), tools);
    }

    /// [`Self::grant_tools`] in `profile`, the profile whose settings listed
    /// them, even if the active profile changes before the grants are saved.
    pub(crate) fn grant_tools_for(
        &self,
        ctx: &DispatchCtx,
        profile: Arc<Config>,
        tools: &[String],
    ) {
        if !HOLDS_GRANTS {
            return;
        }
        let tenant = match ctx.tenant() {
            Ok(tenant) => tenant,
            Err(error) => {
                tracing::warn!(error = %error, "[approval:tool_grants] no tenant to grant under");
                return;
            }
        };
        for tool in tools {
            let granted =
                self.grant_tool_trust_for(Arc::clone(&profile), &tenant, Variant::Standard, tool);
            if let Err(error) = granted {
                tracing::warn!(
                    tool = tool.as_str(),
                    error = %error,
                    "[approval:tool_grants] whole-tool grant not recorded"
                );
            }
        }
    }

    /// [`Self::grant_tool_trust`] in `profile` rather than the active profile.
    pub(crate) fn grant_tool_trust_for(
        &self,
        profile: Arc<Config>,
        tenant: &crate::core::runtime::Tenant,
        variant: Variant,
        tool: &str,
    ) -> anyhow::Result<()> {
        let tenant = tenant.clone();
        let tool = tool.to_owned();
        self.run_engine(|engine| async move {
            engine
                .grant_tool_trust_in(&profile, &tenant, variant, &tool)
                .await
        })?
        .map_err(|error| anyhow::anyhow!("could not save the whole-tool grant: {error}"))
    }
}

#[cfg(test)]
#[path = "gate_tool_grants_tests.rs"]
mod tests;
