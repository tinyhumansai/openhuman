//! Scoped async preparation for typed sub-agent prompt rendering.

use super::{AgentDefinition, PromptContext, SubagentRunError};
use crate::agent::subagent_host::tool_prep::load_prompt_source;

/// One spawn's snapshot of the host config, loaded once by [`super::run_subagent`].
///
/// Threading it in as a parameter keeps all prompt, model and context decisions
/// on the same profile snapshot without giving the generic runtime file access.
pub(super) type LoadedConfig = Result<std::sync::Arc<crate::config::Config>, String>;

/// Load and render a typed sub-agent prompt using this spawn's config snapshot.
pub(super) async fn load_typed_prompt_source(
    definition: &AgentDefinition,
    _config: &LoadedConfig,
    mut prompt_context: PromptContext<'_>,
) -> Result<String, SubagentRunError> {
    #[cfg(feature = "flows")]
    let flow_archetype_text = crate::agent::prompts::flow_archetype::load_for_definition(
        _config.as_ref().ok().map(|config| config.as_ref()),
        definition,
    )
    .await?;
    #[cfg(not(feature = "flows"))]
    let flow_archetype_text: Option<String> = None;

    prompt_context.flow_archetype_text = flow_archetype_text.as_deref();
    load_prompt_source(definition, &prompt_context)
}

/// The task text a `subagentStart` hook sees: the forwarded context is
/// included whenever the child receives it. A fresh run receives it with the
/// task; a reused session receives it in the follow-up message appended to its
/// history; a checkpoint resume replays saved history that does not carry it.
pub(super) fn hook_task_text(options: &super::SubagentRunOptions, task_prompt: &str) -> String {
    // Trimmed the same way the spawn prompt and the reused-session follow-up
    // are built, so a padded context is still found in the follow-up.
    let Some(context) = options
        .context
        .as_deref()
        .map(str::trim)
        .filter(|context| !context.is_empty())
    else {
        return task_prompt.to_owned();
    };
    let delivered = options.initial_history.as_ref().is_none_or(|history| {
        history
            .iter()
            .any(|message| message.content.contains(context))
    });
    if delivered {
        format!("[Context]\n{context}\n\n{task_prompt}")
    } else {
        task_prompt.to_owned()
    }
}
