//! Host source for mid-conversation capability announcements (#6663).
//!
//! The session host retains mid-conversation integration, MCP server, and skill
//! deltas against the frozen prompt (`session_host::runtime_session::prelude`)
//! and copies them onto [`OpenHumanRunContext::availability_notes`] for each
//! turn. Wrapping [`TurnAvailabilityNotes`] in
//! [`tinyagents_hooks::lifecycle::MemoryPackMiddleware`] delivers them on every
//! model request of the turn as an ephemeral context segment (a separate system
//! message on standard models, or a cache-preserving tail injection on
//! system-hoisting models) so the user's message stays verbatim and the notes
//! are never committed to the durable transcript.

use tinyagents_hooks::lifecycle::MemoryPackSource;

use crate::agent::tinyagents::host::OpenHumanRunContext;

/// Reads this turn's drained availability notes off the OpenHuman run context.
pub(crate) struct TurnAvailabilityNotes;

impl MemoryPackSource<OpenHumanRunContext> for TurnAvailabilityNotes {
    fn injection(&self, data: &OpenHumanRunContext) -> Option<String> {
        if data.availability_notes.is_empty() {
            return None;
        }
        tracing::trace!(
            count = data.availability_notes.len(),
            "[tinyagents::mw] availability notes added to the model request"
        );
        Some(data.availability_notes.join("\n\n"))
    }
}

/// The harness middleware over [`TurnAvailabilityNotes`].
pub(crate) fn availability_notes_middleware(
) -> tinyagents_hooks::lifecycle::MemoryPackMiddleware<OpenHumanRunContext, TurnAvailabilityNotes> {
    tinyagents_hooks::lifecycle::MemoryPackMiddleware::new(TurnAvailabilityNotes)
}

/// Append this turn's ephemeral availability notes to a close/repair prompt
/// history without modifying durable history (#6663).
pub(crate) fn append_ephemeral_availability_notes(
    messages: &mut Vec<tinyinference_llm::message::Message>,
    availability_notes: &[String],
) {
    if !availability_notes.is_empty() {
        messages.push(tinyinference_llm::message::Message::system(
            availability_notes.join("\n\n"),
        ));
    }
}

#[cfg(test)]
#[path = "availability_notes_tests.rs"]
mod tests;
