//! Whole-tool grants kept in step with the `autonomy.auto_approve` list.

use super::engine::Variant;
use super::gate::ApprovalGate;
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
                tracing::debug!(
                    tool = entry.tool.as_str(),
                    "[approval:tool_grants] whole-tool grant revoked"
                );
            }
        }
        Ok(())
    }

    /// Record a standard-scope whole-tool grant for every tool in `tools`. A
    /// tool the engine does not accept is logged and skipped.
    pub(crate) fn grant_tool_grants(&self, ctx: &DispatchCtx, tools: &[String]) {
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
            match self.grant_tool_trust(&tenant, Variant::Standard, tool) {
                Ok(()) => tracing::debug!(
                    tool = tool.as_str(),
                    "[approval:tool_grants] whole-tool grant recorded"
                ),
                Err(error) => tracing::warn!(
                    tool = tool.as_str(),
                    error = %error,
                    "[approval:tool_grants] whole-tool grant not recorded"
                ),
            }
        }
    }
}

#[cfg(test)]
#[path = "gate_tool_grants_tests.rs"]
mod tests;
