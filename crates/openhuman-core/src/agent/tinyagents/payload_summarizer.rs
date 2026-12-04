//! The model behind TinyJuice's tool-output summary.
//!
//! When a tool returns a huge payload — a Composio action dumping 200 KB of
//! JSON, a long web page, a multi-thousand-line log — TinyJuice's summary
//! stage decides whether it is worth summarizing, writes the extraction
//! prompt (including the caller's `summary_focus`), caches and breaker-guards
//! the result, and keeps the original recoverable. What it cannot do is call a
//! model: that is the host's, and it has to run under the turn that made the
//! tool call so it inherits the turn's model, cancellation, thread and
//! lineage.
//!
//! [`DynPayloadSummarizer`] is that seam. `ToolOutputMiddleware` asks it to
//! [`prepare`](tinyagents_harness::summarization::payload_summarizer::PayloadSummarizer::prepare) a call bound to the current turn,
//! registers it with [`crate::inference::tokenjuice::generate`], and sends the
//! ticket's token with the result. TinyJuice calls back through
//! `MlHost.Generate` only if it decides to summarize.
//!
//! Only the orchestrator session gets one
//! ([`crate::agent::session_host::builder::AgentBuilder`] checks
//! `agent_id == "orchestrator"`); every other agent's results are compacted
//! without a summary.

use std::sync::Arc;

use anyhow::{anyhow, Result};
use tinyagents_harness::context::RunContext;
use tinyagents_harness::summarization::payload_summarizer::{
    run_unary_summary, summary_child_config, PayloadSummarizer as HarnessPayloadSummarizer,
};
use tinyagents_orchestration::subagent::{subagent_framing, SubagentRole};
use tracing::debug;

use crate::agent::subagent_host;
use crate::agent::tinyagents::host::OpenHumanRunContext;
use crate::agent_registry::host_definition::AgentDefinition;
use {
    crate::inference::tokenjuice::generate::PreparedGenerate, tinyjuice_bus::wire::GenerateRequest,
};

/// The host's payload-summary seam: the harness contract
/// ([`HarnessPayloadSummarizer`]) bound to OpenHuman's turn context, the
/// prepared call TinyJuice drives and `anyhow` errors.
///
/// Public because it is an embedder seam: the default implementation runs the
/// `summarizer` agent definition's model, and a host that routes models its own
/// way supplies its own. The prompt is not part of this — TinyJuice writes it
/// and sends it in the [`GenerateRequest`].
pub type DynPayloadSummarizer = dyn HarnessPayloadSummarizer<
    OpenHumanRunContext,
    Prepared = PreparedGenerate,
    Error = anyhow::Error,
>;

/// The output cap a TinyJuice payload summary defaults to when the
/// `summarizer` agent definition does not set `max_turn_output_tokens`.
///
/// Without this the summarizer inherits `AGENT_TURN_MAX_OUTPUT_TOKENS` — the
/// full turn budget — and generates 2–4k-token summaries at ~120 tok/s, which
/// blocks the agent turn for 15–30s on every oversized tool result (#6801).
/// A summary the next step needs to choose a tool fits well inside 1024
/// tokens; a host that wants more can still set `max_turn_output_tokens` on
/// the `summarizer` agent definition.
pub(crate) const DEFAULT_SUMMARIZER_MAX_OUTPUT_TOKENS: u32 = 1024;

/// The output cap the payload summary runs with: the definition's own
/// `max_turn_output_tokens`, else the bounded
/// [`DEFAULT_SUMMARIZER_MAX_OUTPUT_TOKENS`] (#6801).
fn summarizer_output_cap(definition: &AgentDefinition) -> u32 {
    definition
        .max_turn_output_tokens
        .unwrap_or(DEFAULT_SUMMARIZER_MAX_OUTPUT_TOKENS)
}

/// Decorates a model so every request asks the adapter to skip reasoning.
///
/// The payload summary is a one-shot extraction whose only consumer is the next
/// agent step: thinking is pure latency on it. Measured on #6801, a
/// thinking-tuned summarizer spent 34% of its output on reasoning tokens and
/// 15–30s per large tool result at ~120 tok/s. The wrapper stamps the
/// provider-neutral `without_reasoning` metadata on each request, which
/// managed/OpenAI adapters map to their wire extension; other adapters keep
/// whatever they sent before.
struct ReasoningOffModel {
    inner: Arc<dyn tinyinference_llm::model::ChatModel<()>>,
}

#[async_trait::async_trait]
impl tinyinference_llm::model::ChatModel<()> for ReasoningOffModel {
    fn profile(&self) -> Option<&tinyinference_llm::model::ModelProfile> {
        self.inner.profile()
    }

    fn supports_input(
        &self,
        modality: tinyinference_llm::model::InputModality,
        mime_type: &str,
        source: tinyinference_llm::model::InputSource,
    ) -> bool {
        self.inner.supports_input(modality, mime_type, source)
    }

    fn cache_identity(&self) -> Option<String> {
        self.inner.cache_identity()
    }

    fn tracks_physical_attempts(&self) -> bool {
        self.inner.tracks_physical_attempts()
    }

    fn has_pre_invocation_admission_gate(&self) -> bool {
        self.inner.has_pre_invocation_admission_gate()
    }

    async fn invoke(
        &self,
        state: &(),
        request: tinyinference_llm::model::ModelRequest,
    ) -> tinyinference_llm::Result<tinyinference_llm::model::ModelResponse> {
        self.inner
            .invoke(state, tinyinference_llm::model::without_reasoning(request))
            .await
    }

    async fn stream(
        &self,
        state: &(),
        request: tinyinference_llm::model::ModelRequest,
    ) -> tinyinference_llm::Result<tinyinference_llm::model::ModelStream> {
        self.inner
            .stream(state, tinyinference_llm::model::without_reasoning(request))
            .await
    }
}

/// Runs the `summarizer` agent definition's model as a unary child of the turn.
pub struct SubagentPayloadSummarizer {
    definition: AgentDefinition,
}

impl SubagentPayloadSummarizer {
    /// `definition` supplies the model hint, temperature and iteration limits.
    pub fn new(definition: AgentDefinition) -> Self {
        Self { definition }
    }
}

/// The summary's child context, derived without rebuilding any of the parent's
/// live capabilities. This pairs TinyAgents' canonical `RunContext::child` with
/// OpenHuman's host-state `child` rule, so the call keeps the parent's
/// cancellation, workspace, stores, events, thread and lineage while its route
/// and usage observations stay its own.
pub(crate) fn unary_child_context(
    parent_ctx: &RunContext<OpenHumanRunContext>,
    agent_id: &str,
    max_iterations: usize,
    max_output_tokens: u32,
) -> tinyagents_harness::Result<RunContext<OpenHumanRunContext>> {
    let child_config =
        summary_child_config(parent_ctx, agent_id, max_iterations, max_output_tokens);
    let child_data = parent_ctx
        .data
        .child()
        .with_cancellation(parent_ctx.cancellation.clone());
    let mut child = parent_ctx.child(child_config, child_data)?;
    // TinyAgents links the child's token to the parent's; point the host
    // carrier at that same linked token so host tools observe the child scope
    // (parent cancel cascades down, child cancel leaves the parent running).
    child.data.cancellation = child.cancellation.clone();
    Ok(child)
}

impl HarnessPayloadSummarizer<OpenHumanRunContext> for SubagentPayloadSummarizer {
    type Prepared = PreparedGenerate;
    type Error = anyhow::Error;

    fn prepare(&self, parent_ctx: &RunContext<OpenHumanRunContext>) -> Result<PreparedGenerate> {
        let parent =
            parent_ctx.data.parent.clone().ok_or_else(|| {
                anyhow!("payload summarizer needs the turn's ParentExecutionContext")
            })?;
        let definition = self.definition.clone();
        let thread_id = parent_ctx.data.thread_id.clone();
        let max_output_tokens = summarizer_output_cap(&definition);
        let child_context = unary_child_context(
            parent_ctx,
            &definition.id,
            definition.max_iterations,
            max_output_tokens,
        )?;
        let summary_depth = child_context.depth();
        debug!(
            agent = %definition.id,
            parent_depth = parent_ctx.depth(),
            "[payload_summarizer] prepared a summary call under the parent turn"
        );

        let dispatch = parent_ctx.data.dispatch_ctx();
        Ok(Box::new(move |request: GenerateRequest| {
            let dispatch = dispatch.clone();
            Box::pin(async move {
                let config_loaded = crate::config::ops::load_current_or_init(&dispatch).await;
                let (source, model) = subagent_host::resolve_subagent_source(
                    &definition.model,
                    &definition.id,
                    config_loaded.as_ref().ok(),
                    parent.turn_model_source.clone(),
                    parent.model_name.clone(),
                    false,
                    None,
                    definition.temperature,
                )
                .await;
                let max_output_tokens = request.max_output_tokens.min(max_output_tokens).max(1);
                let framing = subagent_framing(SubagentRole::Leaf, summary_depth, &request.prompt);
                let system_prompt = format!("{}\n\n{framing}", request.system.trim_end());

                let provider_model = tinyinference_llm::model::MaxTokensModel::new(
                    source
                        .build_summarizer(&model, definition.temperature, thread_id.as_deref())
                        .await?,
                    max_output_tokens,
                );
                let provider_model: Arc<dyn tinyinference_llm::model::ChatModel<()>> =
                    Arc::new(ReasoningOffModel {
                        inner: Arc::new(provider_model),
                    });
                let provider_model = if child_context.data.model_budget.is_some()
                    || child_context.data.dispatch_admission.is_some()
                {
                    let monetary_budget = child_context.data.model_budget.as_ref().map(|budget| {
                        tinyagents_harness::cost::ModelBudget::new(
                            budget.ledger.clone(),
                            budget.call,
                        )
                    });
                    Arc::new(tinyagents_harness::cost::ControlledChatModel::new(
                        provider_model,
                        tinyagents_harness::cost::DispatchModelOptions::new()
                            .monetary_budget(monetary_budget)
                            .admission(child_context.data.dispatch_admission.clone()),
                    ))
                } else {
                    provider_model
                };
                // Unary, never streaming: a streaming child would publish the
                // internal summary to the user as parent `TextDelta`s.
                Ok(run_unary_summary(
                    child_context,
                    &model,
                    provider_model,
                    definition.max_iterations,
                    system_prompt,
                    request.prompt,
                )
                .await?)
            })
        }))
    }
}

#[cfg(test)]
#[path = "payload_summarizer_tests.rs"]
mod tests;
