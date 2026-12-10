//! Gating and intercepting approval-gate replies on channels that surface
//! approvals in chat.

use crate::channels::runtime::ChannelHandle;
use crate::channels::SendMessage;
use std::sync::Arc;
use tinychannels_bus as traits;

/// Whether a channel surfaces approvals in chat: the
/// `ChannelApprovalSurfaceSubscriber` turns `ApprovalRequested` events into
/// chat messages and the user's reply flows back into the [`ApprovalGate`].
/// When `true`, the dispatch loop scopes the agent turn in an
/// [`ApprovalChatContext`] so the gate actually fires for `Prompt`-class tools,
/// and intercepts yes/no replies for parked approvals.
///
/// Driven by the provider's `chat_approvals` capability. Channels without it
/// (email, CLI, webhooks) keep the "no chat context → allow" behaviour, since
/// a prompt there would only TTL-deny every parked call.
///
/// [`ApprovalChatContext`]: crate::security::approval::ApprovalChatContext
/// [`ApprovalGate`]: crate::security::approval::ApprovalGate
pub(crate) fn channel_has_approval_surface(channel: &str) -> bool {
    crate::channels::capabilities::capabilities_for(channel).chat_approvals
}

/// If the inbound message is a yes/no reply for a parked approval on
/// this thread, route it to [`ApprovalGate::decide`] and return `true`.
/// Otherwise return `false` so the caller can dispatch the message as a
/// fresh turn (which intentionally cancels any parked approval — the
/// user is redirecting). Mirrors the web channel intercept at
/// `web_chat/`.
///
/// [`ApprovalGate::decide`]: crate::security::approval::ApprovalGate::decide
pub(super) async fn try_route_approval_reply(
    msg: &traits::ChannelMessage,
    thread_id: &str,
    target_channel: Option<&Arc<ChannelHandle>>,
) -> bool {
    let Some(gate) = crate::security::approval::ApprovalGate::try_global() else {
        return false;
    };
    let pending = gate.pending_requests_for_thread(thread_id);
    if pending.is_empty() {
        return false;
    }
    let Some(decision) = crate::security::approval::parse_approval_reply(&msg.content) else {
        return false;
    };
    let [request_id] = pending.as_slice() else {
        tracing::info!(
            "[dispatch] typed approval reply not routed: {} approvals parked channel={} thread_id={}",
            pending.len(),
            msg.channel,
            thread_id
        );
        if let Some(channel) = target_channel {
            let reply = SendMessage::new(
                crate::security::approval::SEVERAL_APPROVALS_REPLY,
                &msg.reply_target,
            )
            .in_thread(msg.thread_ts.clone());
            if let Err(error) = channel.send_with_outbound_intent(&reply).await {
                tracing::warn!(
                    channel = %msg.channel,
                    %error,
                    "[dispatch] failed to send the several-approvals reply"
                );
            }
        }
        return true;
    };
    match gate.decide(request_id, decision) {
        Ok(Some(_)) => {
            tracing::info!(
                "[dispatch] routed chat reply to approval gate channel={} thread_id={} request_id={} decision={}",
                msg.channel,
                thread_id,
                request_id,
                decision.as_str()
            );
            true
        }
        Ok(None) => {
            // The request was already decided / cleared between our
            // `pending_requests_for_thread` check and `decide`. Don't claim the
            // intercept; fall through so the reply lands as a normal turn.
            tracing::warn!(
                "[dispatch] approval reply targeted a non-pending request channel={} thread_id={} request_id={} — dispatching as fresh turn",
                msg.channel,
                thread_id,
                request_id
            );
            false
        }
        Err(err) => {
            tracing::warn!(
                "[dispatch] approval gate decide failed channel={} thread_id={} request_id={}: {err}",
                msg.channel,
                thread_id,
                request_id
            );
            false
        }
    }
}
