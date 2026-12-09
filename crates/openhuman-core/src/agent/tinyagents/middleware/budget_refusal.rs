//! `[[cost.budgets]]` admission for turns that run without a host bundle.
//!
//! A hosted root turn reaches [`OpenHumanBudgetGate`] through the harness's
//! host binding. Sub-agent, channel and triage turns have no binding, so this
//! middleware asks the same gate before each of their model calls.

use std::sync::Arc;

use async_trait::async_trait;
use tinyagents_harness::context::RunContext;
use tinyagents_harness::error::Result as TaResult;
use tinyagents_harness::host::budget_gate::{BudgetGate, CallEstimate};
use tinyagents_harness::middleware::Middleware;
use tinyinference_llm::model::ModelRequest;

use crate::agent::tinyagents::host::{OpenHumanBudgetGate, OpenHumanRunContext};

pub(crate) struct BudgetRefusalMiddleware {
    gate: Arc<OpenHumanBudgetGate>,
    agent_id: Option<String>,
    fallback_model: String,
}

impl BudgetRefusalMiddleware {
    pub(crate) fn new(
        gate: Arc<OpenHumanBudgetGate>,
        agent_id: Option<String>,
        fallback_model: String,
    ) -> Self {
        Self {
            gate,
            agent_id,
            fallback_model,
        }
    }
}

#[async_trait]
impl Middleware<(), OpenHumanRunContext> for BudgetRefusalMiddleware {
    fn name(&self) -> &str {
        "budget_refusal"
    }

    async fn before_model(
        &self,
        context: &mut RunContext<OpenHumanRunContext>,
        _state: &(),
        request: &mut ModelRequest,
    ) -> TaResult<()> {
        let mut estimate = CallEstimate::new(
            request
                .model
                .clone()
                .unwrap_or_else(|| self.fallback_model.clone()),
            tinyagents_harness::token_estimation::estimate_slice_tokens(&request.messages),
            u64::from(request.max_tokens.unwrap_or_default()),
        )
        .with_tool_count(request.tools.len());
        // Without a harness thread the gate keeps the thread it derives from
        // the turn's origin (a channel conversation's history key, or none).
        if let Some(thread) = context.thread_id() {
            estimate = estimate.with_thread(thread.clone());
        }
        estimate.agent_id = self.agent_id.clone();
        self.gate.acquire(&estimate).await.map(drop)
    }
}
