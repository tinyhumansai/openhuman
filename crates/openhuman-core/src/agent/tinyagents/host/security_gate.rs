//! Host [`SecurityGate`] — OpenHuman's answer to "may this tool run?" and
//! "may this text enter the model context?".
//!
//! This is `docs/specs/plan-agents.md` Phase 4 for the most policy-sensitive
//! seam in the set. The tinyagents runtime holds *no* authority: it asks, and
//! obeys. Everything it would otherwise have to guess at lives on this side —
//! the autonomy tier, policy over TinyBox's command facts, the per-channel tool policy, the
//! human-in-the-loop approval park, and the prompt-injection screen.
//!
//! # Domains adapted
//!
//! - [`crate::security::policy`] — [`SecurityPolicy`], its
//!   TinySecurity's command authorization operation / [`SecurityPolicy::gate_decision`]
//!   decisions, and [`AutonomyLevel`].
//! - [`crate::approval`] — the process-global [`ApprovalGate`],
//!   [`GateOutcome`], and the summary helper; TinySecurity redacts the
//!   structured arguments before persistence and prompt delivery.
//! - [`crate::agent_tool_policy`] — a pre-built [`ToolPolicySession`]
//!   (channel permission boundary).
//! - [`crate::prompt_injection`] — [`crate::security::prompt_injection::enforce_prompt_input`] for
//!   [`SecurityGate::screen_input`].
//!
//! # Contract mismatches, resolved in favour of the existing guard
//!
//! 1. **"Answer, do not act" vs. the rate limiter.** OpenHuman's
//!    [`SecurityPolicy::enforce_tool_operation`] *records* an action against the
//!    sliding-window tracker as a side effect of authorizing one. The trait
//!    forbids acting, and the tools call it themselves anyway, so this adapter
//!    reads the non-mutating [`SecurityPolicy::is_rate_limited`] instead. A gate
//!    that called `enforce_tool_operation` would double-count every tool call
//!    and exhaust the hourly budget at twice the configured rate.
//! 2. **This gate owns approval, and must be the only thing that prompts.**
//!    `intercept_audited` hands back a `request_id` so the caller can log the
//!    *terminal* status once the tool resolves, but this trait returns before
//!    the tool runs and is never called again. The tempting shape — park here
//!    with the plain [`ApprovalGate::intercept`] and let
//!    `ApprovalSecurityMiddleware` record the terminal row — does not work: the
//!    middleware can only obtain an id by issuing its *own* `intercept_audited`,
//!    which raises a **second** approval card for a call the user already
//!    approved. A one-shot approval does not settle that second request, so the
//!    call would wait out a second TTL and then be denied.
//!
//!    So ownership is consolidated here. This adapter calls
//!    `intercept_audited`, stashes the id under the call id, and exposes
//!    [`OpenHumanSecurityGate::take_audit_request_id`] for the executor to drain
//!    and hand to [`ApprovalGate::record_execution`]. **A runner that installs
//!    this gate must not also compose `ApprovalSecurityMiddleware`'s approval
//!    step** — the two are alternatives, not layers. The session-allowlist
//!    shortcut yields no id and needs no terminal row.
//! 3. Credential redaction uses TinyInference's shared credential scrubber,
//!    the same implementation used by the hosted credential middleware.
//! 4. **An absent approval gate allows, it does not deny.** When
//!    [`ApprovalGate::try_global`] is `None` (CLI, headless embed, tests) a
//!    `Prompt` decision cannot be resolved by a human. This adapter warns
//!    loudly and allows. Changing it to a denial here would be a *new*
//!    restriction invented by an adapter, not the honouring of an existing
//!    guard, and would break every non-desktop host.
//!    The deterministic `Block` path is unaffected: it never consults the gate.
//!
//!    **Two exceptions run the other way.** A turn whose origin requires
//!    approval (a flow with `require_approval`) is refused, because that
//!    origin asked for a person and none can answer. A `RequireApproval` verdict
//!    from the *channel tool policy* denies when no gate is installed. That is
//!    not an invented restriction: `agent_tool_policy::engine` already files
//!    `RequireApproval` under `blocked_tool_names` alongside `Deny`, so the
//!    thing being honoured is a block, and the only thing that can lift it is a
//!    human actually approving. Allowing instead would turn the channel's
//!    strictest non-deny setting into its weakest on precisely the hosts with
//!    no human present. See [`ToolPolicyVerdict`].
//!
//! Nothing here widens a permission. Every branch that cannot establish
//! permission returns [`GateDecision::Deny`], including an unrecognised tool
//! name.

use crate::core::runtime::DispatchCtx;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use tinyagents_harness::error::Result as TaResult;
use tinyagents_harness::host::security_gate::{GateDecision, ToolCallRequest};

use crate::agent::tinyagents::policy_denial::PolicyDenial;
use crate::security::approval::{approval_target, ApprovalGate, ApprovalTurnContext, GateOutcome};
use crate::security::policy::{GateDecision as PolicyGateDecision, SecurityPolicy};
use tinytools::{PermissionLevel, Tool};
use tinytools::{ToolPolicyAction, ToolPolicySession};

const SHELL_TOOL: &str = "shell";
const SPAWN_TOOL: &str = "spawn_subagent";

/// Whether the turn `dispatch` binds, or the calling task's turn scope, comes
/// from an origin that requires a person to approve its actions.
pub(crate) fn origin_requires_approval(dispatch: &DispatchCtx) -> bool {
    [
        dispatch.turn_origin(),
        DispatchCtx::ambient_turn().turn_origin(),
    ]
    .into_iter()
    .flatten()
    .any(|origin| origin.requires_approval())
}

/// Whether a call acts rather than reads, independent of the autonomy tier:
/// `shell`, a declared external effect, or a permission level above read-only.
pub(crate) fn acting_call(tool: &dyn Tool, tool_name: &str, args: &serde_json::Value) -> bool {
    tool_name == SHELL_TOOL
        || tool.external_effect_with_args(args)
        || tool.permission_level_with_args(args) > PermissionLevel::ReadOnly
}

/// Whether a strict origin must park this call. The spawn tool is exempt: the
/// sub-agent it starts authorizes its own calls under the inherited origin.
pub(crate) fn strict_origin_parks(
    dispatch: &DispatchCtx,
    tool: &dyn Tool,
    tool_name: &str,
    args: &serde_json::Value,
) -> bool {
    tool_name != SPAWN_TOOL
        && acting_call(tool, tool_name, args)
        && origin_requires_approval(dispatch)
}

/// The channel tool-policy's verdict for one tool, as three explicit outcomes.
///
/// Deliberately not `Option<String>`. That shape can only say "denied" or
/// "nothing to say", so `RequireApproval` had to be encoded as the latter — and
/// silently became an allow for every tool that does not reach the approval
/// park by another route. Making the third outcome nameable is what stops that
/// recurring.
enum ToolPolicyVerdict {
    /// The channel permits this tool.
    Allow,
    /// The channel permits it only with human approval.
    RequireApproval,
    /// The channel forbids it; the payload is the rendered agent-facing reason.
    Deny(String),
}

/// OpenHuman's [`SecurityGate`].
///
/// Holds a boot-time [`SecurityPolicy`] snapshot, the session's optional
/// [`ToolPolicySession`], and the same `Arc`-shared tool sets the harness
/// registers — the last is how a call's declared permission level and
/// external-effect classification are recovered from a bare tool name.
pub struct OpenHumanSecurityGate {
    /// Fallback policy used when no process-global live policy is installed.
    ///
    /// Per-call resolution prefers
    /// [`crate::security::live_policy::effective_in`] so an autonomy
    /// change made mid-session is observed on the very next tool call — the
    /// same live-first / snapshot-fallback discipline `ApprovalGate` uses for
    /// `auto_approve`. The trait explicitly forbids the runtime caching a
    /// verdict for exactly this reason.
    policy: Arc<SecurityPolicy>,
    /// Channel permission boundary for this session, when one was built.
    ///
    /// `None` means the session was built without a tool-policy snapshot (the
    /// legacy unrestricted surface); the autonomy and approval checks below
    /// still apply.
    tool_policy: Option<Arc<ToolPolicySession>>,
    /// The tool sets the runner registered, used to resolve a call's `Tool` by
    /// name. An empty registry denies every call — see
    /// [`Self::resolve_tool`].
    tool_sets: Vec<Arc<Vec<Box<dyn Tool>>>>,
    /// `pending_approvals` request ids from approvals this gate granted, keyed
    /// by the call they belong to and drained by
    /// [`Self::take_audit_request_id`].
    ///
    /// Exists so the audit row can be completed *without* a second
    /// `intercept_audited`. Issuing one to obtain an id is what would raise a
    /// second approval card for a call the user already approved once — see
    /// mismatch (2) in the module header.
    pending_audit: Mutex<HashMap<String, String>>,
    /// `false` for a host-only turn reading untrusted data
    /// ([`Self::with_input_screening`]): its input is data, not instructions.
    screens_input: bool,
    /// The owning turn's approval context (chat routing, copilot flag, flow
    /// run), read from the turn's explicit run context when the gate is built.
    approval: ApprovalTurnContext,
    /// The owning turn's dispatch context, read from the turn's run context
    /// when the gate is built; `None` falls back to the calling task's.
    dispatch: Option<std::sync::Weak<crate::core::runtime::CoreContext>>,
    /// Immutable configuration supplied by the owning host invocation.
    screening_config: Option<Arc<crate::config::Config>>,
    /// Only a root that owns settlement of its headless child tree may use
    /// recursive delegation as orchestration control under the Cron policy.
    /// The Cron origin check remains mandatory at authorization time.
    headless_descendant_settlement: bool,
    /// Set on the root session the cron scheduler built for a job whose agent
    /// opted into scheduled actions, and on the native gate of a direct child
    /// the sub-agent runner granted it to. Together with a
    /// `TrustedAutomationSource::CronActions` origin and a run depth of 0 or 1
    /// it lifts the read-only Cron stage; every later stage still applies.
    scheduled_actions: bool,
    /// The run's shell is jailed (`OpenHumanRunContext::shell_jailed`: its own
    /// mode is `Sandboxed`, or a run above it is), so its commands run inside
    /// the kernel jail and TinySecurity's lexical protected-path floor is
    /// waived for them (`SecurityPolicy::check_jailed_command`). The shell
    /// re-checks at execution and refuses again if the command would land on
    /// the host after all.
    sandboxed_shell: bool,
    #[cfg(test)]
    approval_gate: Option<Arc<ApprovalGate>>,
}

impl OpenHumanSecurityGate {
    /// Builds a gate over `policy` and the runner's shared `tool_sets`.
    ///
    /// `tool_sets` is not optional on purpose. Without it a tool name cannot be
    /// mapped to a permission level or an external-effect classification, and
    /// the only honest answer to "may this unknown thing run?" is no. Passing
    /// an empty vec therefore denies everything rather than silently degrading
    /// to allow-by-default.
    pub fn new(policy: Arc<SecurityPolicy>, tool_sets: Vec<Arc<Vec<Box<dyn Tool>>>>) -> Self {
        Self {
            policy,
            tool_policy: None,
            tool_sets,
            pending_audit: Mutex::new(HashMap::new()),
            screens_input: true,
            approval: ApprovalTurnContext::default(),
            dispatch: None,
            screening_config: None,
            headless_descendant_settlement: false,
            scheduled_actions: false,
            sandboxed_shell: false,
            #[cfg(test)]
            approval_gate: None,
        }
    }

    /// Parks on `gate` instead of the process-global approval gate.
    #[cfg(test)]
    pub(crate) fn with_approval_gate(mut self, gate: Arc<ApprovalGate>) -> Self {
        self.approval_gate = Some(gate);
        self
    }

    fn approval_gate(&self) -> Option<Arc<ApprovalGate>> {
        #[cfg(test)]
        if let Some(gate) = &self.approval_gate {
            return Some(Arc::clone(gate));
        }
        ApprovalGate::try_global()
    }

    /// Marks the gate as a run whose shell is jailed
    /// (`OpenHumanRunContext::shell_jailed`).
    pub(crate) fn with_sandboxed_shell(mut self, enabled: bool) -> Self {
        self.sandboxed_shell = enabled;
        self
    }

    /// Marks the gate as the root session of an opted-in scheduled-actions
    /// cron run (`cron::origin::scheduled_actions_enabled`), or as a direct
    /// child granted it (`agent::subagent_host::ops::scheduled_actions_grant`).
    pub(crate) fn with_scheduled_actions(mut self, enabled: bool) -> Self {
        self.scheduled_actions = enabled;
        self
    }

    /// Marks the gate as part of a host-owned headless root turn.
    pub(crate) fn with_headless_descendant_settlement(mut self, enabled: bool) -> Self {
        self.headless_descendant_settlement = enabled;
        self
    }

    /// Bind prompt screening to the configuration supplied by the owning host.
    /// This authority takes precedence over another task's ambient context.
    pub fn with_config(mut self, config: Arc<crate::config::Config>) -> Self {
        self.screening_config = Some(config);
        self
    }

    /// Binds the owning turn's dispatch context.
    pub fn with_dispatch(mut self, dispatch: DispatchCtx) -> Self {
        self.dispatch = dispatch.downgrade();
        self
    }

    /// Binds the owning turn's approval context, so a parked approval is routed
    /// to the turn's chat surface and stamped with its flow run.
    pub fn with_approval(mut self, approval: ApprovalTurnContext) -> Self {
        self.approval = approval;
        self
    }

    /// Whether this gate screens the turn's input. A host-only turn reading
    /// untrusted data (`OpenHumanRunContext::untrusted_input_turn`) passes
    /// `false`: its input is data, not instructions.
    pub fn with_input_screening(mut self, screens_input: bool) -> Self {
        self.screens_input = screens_input;
        self
    }

    /// Attaches the session's channel permission boundary.
    pub fn with_tool_policy(mut self, session: Arc<ToolPolicySession>) -> Self {
        self.tool_policy = Some(session);
        self
    }

    /// Removes and returns the `pending_approvals` request id this gate
    /// recorded for `call_id`, if it granted an approval for that call.
    ///
    /// The executor calls this once the tool resolves and passes the id to
    /// [`ApprovalGate::record_execution`], completing the before-and-after
    /// audit row (#2135). Draining is deliberate: an id is valid for exactly
    /// one terminal record, and leaving it behind would grow the map for the
    /// life of the session.
    ///
    /// `None` means there is nothing to record — the call was auto-approved via
    /// the session allowlist, was never prompted, or carried no `call_id`.
    pub fn take_audit_request_id(&self, call_id: &str) -> Option<String> {
        self.pending_audit
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(call_id)
    }

    /// The policy to answer this call against: the agent's or the live one when
    /// installed, else the constructor snapshot.
    fn effective_policy(&self) -> Arc<SecurityPolicy> {
        crate::security::live_policy::effective_in(&DispatchCtx::from_weak(self.dispatch.as_ref()))
            .unwrap_or_else(|| self.policy.clone())
    }

    /// Hand the answers TinySecurity gave for `evaluated` to the constructor
    /// policy, which the session's tools hold, when the two are different
    /// instances. The tools' sync gates read only their own cached answers.
    ///
    /// `false` when `evaluated` sets the tools' questions differently (the
    /// autonomy settings changed during the session): the tools would check
    /// paths against settings no longer in force, so the caller refuses.
    fn share_answers(&self, evaluated: &Arc<SecurityPolicy>) -> bool {
        if Arc::ptr_eq(evaluated, &self.policy) {
            return true;
        }
        if self.settings_changed(evaluated) {
            tracing::warn!(
                target: "tinyagents",
                "[tinyagents::host::security] the autonomy settings changed during this session; refusing the call"
            );
            return false;
        }
        self.policy.adopt_answers_from(evaluated);
        true
    }

    /// Whether `evaluated` sets the tools' questions differently from the
    /// constructor policy the session's tools hold.
    fn settings_changed(&self, evaluated: &Arc<SecurityPolicy>) -> bool {
        !Arc::ptr_eq(evaluated, &self.policy) && !self.policy.decides_tools_like(evaluated)
    }

    /// The origin of the turn this gate authorizes for: the run's own context
    /// when it carries one, else the calling task's turn scope.
    fn turn_origin(&self) -> Option<crate::core::runtime::turn_origin::AgentTurnOrigin> {
        DispatchCtx::from_weak(self.dispatch.as_ref()).turn_origin_or_scoped()
    }

    /// Finds the registered [`Tool`] named `name`, if any.
    fn resolve_tool(&self, name: &str) -> Option<&dyn Tool> {
        self.tool_sets
            .iter()
            .flat_map(|set| set.iter())
            .find(|t| t.name() == name)
            .map(|t| t.as_ref())
    }

    /// The channel-permission verdict for `tool_name`, or `None` when this
    /// session carries no tool policy.
    ///
    /// `RequireApproval` returns [`ToolPolicyVerdict::RequireApproval`], which
    /// the caller routes to the approval park.
    ///
    /// It previously returned "no verdict" on the theory that the call would
    /// fall through to the park anyway. **It does not.** The park is reached
    /// only from the `shell` branch and the external-effect branch, so any
    /// other tool with a `RequireApproval` channel decision reached the end of
    /// `authorize_tool` and was allowed with nobody asked. That is the opposite
    /// of the host's own semantics: `agent_tool_policy::engine` puts
    /// `RequireApproval` in `blocked_tool_names` alongside `Deny`, and the
    /// runtime-side middleware renders it as `PolicyDenial::ApprovalRequired`.
    fn tool_policy_verdict(&self, tool_name: &str) -> ToolPolicyVerdict {
        let Some(session) = self.tool_policy.as_ref() else {
            return ToolPolicyVerdict::Allow;
        };
        let decision = session.decision_for(tool_name);
        match decision.action {
            ToolPolicyAction::Allow => ToolPolicyVerdict::Allow,
            ToolPolicyAction::RequireApproval => ToolPolicyVerdict::RequireApproval,
            // `HideFromPrompt` is a denial too: a tool the model was never shown
            // and named anyway is the case this boundary exists for.
            ToolPolicyAction::Deny | ToolPolicyAction::HideFromPrompt => ToolPolicyVerdict::Deny(
                PolicyDenial::SessionForbidden {
                    tool: tool_name,
                    required: decision.required_permission,
                    allowed: decision.allowed_permission,
                    channel: &session.profile.channel,
                }
                .render(),
            ),
        }
    }

    /// The allow-shaped answer for a call that reached the end of the stages.
    ///
    /// Reports `Prompted { approved: true }` rather than a bare `Allow` when a
    /// human already approved this call at the channel stage, so the runtime is
    /// told a person was consulted instead of being shown a decision that looks
    /// automatic.
    fn settled(&self, channel_approved: bool) -> GateDecision {
        if channel_approved {
            GateDecision::Prompted { approved: true }
        } else {
            GateDecision::Allow
        }
    }

    /// The allow-shaped answer for a call that passed every stage, parked first
    /// when its turn's origin requires approval.
    async fn finish(
        &self,
        call: &ToolCallRequest,
        channel_approved: bool,
        origin_review: bool,
    ) -> GateDecision {
        if origin_review {
            tracing::debug!(
                target: "tinyagents",
                tool = %call.tool_name,
                "[tinyagents::host::security] origin requires approval; parking"
            );
            return self.park_once(call, channel_approved).await;
        }
        self.settled(channel_approved)
    }

    /// Parks for approval unless this call was already approved.
    ///
    /// The channel policy and a later stage can both want a prompt for the same
    /// call. Asking twice would show the user two cards for one action and, with
    /// a one-shot approval, let the second request expire — so an approval
    /// already granted stands.
    async fn park_once(&self, call: &ToolCallRequest, already_approved: bool) -> GateDecision {
        if already_approved {
            tracing::debug!(
                target: "tinyagents",
                tool = %call.tool_name,
                "[tinyagents::host::security] already approved at the channel stage; not \
                 prompting again"
            );
            return GateDecision::Prompted { approved: true };
        }
        self.park_for_approval(call).await
    }

    /// Parks the turn on the human approval flow and reports how it settled.
    ///
    /// An approval returns [`GateDecision::Prompted`]; a refusal — a Deny, the
    /// TTL timeout, or a dropped channel, all of which `ApprovalGate` renders as
    /// a `Deny` — returns [`GateDecision::Deny`] via [`decision_for_outcome`].
    /// A `Prompted { approved: false }` carries no reason, so the harness fell
    /// back to a bare "tool call was not approved": the model then asked the
    /// user to approve, or reached the same result through `shell` instead.
    /// The Deny text gives it the parity `ApprovalSecurityMiddleware` already
    /// had, while still never hinting that a human was (or was not) at the
    /// keyboard.
    async fn park_for_approval(&self, call: &ToolCallRequest) -> GateDecision {
        let Some(gate) = self.approval_gate() else {
            return self.without_approval_gate(call);
        };
        self.park_for_approval_on(&gate, call).await
    }

    /// The answer for a call that would park when no approval gate is
    /// installed (CLI, headless embed). A turn whose origin requires approval
    /// is refused, since nobody can give it; any other call is allowed, as
    /// mismatch (4) in the module header describes.
    fn without_approval_gate(&self, call: &ToolCallRequest) -> GateDecision {
        if origin_requires_approval(&DispatchCtx::from_weak(self.dispatch.as_ref())) {
            tracing::warn!(
                target: "tinyagents",
                tool = %call.tool_name,
                agent = %call.agent_id,
                "[tinyagents::host::security] origin requires approval but no approval gate is \
                 installed; denying"
            );
            return GateDecision::deny(
                PolicyDenial::ApprovalRequired {
                    tool: &call.tool_name,
                    policy: "flow approval",
                    reason: "This flow requires human approval, and no approval flow is \
                             available in this session.",
                }
                .render(),
            );
        }
        tracing::warn!(
            target: "tinyagents",
            tool = %call.tool_name,
            agent = %call.agent_id,
            "[tinyagents::host::security] approval gate unavailable; allowing a call that \
             would otherwise prompt"
        );
        GateDecision::Allow
    }

    /// [`Self::park_for_approval`] against an explicit gate, with this turn's
    /// approval context.
    pub(crate) async fn park_for_approval_on(
        &self,
        gate: &ApprovalGate,
        call: &ToolCallRequest,
    ) -> GateDecision {
        let target = approval_target(&call.tool_name, &call.arguments);
        tracing::debug!(
            target: "tinyagents",
            tool = %call.tool_name,
            approval_name = %target.identity,
            agent = %call.agent_id,
            call_id = ?call.call_id.as_ref().map(|c| c.as_str()),
            "[tinyagents::host::security] parking tool call on the approval gate"
        );
        // `intercept_audited`, not `intercept`: the returned id is what lets the
        // executor close the audit row later *without* raising a second
        // approval card. See mismatch (2).
        let mut turn = self.approval.clone();
        turn.origin = DispatchCtx::from_weak(self.dispatch.as_ref())
            .turn_origin()
            .filter(|origin| origin.requires_approval());
        let (outcome, request_id) = gate
            .intercept_audited_for_call(
                &turn,
                &target.identity,
                &target.summary,
                call.arguments.clone(),
                call.call_id.as_ref().map(|c| c.as_str()),
            )
            .await;
        if matches!(outcome, GateOutcome::Allow) {
            // Only an approval that persisted a row yields an id; the
            // session-allowlist shortcut returns `None` and has nothing to
            // record. A call with no `call_id` cannot be correlated back, so
            // the id is dropped rather than stored under a key no executor can
            // ask for.
            if let (Some(request_id), Some(call_id)) = (request_id, call.call_id.as_ref()) {
                self.pending_audit
                    .lock()
                    .unwrap_or_else(|poisoned| poisoned.into_inner())
                    .insert(call_id.as_str().to_string(), request_id);
            }
        }
        decision_for_outcome(&call.tool_name, outcome)
    }
}

#[path = "security_gate/authorize.rs"]
mod authorize;

#[path = "security_gate_approval.rs"]
mod approval;
use approval::decision_for_outcome;

#[path = "security_gate_impl.rs"]
mod security_gate_impl;

#[cfg(test)]
#[path = "security_gate_tests.rs"]
mod tests;
