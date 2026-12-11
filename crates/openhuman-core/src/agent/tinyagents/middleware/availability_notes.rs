//! Host source for mid-conversation capability announcements (#6663).
//!
//! The session host drains pending integration, MCP server, and skill
//! availability notes before the turn runs (`session_host::runtime_session::prelude`)
//! and parks them on [`OpenHumanRunContext::availability_notes`]. Wrapping
//! [`TurnAvailabilityNotes`] in [`tinyagents_hooks::lifecycle::MemoryPackMiddleware`]
//! delivers them on every model request of the turn as an ephemeral context
//! segment (a separate system message on standard models, or a cache-preserving
//! tail injection on system-hoisting models) so the user's message stays
//! verbatim and the notes are never committed to the durable transcript.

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

#[cfg(test)]
#[path = "availability_notes_tests.rs"]
mod tests;
