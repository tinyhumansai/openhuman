//! Approval RPC operations.
//!
//! Exposed as `approval_list_pending` and `approval_decide` through
//! the controller registry (see [`super::schemas`]).

use crate::core::runtime::DispatchCtx;
use anyhow::anyhow;

use crate::core::Outcome;

use super::gate::{try_boot_state, ApprovalGate, ApprovalGateBootState, DecideMiss};
use super::types::{
    ApprovalAuditEntry, ApprovalDecision, ApprovalSourceContext, FlowPreauthorizationResult,
    PendingApproval, ToolTrustEntry,
};

/// Upper bound on `tool_names` per pre-authorization call — far above any
/// real flow's tool count, present only to keep a malformed caller from
/// writing unbounded rows.
const MAX_PREAUTHORIZE_TOOLS: usize = 100;

/// Apply a decision for `tenant` without blocking the calling runtime.
///
/// [`ApprovalGate::decide_as`] blocks on the engine, and the engine's decision
/// waits for the parked call's own check to release its subject's audit stream
/// (`native/engine_impl.rs`). That check finishes on the task that parked it,
/// which may be on the runtime serving this RPC (always so on a current-thread
/// runtime). Deciding inline would stall the thread that has to finish it, so
/// the decision runs on a blocking thread.
pub(crate) async fn decide_off_the_caller_runtime(
    gate: std::sync::Arc<ApprovalGate>,
    tenant: crate::core::runtime::Tenant,
    agent: Option<String>,
    request_id: String,
    decision: ApprovalDecision,
) -> anyhow::Result<Option<PendingApproval>> {
    tracing::debug!(
        request_id = %request_id,
        decision = decision.as_str(),
        "[rpc:approval_decide] deciding on a blocking thread"
    );
    crate::core::runtime::DispatchCtx::ambient()
        .spawn_blocking(move || gate.decide_as(&tenant, agent.as_deref(), &request_id, decision))
        .await
        .map_err(|error| anyhow!("the approval decision worker failed: {error}"))?
}

/// Read the host-aware approval-gate boot decision so the UI banner can
/// render the right state on first paint (rather than waiting for a
/// connected socket subscriber to catch a transient boot-time event).
///
/// Returns a benign "installed, no banner" default when the boot state was
/// never recorded — older test paths that bring up the gate directly bypass
/// `bootstrap_core_runtime` and therefore never call `record_boot_state`.
pub async fn approval_get_gate_state() -> anyhow::Result<Outcome<ApprovalGateBootState>> {
    tracing::debug!("[rpc:approval_get_gate_state] entry");
    let state = try_boot_state().unwrap_or(ApprovalGateBootState {
        installed: ApprovalGate::try_global().is_some(),
        disabled_by_env: false,
        override_ignored: false,
        host: "unknown",
    });
    tracing::debug!(
        installed = state.installed,
        disabled_by_env = state.disabled_by_env,
        override_ignored = state.override_ignored,
        host = state.host,
        "[rpc:approval_get_gate_state] exit"
    );
    Ok(Outcome::new(state, vec![]))
}

/// List rows still awaiting a user decision in the current session.
///
/// Returns an empty list (not an error) when the gate is not
/// installed — supervised mode may be disabled, in which case there
/// is nothing pending by definition.
///
/// `agent_id` narrows the list to the rows one embedded agent parked.
pub async fn approval_list_pending(
    ctx: &DispatchCtx,
    agent_id: Option<&str>,
) -> anyhow::Result<Outcome<Vec<PendingApproval>>> {
    tracing::debug!(
        agent_id = agent_id.unwrap_or("<all>"),
        "[rpc:approval_list_pending] entry"
    );
    let Some(gate) = ApprovalGate::try_global() else {
        tracing::debug!("[rpc:approval_list_pending] gate not installed, returning empty");
        return Ok(Outcome::new(Vec::new(), vec![]));
    };
    let listed = match agent_id {
        Some(agent) => gate.list_pending_for_agent(ctx, Some(agent)),
        None => gate.list_pending(),
    };
    let rows = match listed {
        Ok(rows) => rows,
        Err(err) => {
            tracing::error!(error = %err, "[rpc:approval_list_pending] store error");
            return Err(err);
        }
    };
    tracing::debug!(rows = rows.len(), "[rpc:approval_list_pending] exit");
    let log = format!("[approval] list_pending returned {} row(s)", rows.len());
    Ok(Outcome::single_log(rows, log))
}

/// List recently decided approval rows for audit/diagnostic surfaces.
pub async fn approval_list_recent_decisions(
    limit: Option<usize>,
) -> anyhow::Result<Outcome<Vec<ApprovalAuditEntry>>> {
    tracing::debug!("[rpc:approval_list_recent_decisions] entry");
    let Some(gate) = ApprovalGate::try_global() else {
        tracing::debug!("[rpc:approval_list_recent_decisions] gate not installed, returning empty");
        return Ok(Outcome::new(Vec::new(), vec![]));
    };
    let limit = limit.unwrap_or(50);
    let rows = match gate.list_recent_decisions(limit) {
        Ok(rows) => rows,
        Err(err) => {
            tracing::error!(error = %err, "[rpc:approval_list_recent_decisions] store error");
            return Err(err);
        }
    };
    let log = format!(
        "[approval] list_recent_decisions returned {} row(s)",
        rows.len()
    );
    tracing::debug!(
        rows = rows.len(),
        limit = limit,
        "[rpc:approval_list_recent_decisions] exit"
    );
    Ok(Outcome::single_log(rows, log))
}

/// List live durable whole-tool grants in the authenticated dispatch tenant.
/// When the approval gate is disabled, there are no grants to display.
pub async fn approval_list_tool_trust(
    ctx: &DispatchCtx,
) -> anyhow::Result<Outcome<Vec<ToolTrustEntry>>> {
    ctx.tenant()
        .map_err(|error| anyhow!("tool grant listing has no tenant: {error}"))?;
    let Some(gate) = ApprovalGate::try_global() else {
        return Ok(Outcome::new(Vec::new(), vec![]));
    };
    let grants = gate.list_tool_trust(ctx)?;
    let count = grants.len();
    Ok(Outcome::single_log(
        grants,
        format!("[approval] list_tool_trust returned {count} grant(s)"),
    ))
}

/// Revoke a live whole-tool grant by its opaque ID in the dispatch tenant's
/// standard approval scope. Unknown IDs are an idempotent false result.
pub async fn approval_revoke_tool_trust(
    ctx: &DispatchCtx,
    request_id: &str,
) -> anyhow::Result<Outcome<bool>> {
    let request_id = request_id.trim();
    if request_id.is_empty() {
        return Err(anyhow!("request_id must not be empty"));
    }
    ctx.tenant()
        .map_err(|error| anyhow!("tool grant revocation has no tenant: {error}"))?;
    let gate = ApprovalGate::try_global()
        .ok_or_else(|| anyhow!("approval gate is not installed; supervised mode disabled"))?;
    let revoked = gate.revoke_tool_trust_by_id(ctx, request_id)?;
    let log = if revoked {
        "[approval] whole-tool grant revoked"
    } else {
        "[approval] whole-tool grant was already absent"
    };
    Ok(Outcome::single_log(revoked, log.to_string()))
}

/// Batch-grant "approve always for this flow" trust at save+enable time
/// (consolidated pre-authorization card). Loops the idempotent
/// `INSERT OR IGNORE` per tool and writes one born-decided audit row per
/// *new* grant so blanket approvals stay visible in Approval history.
///
/// Unlike `approval_decide`, a missing gate is NOT an error: with the gate
/// uninstalled (`OPENHUMAN_APPROVAL_GATE=0`) nothing ever parks, so there is
/// nothing to pre-authorize — the call reports `gate_installed: false` and
/// succeeds, keeping the save-and-enable UX identical in both modes.
pub async fn approval_preauthorize_flow(
    flow_id: &str,
    tool_names: Vec<String>,
) -> anyhow::Result<Outcome<FlowPreauthorizationResult>> {
    tracing::debug!(
        flow_id = flow_id,
        tools = tool_names.len(),
        "[rpc:approval_preauthorize_flow] entry"
    );
    if flow_id.trim().is_empty() {
        return Err(anyhow!("flow_id must not be empty"));
    }
    if tool_names.len() > MAX_PREAUTHORIZE_TOOLS {
        return Err(anyhow!(
            "too many tool_names ({}); max {MAX_PREAUTHORIZE_TOOLS}",
            tool_names.len()
        ));
    }
    let Some(gate) = ApprovalGate::try_global() else {
        tracing::info!(
            flow_id = flow_id,
            "[rpc:approval_preauthorize_flow] gate not installed; nothing to grant"
        );
        return Ok(Outcome::single_log(
            FlowPreauthorizationResult {
                flow_id: flow_id.to_string(),
                granted: vec![],
                already_trusted: vec![],
                gate_installed: false,
            },
            "[approval] preauthorize: gate not installed, no trust persisted".to_string(),
        ));
    };

    let mut granted = Vec::new();
    let mut already_trusted = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for tool_name in tool_names {
        let tool_name = tool_name.trim().to_string();
        if tool_name.is_empty() || !seen.insert(tool_name.clone()) {
            continue; // skip blanks and intra-call duplicates
        }
        if gate.is_flow_tool_trusted(flow_id, &tool_name)? {
            already_trusted.push(tool_name);
            continue;
        }
        gate.insert_flow_trust(flow_id, &tool_name)?;
        // GrantFlowTool2 records the grant and its audit event atomically in
        // TinySecurity; there is no host-side approval audit store.
        granted.push(tool_name);
    }

    tracing::info!(
        flow_id = flow_id,
        granted = granted.len(),
        already_trusted = already_trusted.len(),
        "[rpc:approval_preauthorize_flow] exit"
    );
    let log = format!(
        "[approval] pre-authorized {} tool(s) for flow {flow_id} ({} already trusted)",
        granted.len(),
        already_trusted.len()
    );
    Ok(Outcome::single_log(
        FlowPreauthorizationResult {
            flow_id: flow_id.to_string(),
            granted,
            already_trusted,
            gate_installed: true,
        },
        log,
    ))
}

/// Refuses unless the flow's current `updated_at` equals `expected_version`,
/// so trust granted from a reviewed card never covers a later revision. The
/// error is the `version_conflict` JSON `flows_update` returns, carrying the
/// current flow.
pub async fn ensure_flow_at_version(
    ctx: &DispatchCtx,
    flow_id: &str,
    expected_version: &str,
) -> anyhow::Result<()> {
    let response = crate::core::invoke::invoke_method(
        ctx.clone(),
        crate::core::invoke::default_state(),
        "openhuman.flows_get",
        serde_json::json!({ "id": flow_id }),
    )
    .await
    .map_err(|error| anyhow!(error))?;
    let flow = response.get("result").cloned().unwrap_or(response);
    let current = flow.get("updated_at").and_then(serde_json::Value::as_str);
    if current == Some(expected_version) {
        return Ok(());
    }
    tracing::info!(
        flow_id = flow_id,
        expected_version = expected_version,
        current_version = ?current,
        "[rpc:approval_preauthorize_flow] flow changed since it was reviewed; refusing"
    );
    Err(anyhow!(serde_json::to_string(&serde_json::json!({
        "code": "version_conflict",
        "message": "the flow changed since it was reviewed",
        "current": flow,
    }))?))
}

/// Apply a decision to a pending row. Errors when the request id is
/// unknown / already decided / belongs to a different session, or when the
/// calling dispatch's profile (or agent) did not park it. With `agent_id`,
/// also errors when the request belongs to another agent.
pub async fn approval_decide(
    ctx: &DispatchCtx,
    request_id: &str,
    decision: ApprovalDecision,
    agent_id: Option<&str>,
) -> anyhow::Result<Outcome<PendingApproval>> {
    tracing::debug!(
        request_id = request_id,
        decision = decision.as_str(),
        agent_id = agent_id.unwrap_or("<any>"),
        "[rpc:approval_decide] entry"
    );
    let gate = ApprovalGate::try_global().ok_or_else(|| {
        tracing::warn!(
            request_id = request_id,
            "[rpc:approval_decide] gate not installed"
        );
        anyhow!("approval gate is not installed; supervised mode disabled")
    })?;
    // The caller's tenant, not just a request id, decides: a dispatch may
    // answer only requests its own profile (and agent) parked.
    let tenant = ctx.tenant().map_err(|error| {
        tracing::warn!(
            request_id = request_id,
            "[rpc:approval_decide] refused: the dispatch has no tenant"
        );
        anyhow!(error)
    })?;
    // The profile this decision is made under. A profile change denies every
    // parked request first, so a request still decidable belongs to it, and a
    // flow grant below is saved here even if the profile changes meanwhile.
    let profile = gate.config_snapshot();
    let decided = decide_off_the_caller_runtime(
        std::sync::Arc::clone(&gate),
        tenant,
        agent_id.map(str::to_owned),
        request_id.to_owned(),
        decision,
    )
    .await;
    let decided = match decided {
        Ok(row) => row,
        Err(err) => {
            tracing::error!(
                request_id = request_id,
                error = %err,
                "[rpc:approval_decide] gate decide failed"
            );
            return Err(err);
        }
    };
    let row = match decided {
        Some(row) => row,
        None => {
            // `gate.decide` returned `Ok(None)`: the conditional UPDATE matched
            // 0 rows. Disambiguate the benign already-decided/expired race from
            // a genuine lost registration so only the latter reaches Sentry
            // (TAURI-RUST-5EH). Both stay `warn!` — neither is a hard error the
            // caller can act on differently — but the benign arm emits the
            // "no pending approval found" wording that `expected_error_kind`
            // demotes, while the never-registered arm emits a distinct string
            // that stays a captured Sentry signal.
            return match gate.classify_decide_miss(request_id) {
                DecideMiss::AlreadyResolved => {
                    tracing::warn!(
                        request_id = request_id,
                        "[rpc:approval_decide] no pending approval found (already decided/expired — benign race)"
                    );
                    Err(anyhow!(
                        "no pending approval found for request_id '{request_id}' (already decided or expired)"
                    ))
                }
                DecideMiss::NeverRegistered => {
                    tracing::warn!(
                        request_id = request_id,
                        "[rpc:approval_decide] no pending approval ever registered (genuine lost registration)"
                    );
                    Err(anyhow!(
                        "no pending approval ever registered for request_id '{request_id}'"
                    ))
                }
            };
        }
    };

    let mut logs = vec![format!(
        "[approval] decided request_id={} tool={} decision={}",
        row.request_id,
        row.tool_name,
        decision.as_str()
    )];

    // "Always allow": persist the tool onto the user's `autonomy.auto_approve`
    // allowlist (config save + live-policy reload) so the gate skips prompting
    // for it on future turns — this session and across restarts. Best-effort:
    // `gate.decide` already resolved the current call, so a persistence failure
    // must not fail the RPC. It degrades safely — the tool simply prompts again
    // next time rather than being silently auto-approved.
    if decision == ApprovalDecision::ApproveAlwaysForTool && row.agent_id.is_some() {
        tracing::info!(
            tool = row.tool_name.as_str(),
            agent_id = row.agent_id.as_deref().unwrap_or(""),
            "[rpc:approval_decide] agent request approved once; the process allowlist is not widened"
        );
        logs.push(format!(
            "[approval] '{}' approved; an agent's 'Always allow' comes from its own access",
            row.tool_name
        ));
    } else if decision == ApprovalDecision::ApproveAlwaysForTool
        && !super::is_grantable(&row.tool_name)
    {
        tracing::info!(
            tool = row.tool_name.as_str(),
            "[rpc:approval_decide] call target unreadable; approved once and not saved"
        );
        logs.push(format!(
            "[approval] '{}' approved once; it cannot be added to the Always-allow list",
            row.tool_name
        ));
    } else if decision == ApprovalDecision::ApproveAlwaysForTool {
        match crate::config::ops::add_auto_approve_tool(ctx, &row.tool_name).await {
            Ok(()) => {
                tracing::info!(
                    tool = row.tool_name.as_str(),
                    "[rpc:approval_decide] tool persisted to auto_approve allowlist"
                );
                logs.push(format!(
                    "[approval] '{}' added to the Always-allow list",
                    row.tool_name
                ));
            }
            Err(err) => {
                tracing::warn!(
                    tool = row.tool_name.as_str(),
                    error = %err,
                    "[rpc:approval_decide] failed to persist auto_approve; tool will prompt again next time"
                );
                logs.push(format!(
                    "[approval] WARNING: could not save 'Always allow' for '{}': {err}",
                    row.tool_name
                ));
            }
        }
    }

    // "Approve always for this flow" (flow-approval-surface, PR2): unlike
    // `ApproveAlwaysForTool` above, this grant is scoped to one workflow —
    // persisted into `flow_tool_trust`, NOT the global `autonomy.auto_approve`
    // allowlist, so it cannot leak into a different flow that happens to call
    // the same tool. Only meaningful on a row whose `source_context` names a
    // flow; a row without one (decision picked on a non-flow park, which the
    // UI should never offer but the RPC must not trust blindly) logs a
    // warning and no-ops the persistence — the decision itself still
    // resolved the parked call above, so the RPC does not fail.
    if decision == ApprovalDecision::ApproveAlwaysForFlow && !super::is_grantable(&row.tool_name) {
        tracing::info!(
            tool = row.tool_name.as_str(),
            "[rpc:approval_decide] call target unreadable; approved once and not saved for the flow"
        );
        logs.push(format!(
            "[approval] '{}' approved once; it cannot be added to the flow's Always-allow list",
            row.tool_name
        ));
    } else if decision == ApprovalDecision::ApproveAlwaysForFlow {
        match &row.source_context {
            Some(ApprovalSourceContext::Flow { flow_id, .. }) => {
                match gate.insert_flow_trust_for(profile, flow_id, &row.tool_name) {
                    Ok(()) => {
                        tracing::info!(
                            flow_id = flow_id.as_str(),
                            tool = row.tool_name.as_str(),
                            "[rpc:approval_decide] tool persisted to flow_tool_trust"
                        );
                        logs.push(format!(
                            "[approval] '{}' added to '{}'s Always-allow list",
                            row.tool_name, flow_id
                        ));
                    }
                    Err(err) => {
                        tracing::warn!(
                            flow_id = flow_id.as_str(),
                            tool = row.tool_name.as_str(),
                            error = %err,
                            "[rpc:approval_decide] failed to persist flow_tool_trust; tool will prompt again next run"
                        );
                        logs.push(format!(
                            "[approval] WARNING: could not save 'Always allow' for '{}' on flow '{flow_id}': {err}",
                            row.tool_name
                        ));
                    }
                }
            }
            None => {
                tracing::warn!(
                    request_id = row.request_id.as_str(),
                    tool = row.tool_name.as_str(),
                    "[rpc:approval_decide] ApproveAlwaysForFlow decided a row with no flow \
                     source_context — nothing to persist, decision still resolved"
                );
                logs.push(format!(
                    "[approval] WARNING: '{}' has no flow context — 'Always allow for this workflow' \
                     was not persisted",
                    row.tool_name
                ));
            }
        }
    }

    tracing::info!(
        request_id = row.request_id.as_str(),
        tool = row.tool_name.as_str(),
        decision = decision.as_str(),
        "[rpc:approval_decide] exit"
    );
    Ok(Outcome::new(row, logs))
}
