//! A scripted [`ApprovalEngine`] for the tests of what the gate does with the
//! engine's answers (parking, routing, events, expiry handling) without loading
//! the native module.
//!
//! It keeps the lifecycle the module defines in memory: a request is pending, a
//! person approves or denies it, an approval is reserved once and its outcome
//! recorded, a request past its window expires. It applies the user's posture the
//! way the module does (auto-approve everything, a tool grant, a flow grant),
//! imports the legacy `auto_approve` list once as tool grants as the native
//! engine does, and records what the gate asked, so a test can pin what was
//! sent. It is not the module: the module-backed tests in
//! `native/engine_tests.rs` are not compiled today, so nothing here is checked
//! against the module's own answers.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;

use super::engine::{
    ApprovalEngine, CallOrigin, CheckInput, Checked, Choice, Decided, Delivery, EngineError,
    Posture, PromptSurface, Sealed, Variant,
};
use super::types::{ApprovalAuditEntry, ApprovalDecision, ExecutionOutcome};
use crate::core::runtime::Tenant;

/// What the gate handed the engine for one call.
#[derive(Clone, Debug)]
pub(crate) struct Seen {
    pub(crate) tenant: Tenant,
    pub(crate) variant: Variant,
    pub(crate) posture: Posture,
    pub(crate) legacy_tool_grants: Vec<String>,
    pub(crate) call_id: String,
    pub(crate) tool: String,
    pub(crate) args: serde_json::Value,
    pub(crate) thread: Option<String>,
    pub(crate) flow: Option<String>,
    pub(crate) origin: CallOrigin,
    pub(crate) ttl: Option<Duration>,
}

/// Where a stubbed request is in its life.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Pending,
    Approved,
    Denied,
    Expired,
    Cancelled,
    Reserved,
    Executed(ExecutionOutcome),
}

#[derive(Clone, Debug)]
struct Row {
    tool: String,
    state: State,
    created_ms: u64,
    expires_ms: u64,
    decided_ms: Option<u64>,
    label: Option<String>,
    attribution: Option<&'static str>,
}

/// The scripted engine.
#[derive(Default)]
pub(crate) struct StubEngine {
    rows: Mutex<HashMap<String, Row>>,
    seen: Mutex<Vec<Seen>>,
    refuse: AtomicBool,
    fail_reserve: AtomicBool,
    fail_record_execution: AtomicBool,
    always_pending: AtomicBool,
    /// Park `check` after the prompt was delivered, and `decide` before it
    /// answers, so a test can drop the caller while either is in flight.
    hold_after_delivery: AtomicBool,
    hold_decides: AtomicBool,
    /// Make `decide` and `cancel` wait for this signal, as the native engine
    /// waits for the parked call's check to release its subject's stream.
    decide_waits_for: Mutex<Option<Arc<tokio::sync::Notify>>>,
    /// The durable flow trust the module keeps: `(flow, tool)` pairs.
    trust: Mutex<std::collections::BTreeSet<(String, String)>>,
    /// The workspace of the profile each flow grant was made for, in order.
    flow_grant_workspaces: Mutex<Vec<std::path::PathBuf>>,
    /// Durable whole-tool trust keyed by the exact tenant and posture variant.
    tool_trust: Mutex<HashSet<(Tenant, Variant, String)>>,
    /// Legacy `auto_approve` entries already imported, per tenant. The module
    /// answers a repeat import as already done, so a revoked grant stays revoked.
    imported: Mutex<HashSet<(Tenant, String)>>,
    /// Requests an earlier launch left undecided (pending orphans): listed, and
    /// only ever denied.
    orphans: Mutex<HashSet<String>>,
}

impl std::fmt::Debug for StubEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StubEngine").finish_non_exhaustive()
    }
}

impl Sealed for StubEngine {}

const TOOL_GRANT_ID_PREFIX: &str = "tool-grant:";

fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

impl StubEngine {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Everything the gate asked, in order.
    pub(crate) fn seen(&self) -> Vec<Seen> {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// The state of a request, when the engine knows it.
    pub(crate) fn state(&self, request_id: &str) -> Option<State> {
        self.rows
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(request_id)
            .map(|row| row.state)
    }

    /// How a request was attributed when it was approved without a person.
    pub(crate) fn attribution(&self, request_id: &str) -> Option<&'static str> {
        self.rows
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(request_id)
            .and_then(|row| row.attribution)
    }

    /// The label a decision was recorded under, when one was.
    pub(crate) fn label(&self, request_id: &str) -> Option<String> {
        self.rows
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(request_id)
            .and_then(|row| row.label.clone())
    }

    /// Every request id, oldest first.
    pub(crate) fn request_ids(&self) -> Vec<String> {
        let rows = self.rows.lock().unwrap_or_else(PoisonError::into_inner);
        let mut ids: Vec<(&String, u64)> =
            rows.iter().map(|(id, row)| (id, row.created_ms)).collect();
        ids.sort_by_key(|(_, created)| *created);
        ids.into_iter().map(|(id, _)| id.clone()).collect()
    }

    /// Revoke a durable tool grant, as a person does in the trust settings. The
    /// tool stays imported: a later check does not grant it again.
    pub(crate) fn revoke_tool_grant(&self, tenant: &Tenant, variant: Variant, tool: &str) {
        self.tool_trust
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&(tenant.clone(), variant, tool.to_owned()));
    }

    /// The workspace of the profile each flow grant was made for, in order.
    pub(crate) fn flow_grant_workspaces(&self) -> Vec<std::path::PathBuf> {
        self.flow_grant_workspaces
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Make every later `check` fail, as a module that cannot answer does.
    pub(crate) fn refuse_checks(&self, refuse: bool) {
        self.refuse.store(refuse, Ordering::SeqCst);
    }

    /// Make every later `check` ask for a person, whatever the posture says.
    pub(crate) fn always_pending(&self, pending: bool) {
        self.always_pending.store(pending, Ordering::SeqCst);
    }

    /// Make every later `reserve` fail.
    /// Hold every `check` after its prompt is delivered until the caller drops it.
    pub(crate) fn hold_after_delivery(&self, hold: bool) {
        self.hold_after_delivery.store(hold, Ordering::SeqCst);
    }

    /// Hold every `decide` until the caller drops it.
    pub(crate) fn hold_decides(&self, hold: bool) {
        self.hold_decides.store(hold, Ordering::SeqCst);
    }

    /// Make every later `decide` and `cancel` wait until `signal` is notified.
    pub(crate) fn decide_waits_for(&self, signal: Arc<tokio::sync::Notify>) {
        *self
            .decide_waits_for
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(signal);
    }

    pub(crate) fn fail_reserve(&self, fail: bool) {
        self.fail_reserve.store(fail, Ordering::SeqCst);
    }

    /// Make every terminal audit write fail.
    pub(crate) fn fail_record_execution(&self, fail: bool) {
        self.fail_record_execution.store(fail, Ordering::SeqCst);
    }

    /// Put a request in the store as an earlier launch left it: pending, with
    /// no parked call and no way to resume.
    pub(crate) fn leave_pending(&self, request_id: &str, tool: &str, expires_in: Duration) {
        let now = now_ms();
        self.rows
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                request_id.to_owned(),
                Row {
                    tool: tool.to_owned(),
                    state: State::Pending,
                    created_ms: now,
                    expires_ms: now + u64::try_from(expires_in.as_millis()).unwrap_or(u64::MAX),
                    decided_ms: None,
                    label: None,
                    attribution: None,
                },
            );
    }

    /// [`Self::leave_pending`], as a pending orphan the import carried over.
    pub(crate) fn leave_orphan(&self, request_id: &str, tool: &str, expires_in: Duration) {
        self.leave_pending(request_id, tool, expires_in);
        self.orphans
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(request_id.to_owned());
    }

    fn is_orphan(&self, request_id: &str) -> bool {
        self.orphans
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(request_id)
    }

    fn insert(&self, row: Row) -> String {
        let request_id = uuid::Uuid::new_v4().simple().to_string();
        self.rows
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(request_id.clone(), row);
        request_id
    }

    fn with<T>(&self, request_id: &str, change: impl FnOnce(&mut Row) -> T) -> Option<T> {
        self.rows
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_mut(request_id)
            .map(change)
    }
}

/// The automatic approval the user's posture or the call's origin gives, if any.
fn automatic(input: &CheckInput, trusted_flow: bool, trusted_tool: bool) -> Option<&'static str> {
    let posture = &input.posture;
    match input.origin {
        CallOrigin::TrustedAutomation => return Some("auto:trusted-automation"),
        CallOrigin::LocalOperator => return Some("auto:local-operator"),
        // Only a whole-tool grant approves an unlabelled call.
        CallOrigin::Unlabelled => {
            return trusted_tool.then_some("auto:tool-grant");
        }
        _ => {}
    }
    if posture.auto_approve_all || !posture.require_approval {
        return Some("auto:host-policy");
    }
    if trusted_tool {
        return Some("auto:tool-grant");
    }
    // The module's durable flow trust approves the exact tool in the exact flow, on
    // the strict-flow subject the trust was granted under.
    (input.variant == Variant::FlowStrict && trusted_flow).then_some("auto:flow-grant")
}

#[async_trait]
impl ApprovalEngine for StubEngine {
    async fn check(&self, input: CheckInput) -> Result<Checked, EngineError> {
        self.seen
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(Seen {
                tenant: input.tenant.clone(),
                variant: input.variant,
                posture: input.posture.clone(),
                legacy_tool_grants: input.legacy_tool_grants.clone(),
                call_id: input.call_id.clone(),
                tool: input.tool.clone(),
                args: input.args.clone(),
                thread: input.thread.clone(),
                flow: input.flow.clone(),
                origin: input.origin,
                ttl: input.ttl,
            });
        if self.refuse.load(Ordering::SeqCst) {
            return Err(EngineError::Unavailable("the stub engine refuses".into()));
        }
        // As `NativeEngine::check`: the legacy list becomes durable tool trust
        // the first time each tool is seen (ImportTrustSource2), outside SaaS
        // and for the standard posture only.
        #[cfg(feature = "legacy-import")]
        if !crate::core::runtime::is_saas() && input.variant == Variant::Standard {
            let mut imported = self.imported.lock().unwrap_or_else(PoisonError::into_inner);
            let mut trust = self
                .tool_trust
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            // The importer skips names the module would not accept as a tool.
            for tool in input
                .legacy_tool_grants
                .iter()
                .filter(|tool| tinysecurity_bus::is_host_tool_name2(tool))
            {
                if imported.insert((input.tenant.clone(), tool.clone())) {
                    trust.insert((input.tenant.clone(), Variant::Standard, tool.clone()));
                }
            }
        }
        let trusted_tool = self
            .tool_trust
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&(input.tenant.clone(), input.variant, input.tool.clone()));
        // The module refuses a scheduled job's external effect and an unlabelled call
        // no durable or posture grant covers, without parking either.
        if input.origin == CallOrigin::Cron
            || (input.origin == CallOrigin::Unlabelled
                && automatic(&input, false, trusted_tool).is_none())
        {
            return Err(EngineError::Refused);
        }
        let now = now_ms();
        let trusted = input.flow.as_deref().is_some_and(|flow| {
            self.trust
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .contains(&(flow.to_owned(), input.tool.clone()))
        });
        let automatic = if self.always_pending.load(Ordering::SeqCst) {
            None
        } else {
            automatic(&input, trusted, trusted_tool)
        };
        if let Some(attribution) = automatic {
            let request_id = self.insert(Row {
                tool: input.tool,
                state: State::Approved,
                created_ms: now,
                expires_ms: now + 600_000,
                decided_ms: Some(now),
                label: None,
                attribution: Some(attribution),
            });
            return Ok(Checked::Approved { request_id });
        }
        // The module's window: ten minutes, three for a copilot or sub-agent,
        // and a caller may only shorten it.
        let window = match input.origin {
            CallOrigin::Copilot | CallOrigin::SubAgent => Duration::from_secs(180),
            _ => Duration::from_secs(600),
        };
        let window = input.ttl.map_or(window, |ttl| window.min(ttl));
        let expires_ms = now + u64::try_from(window.as_millis()).unwrap_or(u64::MAX);
        let request_id = self.insert(Row {
            tool: input.tool.clone(),
            state: State::Pending,
            created_ms: now,
            expires_ms,
            decided_ms: None,
            label: None,
            attribution: None,
        });
        let delivered = input
            .prompt
            .deliver(Delivery {
                call_id: input.call_id,
                request_id: request_id.clone(),
                tool_name: input.tool,
                summary: input.summary,
                args_redacted: input.args,
                created_at_ms: now,
                expires_at_ms: expires_ms,
            })
            .await;
        if let Err(error) = delivered {
            self.with(&request_id, |row| row.state = State::Cancelled);
            return Err(EngineError::Unavailable(error));
        }
        if self.hold_after_delivery.load(Ordering::SeqCst) {
            std::future::pending::<()>().await;
        }
        Ok(Checked::Pending {
            request_id,
            expires_at_ms: expires_ms,
        })
    }

    async fn decide(
        &self,
        request_id: &str,
        choice: Choice,
        label: &str,
    ) -> Result<Decided, EngineError> {
        if self.hold_decides.load(Ordering::SeqCst) {
            std::future::pending::<()>().await;
        }
        let signal = self
            .decide_waits_for
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(signal) = signal {
            signal.notified().await;
        }
        // No host instance owns an orphan, so a decision cannot reach it.
        if self.is_orphan(request_id) {
            return Err(EngineError::NotPending);
        }
        let now = now_ms();
        self.with(request_id, |row| {
            if row.state != State::Pending || now >= row.expires_ms {
                return Err(EngineError::NotPending);
            }
            row.decided_ms = Some(now);
            row.label = Some(label.to_owned());
            match choice {
                Choice::Once => {
                    row.state = State::Approved;
                    Ok(Decided::Approved)
                }
                Choice::Deny => {
                    row.state = State::Denied;
                    Ok(Decided::Denied)
                }
            }
        })
        .unwrap_or(Err(EngineError::NotPending))
    }

    async fn reserve(&self, request_id: &str) -> Result<(), EngineError> {
        if self.fail_reserve.load(Ordering::SeqCst) {
            return Err(EngineError::Unavailable(
                "the stub engine cannot reserve".into(),
            ));
        }
        self.with(request_id, |row| {
            if row.state == State::Approved {
                row.state = State::Reserved;
                Ok(())
            } else {
                Err(EngineError::Unavailable(
                    "the request is not approved".into(),
                ))
            }
        })
        .unwrap_or(Err(EngineError::NotPending))
    }

    async fn record_execution(
        &self,
        request_id: &str,
        outcome: ExecutionOutcome,
    ) -> Result<(), EngineError> {
        if self.fail_record_execution.load(Ordering::SeqCst) {
            return Err(EngineError::Unavailable(
                "the stub engine cannot record terminal execution".into(),
            ));
        }
        self.with(request_id, |row| match row.state {
            State::Reserved => {
                row.state = State::Executed(outcome);
                Ok(())
            }
            State::Executed(done) if done == outcome => Ok(()),
            _ => Err(EngineError::Unavailable(
                "the request was not reserved".into(),
            )),
        })
        .unwrap_or(Err(EngineError::NotPending))
    }

    async fn expire(&self, request_id: &str) -> Result<bool, EngineError> {
        let now = now_ms();
        self.with(request_id, |row| {
            if row.state == State::Pending {
                if now < row.expires_ms {
                    return Err(EngineError::Unavailable("the request is still live".into()));
                }
                row.state = State::Expired;
                row.decided_ms = Some(now);
                return Ok(true);
            }
            Ok(false)
        })
        .unwrap_or(Err(EngineError::NotPending))
    }

    fn release(&self, _request_id: &str) {}

    async fn cancel(&self, request_id: &str) -> Result<(), EngineError> {
        let signal = self
            .decide_waits_for
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(signal) = signal {
            signal.notified().await;
        }
        self.with(request_id, |row| {
            if matches!(row.state, State::Pending | State::Approved) {
                row.state = State::Cancelled;
                row.decided_ms = row.decided_ms.or_else(|| Some(now_ms()));
                Ok(())
            } else {
                Err(EngineError::NotPending)
            }
        })
        .unwrap_or(Err(EngineError::NotPending))
    }

    async fn is_decided(&self, request_id: &str) -> Result<Option<bool>, EngineError> {
        Ok(self.state(request_id).map(|state| state != State::Pending))
    }

    async fn grant_tool_trust(
        &self,
        tenant: &Tenant,
        variant: Variant,
        tool: &str,
    ) -> Result<(), EngineError> {
        if self.refuse.load(Ordering::SeqCst) {
            return Err(EngineError::Unavailable("the stub engine refuses".into()));
        }
        self.tool_trust
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert((tenant.clone(), variant, tool.to_owned()));
        Ok(())
    }

    async fn tool_trust(
        &self,
        tenant: &Tenant,
        variant: Variant,
        _posture: Posture,
    ) -> Result<Vec<super::types::ToolTrustEntry>, EngineError> {
        if self.refuse.load(Ordering::SeqCst) {
            return Err(EngineError::Unavailable("the stub engine refuses".into()));
        }
        Ok(self
            .tool_trust
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|(owner, scope, _)| owner == tenant && *scope == variant)
            .map(|(_, _, tool)| super::types::ToolTrustEntry {
                tool: tool.clone(),
                request_id: format!("{TOOL_GRANT_ID_PREFIX}{tool}"),
                granted_at_ms: 0,
            })
            .collect())
    }

    async fn revoke_tool_trust_by_id(
        &self,
        tenant: &Tenant,
        variant: Variant,
        _posture: Posture,
        request_id: &str,
    ) -> Result<bool, EngineError> {
        if self.refuse.load(Ordering::SeqCst) {
            return Err(EngineError::Unavailable("the stub engine refuses".into()));
        }
        let Some(tool) = request_id.strip_prefix(TOOL_GRANT_ID_PREFIX) else {
            return Ok(false);
        };
        Ok(self
            .tool_trust
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&(tenant.clone(), variant, tool.to_owned())))
    }

    async fn grant_flow_trust(
        &self,
        _tenant: &Tenant,
        flow_id: &str,
        tool: &str,
    ) -> Result<(), EngineError> {
        if self.refuse.load(Ordering::SeqCst) {
            return Err(EngineError::Unavailable("the stub engine refuses".into()));
        }
        self.trust
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert((flow_id.to_owned(), tool.to_owned()));
        Ok(())
    }

    async fn grant_flow_trust_in(
        &self,
        config: &crate::config::Config,
        tenant: &Tenant,
        flow_id: &str,
        tool: &str,
    ) -> Result<(), EngineError> {
        self.grant_flow_trust(tenant, flow_id, tool).await?;
        self.flow_grant_workspaces
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(config.workspace_dir.clone());
        Ok(())
    }

    async fn revoke_flow_trust(
        &self,
        _tenant: &Tenant,
        flow_id: &str,
        tool: &str,
    ) -> Result<bool, EngineError> {
        Ok(self
            .trust
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&(flow_id.to_owned(), tool.to_owned())))
    }

    async fn flow_trust(
        &self,
        _tenant: &Tenant,
        flow_id: &str,
    ) -> Result<Vec<String>, EngineError> {
        Ok(self
            .trust
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|(flow, _)| flow == flow_id)
            .map(|(_, tool)| tool.clone())
            .collect())
    }

    async fn orphans(&self) -> Result<Vec<super::types::PendingApproval>, EngineError> {
        let now = now_ms();
        let rows = self.rows.lock().unwrap_or_else(PoisonError::into_inner);
        let mut listed: Vec<_> = rows
            .iter()
            .filter(|(id, row)| {
                self.is_orphan(id) && row.state == State::Pending && now < row.expires_ms
            })
            .map(|(id, row)| {
                super::types::PendingApproval::new(
                    id.clone(),
                    row.tool.clone(),
                    "left by an earlier launch",
                    serde_json::Value::Null,
                    None,
                )
            })
            .collect();
        listed.sort_by(|a, b| a.request_id.cmp(&b.request_id));
        Ok(listed)
    }

    async fn dismiss_orphan(&self, request_id: &str, label: &str) -> Result<(), EngineError> {
        if !self.is_orphan(request_id) {
            return Err(EngineError::NotPending);
        }
        let now = now_ms();
        self.with(request_id, |row| {
            if row.state != State::Pending || now >= row.expires_ms {
                return Err(EngineError::NotPending);
            }
            row.state = State::Denied;
            row.decided_ms = Some(now);
            row.label = Some(label.to_owned());
            Ok(())
        })
        .unwrap_or(Err(EngineError::NotPending))
    }

    async fn history(&self, limit: usize) -> Result<Vec<ApprovalAuditEntry>, EngineError> {
        let rows = self.rows.lock().unwrap_or_else(PoisonError::into_inner);
        let mut decided: Vec<(&String, &Row)> = rows
            .iter()
            .filter(|(_, row)| row.state != State::Pending)
            .collect();
        decided.sort_by_key(|(_, row)| std::cmp::Reverse(row.decided_ms));
        Ok(decided
            .into_iter()
            .take(limit)
            .map(|(id, row)| {
                let at = |ms: u64| {
                    chrono::DateTime::from_timestamp_millis(i64::try_from(ms).unwrap_or(0))
                        .unwrap_or_default()
                };
                let approved = matches!(
                    row.state,
                    State::Approved | State::Reserved | State::Executed(_)
                );
                ApprovalAuditEntry {
                    request_id: id.clone(),
                    tool_name: row.tool.clone(),
                    action_summary: String::new(),
                    args_redacted: serde_json::Value::Null,
                    created_at: at(row.created_ms),
                    expires_at: Some(at(row.expires_ms)),
                    decided_at: at(row.decided_ms.unwrap_or(row.created_ms)),
                    decision: if approved {
                        row.label
                            .as_deref()
                            .and_then(ApprovalDecision::from_str)
                            .unwrap_or(ApprovalDecision::ApproveOnce)
                    } else {
                        ApprovalDecision::Deny
                    },
                    decided_by: row.attribution.map(str::to_owned),
                    judge: None,
                }
            })
            .collect())
    }
}

/// A prompt surface that records what it was shown, for the tests of an engine.
#[derive(Default)]
pub(crate) struct Recording {
    pub(crate) shown: Mutex<Vec<Delivery>>,
}

#[async_trait]
impl PromptSurface for Recording {
    async fn deliver(&self, delivery: Delivery) -> Result<(), String> {
        self.shown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(delivery);
        Ok(())
    }
}
