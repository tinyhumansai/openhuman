//! Scoped callbacks used by the compiled TinyChannels progressive engine for
//! hosted relay turns. Each admitted turn registers a callback that captures
//! the trusted tenant/account/conversation address; request metadata cannot
//! choose a destination. Turns sharing a runtime are routed by turn id, and
//! the routed turn still verifies the full scope.

use std::collections::HashMap;
use std::sync::Arc;

use tinybus::Error;
use tinychannels_bus::{
    module_progressive::{ProgressiveTransportRequest, ProgressiveTransportResult},
    ChannelBackendRequest, ChannelBackendResult,
};

use super::channel::RelayChannel;

pub(crate) struct RelayProgressiveTransport {
    ctx: crate::core::runtime::DispatchCtx,
    channel: Arc<RelayChannel>,
    channel_ref: tinychannels_bus::ChannelRef,
    conversation: tinychannels_bus::ConversationRef,
    turn_id: String,
    projection: Arc<crate::web_chat::Surface>,
}

impl RelayProgressiveTransport {
    pub(crate) fn new(
        ctx: crate::core::runtime::DispatchCtx,
        channel: Arc<RelayChannel>,
        channel_ref: tinychannels_bus::ChannelRef,
        conversation: tinychannels_bus::ConversationRef,
        turn_id: String,
        projection: Arc<crate::web_chat::Surface>,
    ) -> Self {
        Self {
            ctx,
            channel,
            channel_ref,
            conversation,
            turn_id,
            projection,
        }
    }

    pub(crate) fn turn_id(&self) -> &str {
        &self.turn_id
    }

    fn check_scope(
        &self,
        route: &str,
        turn_id: Option<&str>,
        channel_ref: Option<&tinychannels_bus::ChannelRef>,
        conversation: Option<&tinychannels_bus::ConversationRef>,
    ) -> tinybus::Result<()> {
        // The module keys a scoped output by the provider id; the conversation
        // is verified separately through the full scope below.
        if route != self.channel_ref.id
            || turn_id != Some(self.turn_id.as_str())
            || channel_ref != Some(&self.channel_ref)
            || conversation != Some(&self.conversation)
        {
            return Err(Error::failed("hosted relay output scope mismatch"));
        }
        Ok(())
    }

    async fn dispatch(
        &self,
        request: ProgressiveTransportRequest,
    ) -> tinybus::Result<ProgressiveTransportResult> {
        match request {
            ProgressiveTransportRequest::OutputEvent {
                channel,
                turn_id,
                channel_ref,
                conversation,
                sequence,
                event,
            } => {
                self.check_scope(
                    &channel,
                    turn_id.as_deref(),
                    channel_ref.as_ref(),
                    conversation.as_ref(),
                )?;
                // Typed deliveries (final message, media, voice note) are the
                // hosted delivery: the gateway owns the provider send, so the
                // callback accepts each one (no provider receipt) and the
                // module does not resend it.
                let delivery = outbound_delivery(event.as_ref());
                // Project canonical events through the same compiled web
                // adapter used by desktop and TUI turns.
                self.projection.output(*event).await;
                if let Some((parts, text)) = delivery {
                    self.channel.publish_typed_reply(
                        &self.ctx,
                        &self.channel_ref,
                        &self.conversation,
                        &self.turn_id,
                        sequence,
                        0,
                        &format!("{}:{sequence}:0", self.turn_id),
                        &parts,
                        &text,
                    );
                    return Ok(ProgressiveTransportResult::Accepted);
                }
                Ok(ProgressiveTransportResult::Acknowledged)
            }
            ProgressiveTransportRequest::SendTyped {
                channel,
                turn_id,
                channel_ref,
                conversation,
                sequence,
                segment_index,
                idempotency_key,
                parts,
                text,
            } => {
                self.check_scope(
                    &channel,
                    turn_id.as_deref(),
                    channel_ref.as_ref(),
                    conversation.as_ref(),
                )?;
                let (Some(sequence), Some(segment_index), Some(idempotency_key)) =
                    (sequence, segment_index, idempotency_key)
                else {
                    return Err(Error::failed("hosted relay send has no typed identity"));
                };
                if idempotency_key.is_empty() || idempotency_key.len() > 128 {
                    return Err(Error::failed("hosted relay send identity is invalid"));
                }
                self.channel.publish_typed_reply(
                    &self.ctx,
                    &self.channel_ref,
                    &self.conversation,
                    &self.turn_id,
                    sequence,
                    segment_index,
                    &idempotency_key,
                    &parts,
                    &text,
                );
                Ok(ProgressiveTransportResult::Accepted)
            }
            _ => Err(Error::failed("hosted relay operation is unavailable")),
        }
    }
}

/// The hosted turns registered on one shared callback runtime, by turn id.
#[derive(Clone, Default)]
pub(crate) struct RelayTurns(
    Arc<std::sync::Mutex<HashMap<String, Arc<RelayProgressiveTransport>>>>,
);

impl RelayTurns {
    pub(crate) fn insert(&self, transport: RelayProgressiveTransport) -> anyhow::Result<()> {
        let mut turns = self.0.lock().unwrap_or_else(|e| e.into_inner());
        anyhow::ensure!(
            !turns.contains_key(&transport.turn_id),
            "hosted relay turn is already open"
        );
        turns.insert(transport.turn_id.clone(), Arc::new(transport));
        Ok(())
    }

    pub(crate) fn remove(&self, turn_id: &str) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(turn_id);
    }

    fn get(&self, turn_id: Option<&str>) -> tinybus::Result<Arc<RelayProgressiveTransport>> {
        turn_id
            .and_then(|turn_id| {
                self.0
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .get(turn_id)
                    .cloned()
            })
            .ok_or_else(|| Error::failed("hosted relay output scope mismatch"))
    }
}

#[tinybus::interface(name = "ai.tinyhumans.tinychannels.ChannelsHost")]
impl RelayTurns {
    async fn dispatch_controller_backend(
        &self,
        request: ChannelBackendRequest,
    ) -> tinybus::Result<ChannelBackendResult> {
        let ChannelBackendRequest::ProgressiveTransport(request) = request else {
            return Err(Error::failed(
                "hosted relay callback capability unavailable",
            ));
        };
        let turn_id = match request.as_ref() {
            ProgressiveTransportRequest::OutputEvent { turn_id, .. }
            | ProgressiveTransportRequest::SendTyped { turn_id, .. } => turn_id.as_deref(),
            _ => return Err(Error::failed("hosted relay operation is unavailable")),
        };
        let transport = self.get(turn_id)?;
        Ok(ChannelBackendResult::ProgressiveTransport(Box::new(
            transport.dispatch(*request).await?,
        )))
    }
}

/// The ordered provider parts and plain text a delivery-bearing output event
/// carries, mirroring the module's own typed projection. Other events carry no
/// provider delivery.
fn outbound_delivery(
    event: &tinychannels_bus::module_progressive::ChannelOutputEvent,
) -> Option<(Vec<tinychannels_bus::OutboundContentPart>, String)> {
    use tinychannels_bus::module_progressive::ChannelOutputEvent as Event;
    use tinychannels_bus::{ContentPart, OutboundContentPart, OutboundVoice};
    let text_part = |text: &str| OutboundContentPart::Content {
        part: ContentPart::Text {
            text: text.to_owned(),
            markdown_dialect: None,
        },
    };
    match event {
        Event::FinalMessage { text, parts, .. } => {
            let parts = if parts.is_empty() {
                vec![text_part(text)]
            } else {
                parts.clone()
            };
            Some((parts, text.clone()))
        }
        Event::Media { text, parts } => {
            let mut outbound: Vec<OutboundContentPart> =
                text.iter().map(|text| text_part(text)).collect();
            outbound.extend(
                parts
                    .iter()
                    .cloned()
                    .map(|part| OutboundContentPart::Content { part }),
            );
            Some((outbound, text.clone().unwrap_or_default()))
        }
        Event::VoiceNote { text, voice } => {
            let text = text.clone().or_else(|| {
                voice
                    .transcript
                    .as_ref()
                    .map(|transcript| transcript.text.clone())
            });
            let mut outbound: Vec<OutboundContentPart> =
                text.iter().map(|text| text_part(text)).collect();
            outbound.push(OutboundContentPart::Voice {
                voice: OutboundVoice::Media {
                    media: voice.media.clone(),
                    codec: voice.codec.clone(),
                    duration_ms: voice.duration_ms,
                },
            });
            Some((outbound, text.unwrap_or_default()))
        }
        _ => None,
    }
}

#[cfg(test)]
#[path = "progressive_tests.rs"]
mod tests;
