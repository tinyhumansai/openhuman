//! Browser task calls: started only by turns allowed to run a task, and
//! followed or cancelled only by the conversation that started it.

use super::task_actions::{approve_task_run, required, task_inputs};
use super::{task_owner, BrowserTool};
use crate::core::runtime::turn_origin::AgentTurnOrigin;
use serde_json::Value;
use tinycomputer_bus::agent::{ContinueTaskRequest, TaskId};

impl BrowserTool {
    /// The conversation's pooled-session key; for a run without a thread, the
    /// automation that started it within this agent scope; otherwise this
    /// tool's own key, so other threadless runs never share an owner.
    pub(super) fn owner_key(&self, origin: Option<&AgentTurnOrigin>) -> String {
        let thread = self.thread_key.lock().ok().and_then(|key| key.clone());
        thread
            .or_else(|| match origin {
                Some(AgentTurnOrigin::TrustedAutomation { job_id, .. }) => {
                    let scope = crate::core::runtime::agent_scope_dir(self.client.config());
                    Some(format!("automation:{}:{job_id}", scope.display()))
                }
                _ => None,
            })
            .unwrap_or_else(|| self.instance_key.clone())
    }

    fn owned_task(&self, args: &Value, origin: Option<&AgentTurnOrigin>) -> anyhow::Result<TaskId> {
        let id = TaskId::new(required(args, "task_id")?);
        if !task_owner::owns(&id, &self.owner_key(origin)) {
            tracing::debug!(
                "[tool.browser] task call refused: task not started in this conversation"
            );
            anyhow::bail!("No browser task '{id}' in this conversation");
        }
        Ok(id)
    }

    pub(super) async fn task(
        &self,
        args: &Value,
        origin: Option<&AgentTurnOrigin>,
    ) -> anyhow::Result<Value> {
        approve_task_run(args, &self.client.config().browser, origin)?;
        let owner = self.owner_key(origin);
        let mut goal = required(args, "goal")?.to_owned();
        let site = args["url"]
            .as_str()
            .and_then(crate::modules::site_memory_host::site_of);
        let origins = match args["url"].as_str().filter(|url| !url.trim().is_empty()) {
            Some(url) => {
                self.client.check_url(url)?;
                goal = format!("Start at {url}. {goal}");
                self.client
                    .explicit_origin(url)?
                    .map_or_else(|| self.client.task_origins(), |origin| vec![origin])
            }
            None => self.client.task_origins(),
        };
        let facts = task_inputs(args)?;
        let flow = match args.get("flow").filter(|flow| !flow.is_null()) {
            Some(flow) => Some(
                serde_json::from_value::<tinycomputer_bus::Flow>(flow.clone())
                    .map_err(|error| anyhow::anyhow!("Invalid flow: {error}"))?,
            ),
            None => None,
        };
        let task = crate::modules::browser_task::BrowserTask {
            goal,
            facts,
            origins,
            max_actions: u32::try_from(self.max_steps).unwrap_or(u32::MAX),
            flow,
            site,
        };
        // The browser this conversation keeps open holds the persistent
        // profile, which the task's own browser needs: it is let go first.
        if self.client.config().browser.profile_mode == "persistent" {
            if let Err(error) = self.close().await {
                tracing::debug!(
                    error = %error,
                    "[tool.browser] could not close this conversation's browser before a task"
                );
            }
        }
        let view = crate::modules::browser_task::start(self.client.config(), &task)
            .await
            .map_err(anyhow::Error::msg)?;
        task_owner::claim(&view.id, &owner);
        self.report(view).await
    }

    /// Answer a paused task (inputs, a free-text answer) or keep following a
    /// running one.
    pub(super) async fn task_continue(
        &self,
        args: &Value,
        origin: Option<&AgentTurnOrigin>,
    ) -> anyhow::Result<Value> {
        approve_task_run(args, &self.client.config().browser, origin)?;
        let id = self.owned_task(args, origin)?;
        let inputs = task_inputs(args)?;
        let answer = args["answer"].as_str().map(str::to_owned);
        let view = if inputs.is_empty() && answer.is_none() {
            crate::modules::browser_task::wait(self.client.config(), id).await
        } else {
            crate::modules::browser_task::resume(
                self.client.config(),
                ContinueTaskRequest {
                    id,
                    inputs,
                    answer,
                    ..ContinueTaskRequest::default()
                },
            )
            .await
        }
        .map_err(anyhow::Error::msg)?;
        self.report(view).await
    }

    pub(super) async fn task_cancel(
        &self,
        args: &Value,
        origin: Option<&AgentTurnOrigin>,
    ) -> anyhow::Result<Value> {
        let id = self.owned_task(args, origin)?;
        *self.pending.lock().await = None;
        let view = crate::modules::browser_task::cancel(self.client.config(), id)
            .await
            .map_err(anyhow::Error::msg)?;
        task_owner::release(&view.id);
        Ok(serde_json::to_value(view)?)
    }
}
