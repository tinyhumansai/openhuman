use super::*;
use tinyagents_harness::host::security_gate::{ContentOrigin, ScreenOutcome};

pub(crate) trait NativeSecurityGate: SecurityGate {
    fn take_audit_request_id(&self, call_id: &str) -> Option<String>;
}

impl NativeSecurityGate for OpenHumanSecurityGate {
    fn take_audit_request_id(&self, call_id: &str) -> Option<String> {
        OpenHumanSecurityGate::take_audit_request_id(self, call_id)
    }
}

pub(crate) struct NativeSubagentSecurityMiddleware<G = OpenHumanSecurityGate> {
    gate: Arc<G>,
    agent_id: String,
}

impl<G> NativeSubagentSecurityMiddleware<G> {
    pub(crate) fn new(gate: Arc<G>, agent_id: String) -> Self {
        Self { gate, agent_id }
    }
}

impl<G: NativeSecurityGate> NativeSubagentSecurityMiddleware<G> {
    async fn screen_output(
        &self,
        ctx: &tinyagents_harness::context::RunContext<OpenHumanRunContext>,
        mut result: tinytools::ToolResult,
    ) -> tinyagents_harness::error::Result<tinytools::ToolResult> {
        let rendered = result.output_for_llm(false);
        let screening = self.gate.screen_input(&rendered, ContentOrigin::Tool);
        match until_cancelled(ctx, screening).await? {
            Ok(ScreenOutcome::Pass) => {
                // A tool that prefers markdown gives the model its markdown
                // rendering, so that rendering is screened as well. When only
                // the markdown fails, the model gets the screened canonical text.
                let markdown = result.output_for_llm(true);
                if markdown != rendered {
                    let screening = self.gate.screen_input(&markdown, ContentOrigin::Tool);
                    match until_cancelled(ctx, screening).await? {
                        Ok(ScreenOutcome::Pass) => {}
                        Ok(_) => result.markdown_formatted = None,
                        Err(error) => result = withheld(&error),
                    }
                }
            }
            Ok(ScreenOutcome::Redacted(text)) => {
                result.content = vec![tinytools::ToolContent::Text { text }];
                result.markdown_formatted = None;
            }
            Ok(ScreenOutcome::Block { reason }) => {
                result = tinytools::ToolResult::error(reason);
            }
            Err(error) => result = withheld(&error),
        }
        Ok(result)
    }
}

fn withheld(error: &tinyagents_harness::error::TinyAgentsError) -> tinytools::ToolResult {
    tracing::error!(%error, "native child tool output screening failed closed");
    tinytools::ToolResult::error(
        "Tool output was withheld because the security check could not complete.",
    )
}

async fn until_cancelled<T>(
    ctx: &tinyagents_harness::context::RunContext<OpenHumanRunContext>,
    operation: impl std::future::Future<Output = T>,
) -> tinyagents_harness::error::Result<T> {
    tokio::select! {
        biased;
        _ = ctx.cancellation.cancelled() => {
            Err(tinyagents_harness::error::TinyAgentsError::Cancelled)
        }
        value = operation => Ok(value),
    }
}

#[async_trait]
impl<G: NativeSecurityGate + 'static> ToolMiddleware<(), OpenHumanRunContext>
    for NativeSubagentSecurityMiddleware<G>
{
    fn name(&self) -> &str {
        "openhuman_security_gate"
    }

    async fn wrap_tool(
        &self,
        ctx: &tinyagents_harness::context::RunContext<OpenHumanRunContext>,
        state: &(),
        call: tinyinference_llm::tool::ToolCall,
        next: ToolHandler<'_, (), OpenHumanRunContext>,
    ) -> tinyagents_harness::error::Result<MiddlewareToolOutcome> {
        let call_id = call.id.to_string();
        let request = ToolCallRequest::new(
            call.name.clone(),
            call.arguments.clone(),
            self.agent_id.clone(),
        )
        .with_call_id(call_id.clone());
        let decision = match until_cancelled(ctx, self.gate.authorize_tool(&request)).await? {
            Ok(decision) => decision,
            Err(error) => {
                tracing::error!(tool = %call.name, %error, "native child authorization failed closed");
                return Ok(tinytools::ToolResult::error(
                    "Tool authorization failed because the security check could not complete.",
                )
                .into());
            }
        };
        match decision {
            GateDecision::Allow | GateDecision::Prompted { approved: true } => {}
            GateDecision::Deny { reason } => {
                return Ok(tinytools::ToolResult::error(reason).into());
            }
            GateDecision::Prompted { approved: false } => {
                return Ok(tinytools::ToolResult::error("Approval was not granted.").into());
            }
        }

        let mut audit = self
            .gate
            .take_audit_request_id(&call_id)
            .map(NativeSecurityAudit::new);
        let result = next.run(ctx, state, call).await;
        if let Some(audit) = &mut audit {
            match &result {
                Ok(MiddlewareToolOutcome::Result(result)) if result.is_error => {
                    audit.record(
                        crate::security::approval::ExecutionOutcome::Failure,
                        Some(result.output()),
                    );
                }
                Ok(_) => audit.record(crate::security::approval::ExecutionOutcome::Success, None),
                Err(error) => audit.record(
                    crate::security::approval::ExecutionOutcome::Failure,
                    Some(error.to_string()),
                ),
            }
        }
        match result {
            Ok(MiddlewareToolOutcome::Result(result)) => {
                Ok(self.screen_output(ctx, result).await?.into())
            }
            other => other,
        }
    }
}

struct NativeSecurityAudit {
    request_id: String,
    recorded: bool,
}

impl NativeSecurityAudit {
    fn new(request_id: String) -> Self {
        Self {
            request_id,
            recorded: false,
        }
    }

    fn record(
        &mut self,
        execution: crate::security::approval::ExecutionOutcome,
        error: Option<String>,
    ) {
        if let Some(gate) = crate::security::approval::ApprovalGate::try_global() {
            gate.record_execution(&self.request_id, execution, error.as_deref());
        }
        self.recorded = true;
    }
}

impl Drop for NativeSecurityAudit {
    fn drop(&mut self) {
        if !self.recorded {
            self.record(
                crate::security::approval::ExecutionOutcome::Aborted,
                Some("tool execution ended before reporting a result".to_string()),
            );
        }
    }
}

#[cfg(test)]
#[path = "turn_native_security_tests.rs"]
mod tests;
