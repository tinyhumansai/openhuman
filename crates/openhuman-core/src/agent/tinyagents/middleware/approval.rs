//! [`ApprovalSecurityMiddleware`]: route external-effect tool calls through
//! OpenHuman's human-in-the-loop approval gate at the tool boundary.

use crate::core::runtime::DispatchCtx;
use std::sync::Arc;

use async_trait::async_trait;

use tinyagents_harness::context::RunContext;
use tinyagents_harness::middleware::{
    ApprovalExecutionOutcome, ApprovalResolution, ApprovalResolver,
};
use tinyinference_llm::tool::ToolCall as TaToolCall;
use tinytools::ToolResult as TaToolResult;

use crate::security::approval::{approval_target, ApprovalGate, ExecutionOutcome, GateOutcome};
use tinytools::Tool;

pub(super) fn approval_resolution_without_gate(
    state: Option<crate::security::approval::gate::ApprovalGateBootState>,
    origin_requires_approval: bool,
) -> ApprovalResolution {
    if !origin_requires_approval && state.is_some_and(|state| state.disabled_by_env) {
        ApprovalResolution::Allow { ticket: None }
    } else {
        ApprovalResolution::Deny {
            reason: "Approval unavailable; external-effect tool was denied.".to_string(),
        }
    }
}

pub(crate) struct ApprovalSecurityMiddleware {
    /// The same `Arc`-shared tool sets the runner registers, used to resolve a
    /// call's OpenHuman `Tool` by name so `external_effect_with_args` can gate.
    tool_sets: Vec<Arc<Vec<Box<dyn Tool>>>>,
}

impl ApprovalSecurityMiddleware {
    /// Build the middleware over the runner's shared tool sets.
    pub(crate) fn new(tool_sets: Vec<Arc<Vec<Box<dyn Tool>>>>) -> Self {
        Self { tool_sets }
    }

    pub(crate) async fn requires_approval(
        &self,
        dispatch: &DispatchCtx,
        name: &str,
        args: &serde_json::Value,
    ) -> bool {
        let Some(tool) = self
            .tool_sets
            .iter()
            .flat_map(|set| set.iter())
            .find(|tool| tool.name() == name)
        else {
            return false;
        };
        if crate::agent::tinyagents::host::security_gate::strict_origin_parks(
            dispatch,
            tool.as_ref(),
            name,
            args,
        ) {
            return true;
        }
        if !tool.external_effect_with_args(args) {
            return false;
        }
        #[cfg(feature = "modules")]
        {
            !crate::desktop::control::approvals_disabled_for(dispatch, tool.as_ref()).await
        }
        #[cfg(not(feature = "modules"))]
        true
    }

    /// Resolve one call against an explicit gate. Tests and embedded runners
    /// use this to preserve the turn's approval routing context without
    /// installing a process-global gate.
    pub(crate) async fn resolve_on(
        &self,
        gate: &ApprovalGate,
        ctx: &RunContext<crate::agent::tinyagents::host::OpenHumanRunContext>,
        call: &TaToolCall,
    ) -> ApprovalResolution {
        let target = approval_target(&call.name, &call.arguments);
        tracing::debug!(
            tool = %call.name,
            approval_name = %target.identity,
            "[tinyagents::mw] routing external-effect tool through approval gate"
        );
        let (outcome, request_id) = gate
            .intercept_audited_for_call(
                &ctx.data.approval,
                &target.identity,
                &target.summary,
                call.arguments.clone(),
                (!call.id.trim().is_empty()).then_some(call.id.as_str()),
            )
            .await;
        match outcome {
            GateOutcome::Deny { reason } => ApprovalResolution::Deny { reason },
            GateOutcome::Allow => ApprovalResolution::Allow { ticket: request_id },
        }
    }

    /// Persist the engine's terminal result through the explicit gate used for
    /// the call. The harness cannot retract a completed tool result, so a
    /// failed required audit write is latched for subsequent admissions.
    pub(crate) fn record_terminal_on(
        gate: &ApprovalGate,
        ticket: &str,
        outcome: ApprovalExecutionOutcome<'_>,
    ) {
        let (execution, error) = match outcome {
            ApprovalExecutionOutcome::Result(result) if result.is_error => {
                (ExecutionOutcome::Failure, Some(result.output()))
            }
            ApprovalExecutionOutcome::Result(_) => (ExecutionOutcome::Success, None),
            ApprovalExecutionOutcome::Failed(_) => (ExecutionOutcome::Failure, None),
            ApprovalExecutionOutcome::Cancelled(_)
            | ApprovalExecutionOutcome::Control(_)
            | ApprovalExecutionOutcome::Abandoned => (ExecutionOutcome::Aborted, None),
            _ => (ExecutionOutcome::Aborted, None),
        };
        let _ = gate.record_execution_required(ticket, execution, error.as_deref());
    }
}

/// Host side of the harness approval seam: the tool-set lookup, the global
/// [`ApprovalGate`] hookup and the terminal audit row. The harness
/// `ApprovalGateMiddleware` drives it (see `turn_middleware`).
#[async_trait]
impl ApprovalResolver<crate::agent::tinyagents::host::OpenHumanRunContext>
    for ApprovalSecurityMiddleware
{
    async fn requires_approval(
        &self,
        ctx: &RunContext<crate::agent::tinyagents::host::OpenHumanRunContext>,
        call: &TaToolCall,
    ) -> bool {
        // Resolve up front so no tool borrow is held across the approval await.
        let required = self
            .requires_approval(&ctx.data.dispatch_ctx(), &call.name, &call.arguments)
            .await;
        tracing::debug!(
            tool = %call.name,
            requires_approval = required,
            "[tinyagents::mw] checking tool for approval"
        );
        required
    }

    async fn resolve(
        &self,
        ctx: &RunContext<crate::agent::tinyagents::host::OpenHumanRunContext>,
        call: &TaToolCall,
    ) -> ApprovalResolution {
        let Some(gate) = ApprovalGate::try_global() else {
            let resolution = approval_resolution_without_gate(
                crate::security::approval::gate::try_boot_state(),
                crate::agent::tinyagents::host::security_gate::origin_requires_approval(
                    &ctx.data.dispatch_ctx(),
                ),
            );
            if matches!(resolution, ApprovalResolution::Allow { .. }) {
                tracing::info!(
                    tool = %call.name,
                    "[tinyagents::mw] approval gate explicitly disabled by operator"
                );
                return resolution;
            }
            tracing::error!(
                tool = %call.name,
                "[tinyagents::mw] approval gate unavailable; denying external-effect tool"
            );
            return resolution;
        };
        let resolution = self.resolve_on(&gate, ctx, call).await;
        if let ApprovalResolution::Deny { reason } = &resolution {
            tracing::warn!(
                tool = %call.name,
                reason = %reason,
                "[tinyagents::mw] approval gate denied tool call"
            );
        }
        resolution
    }

    /// Record the terminal audit row for an approved external-effect call
    /// (idempotent; a no-op when the id is unknown).
    fn record(&self, ticket: &str, result: &TaToolResult) {
        if let Some(gate) = ApprovalGate::try_global() {
            let exec = if result.is_error {
                ExecutionOutcome::Failure
            } else {
                ExecutionOutcome::Success
            };
            let error = result.is_error.then(|| result.output());
            gate.record_execution(ticket, exec, error.as_deref());
        }
    }
}
