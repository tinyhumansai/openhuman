//! The shell that runs `command` hooks, as selected by TinyBox.
//!
//! The hook engine (`tinyagents_hooks::command`) spawns the hook process
//! itself and asks its host for a synchronous `fn(&str) -> Command`. The host
//! does not choose the shell: it asks TinyBox's `SelectShell` once, at the async
//! boundary where hooks are (re)loaded, and the factory only fills the hook's
//! command into that selection. A selection that never resolved yields a command
//! that fails to spawn, so a hook never silently runs under a different shell.

use crate::core::runtime::DispatchCtx;
use std::path::{Path, PathBuf};
use std::sync::{OnceLock, RwLock};

use tinybox_bus::ShellInvocation;

/// Stands in for the hook command while asking the module for a selection. It is
/// substituted back in verbatim wherever the module embedded it.
const PLACEHOLDER: &str = "__OPENHUMAN_HOOK_COMMAND__";

/// A program that does not exist, so an unresolved selection fails the spawn.
const UNAVAILABLE: &str = "openhuman-hook-shell-unavailable";

/// The selection, with the workspace of the profile whose reload resolved it.
fn slot() -> &'static RwLock<Option<(PathBuf, ShellInvocation)>> {
    static SLOT: OnceLock<RwLock<Option<(PathBuf, ShellInvocation)>>> = OnceLock::new();
    SLOT.get_or_init(|| RwLock::new(None))
}

/// Ask TinyBox which shell it selects and remember it for [`command`].
///
/// A failure is logged. It keeps an earlier selection of the same profile, but
/// drops one another profile resolved, so a hook never runs under that shell.
pub(super) async fn resolve(ctx: &DispatchCtx) {
    #[cfg(feature = "modules")]
    {
        let config = match ctx.load_config().await {
            Ok(config) => config,
            Err(error) => {
                log::warn!("[hooks] cannot read config to select the hook shell: {error}");
                return;
            }
        };
        let request = tinybox_bus::SelectShellRequest {
            command: PLACEHOLDER.to_owned(),
            preserve_pipeline_status: false,
            runtime_path: None,
            python_utf8: false,
        };
        match crate::modules::tinybox::select_shell(&config, request).await {
            Ok(selection) if embeds_placeholder_once(&selection) => {
                install(&config.workspace_dir, selection)
            }
            Ok(_) => {
                log::warn!("[hooks] TinyBox shell selection did not embed the hook command");
                forget_other_profile(&config.workspace_dir);
            }
            Err(error) => {
                log::warn!("[hooks] TinyBox shell selection failed: {error}");
                forget_other_profile(&config.workspace_dir);
            }
        }
    }
    #[cfg(not(feature = "modules"))]
    log::warn!("[hooks] built without `modules`; hook commands cannot select a shell");
}

fn install(workspace: &Path, selection: ShellInvocation) {
    log::debug!(
        "[hooks] hook shell selected flavor={:?} program_set={}",
        selection.flavor,
        !selection.program.is_empty()
    );
    *slot()
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner) =
        Some((workspace.to_path_buf(), selection));
}

/// Drop a selection another profile resolved; keep one `workspace` resolved.
fn forget_other_profile(workspace: &Path) {
    let mut slot = slot()
        .write()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if slot.as_ref().is_some_and(|(owner, _)| owner != workspace) {
        log::warn!("[hooks] dropping the hook shell the previous profile selected");
        *slot = None;
    }
}

fn embeds_placeholder_once(selection: &ShellInvocation) -> bool {
    let count = selection
        .arguments
        .iter()
        .map(String::as_str)
        .chain(selection.raw_arguments.as_deref())
        .map(|text| text.matches(PLACEHOLDER).count())
        .sum::<usize>();
    count == 1
}

/// Build the process for one hook `command` from the remembered selection.
pub(super) fn command(command: &str) -> tokio::process::Command {
    let selection = slot()
        .read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .map(|(_, selection)| selection.clone());
    let process = match selection {
        Some(selection) => from_selection(&selection, command),
        None => {
            log::warn!("[hooks] no TinyBox shell selection; the hook command will not start");
            std::process::Command::new(UNAVAILABLE)
        }
    };
    let mut process = tokio::process::Command::from(process);
    // A hook leads its own process group and dies with the handle that owns it,
    // so a deadline cannot leave its pipeline running.
    process.kill_on_drop(true);
    tinyagents_harness_tools::exec::timeout::own_process_group(process.as_std_mut());
    process
}

/// Variables a hook command never inherits.
const WITHHELD_ENVIRONMENT: [&str; 1] = ["OPENHUMAN_MCP_AUTH_TOKEN"];

fn from_selection(selection: &ShellInvocation, command: &str) -> std::process::Command {
    let mut process = std::process::Command::new(&selection.program);
    process.args(
        selection
            .arguments
            .iter()
            .map(|argument| argument.replace(PLACEHOLDER, command)),
    );
    for name in selection
        .remove_environment
        .iter()
        .map(String::as_str)
        .chain(WITHHELD_ENVIRONMENT)
    {
        process.env_remove(name);
    }
    #[cfg(windows)]
    if let Some(raw) = &selection.raw_arguments {
        use std::os::windows::process::CommandExt;
        process.raw_arg(raw.replace(PLACEHOLDER, command));
    }
    process
}

/// POSIX `sh` without TinyBox, for tests that run a live hook.
#[cfg(test)]
pub(super) fn posix_for_test(command: &str) -> tokio::process::Command {
    let mut process = tokio::process::Command::new("/bin/sh");
    process.arg("-c").arg(command).kill_on_drop(true);
    process
}

#[cfg(test)]
#[path = "shell_tests.rs"]
mod tests;
