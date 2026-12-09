//! Search-path loading for registered modules.
//!
//! The search path is the directories named in `OPENHUMAN_MODULE_PATH` and
//! nothing else. Within them only a library file named for a registry record
//! is opened; any other file is left alone. A disabled component's library is
//! skipped without opening it, and callback-bound modules are left for the
//! `ensure_loaded` path, which installs their host binding before loading.

use std::path::{Path, PathBuf};

use tinybus::module::{ModuleHost, ModuleInfo};

/// Library stems of the modules that need host-supplied configuration at
/// load.
pub fn configured_module_lib_stems() -> Vec<String> {
    super::ops::CALLBACK_BOUND_MODULES
        .into_iter()
        .filter_map(super::registry::find)
        .flat_map(|record| {
            let stem = record.source.lib_name.to_string();
            [
                stem.clone(),
                format!("lib{stem}"),
                format!("{stem}_module"),
                format!("lib{stem}_module"),
            ]
        })
        .collect()
}

/// Modules whose first admission must include a retained host callback
/// binding. Their search-path artifacts remain available to the normal
/// `ensure_loaded` path, which installs that binding before loading.
fn callback_bound_module_lib_stems() -> Vec<String> {
    super::ops::CALLBACK_BOUND_MODULES
        .into_iter()
        .filter_map(super::registry::find)
        .flat_map(|record| {
            let stem = record.source.lib_name.to_string();
            [
                stem.clone(),
                format!("lib{stem}"),
                format!("{stem}_module"),
                format!("lib{stem}_module"),
            ]
        })
        .collect()
}

fn should_defer_to_host_callback(path: &Path) -> bool {
    is_skipped(path, &callback_bound_module_lib_stems())
}

fn module_id_for_artifact(path: &Path) -> Option<&'static str> {
    let stem = path.file_stem()?.to_str()?;
    let stem = stem.strip_prefix("lib").unwrap_or(stem);
    let stem = stem.strip_suffix("_module").unwrap_or(stem);
    super::registry::ALL.iter().find_map(|record| {
        (record.id == stem || record.source.lib_name == stem).then_some(record.id)
    })
}

/// Whether `path` is a library file whose stem is in `skip`.
fn is_skipped(path: &Path, skip: &[String]) -> bool {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .is_some_and(|stem| skip.iter().any(|s| s == stem))
}

const MODULE_PATH_ENV: &str = "OPENHUMAN_MODULE_PATH";

/// The existing directories named in `OPENHUMAN_MODULE_PATH`, in order.
fn module_path_dirs() -> Vec<PathBuf> {
    std::env::var_os(MODULE_PATH_ENV)
        .map(|dirs| {
            std::env::split_paths(&dirs)
                .filter(|dir| dir.is_dir())
                .collect()
        })
        .unwrap_or_default()
}

/// The library files in `dir` named for a registered module, with its id.
fn registered_artifacts(dir: &Path) -> Vec<(PathBuf, &'static str)> {
    let mut files: Vec<_> = match std::fs::read_dir(dir) {
        Ok(entries) => entries.filter_map(|e| e.ok().map(|e| e.path())).collect(),
        Err(_) => Vec::new(),
    };
    files.sort();
    files
        .into_iter()
        .filter(|file| {
            file.extension()
                .is_some_and(|e| matches!(e.to_str(), Some("so" | "dylib" | "dll")))
        })
        .filter_map(|file| {
            let id = module_id_for_artifact(&file)?;
            Some((file, id))
        })
        .collect()
}

/// The artifact staged for module `id` on the module search path, if any.
pub(super) fn staged_artifact(id: &str) -> Option<PathBuf> {
    module_path_dirs()
        .iter()
        .flat_map(|dir| registered_artifacts(dir))
        .find_map(|(file, staged)| (staged == id).then_some(file))
}

/// Load the registered modules staged on the module search path, supplying
/// host config to modules that need it.
///
/// `skip` holds the library stems of disabled modules.
pub async fn load_enabled<F, Fut>(
    host: &ModuleHost,
    skip: &[String],
    module_config: F,
) -> Vec<Result<ModuleInfo, tinybus::Error>>
where
    F: Fn(&str) -> Fut,
    Fut: std::future::Future<Output = serde_json::Value>,
{
    let configured = configured_module_lib_stems();
    let callback_bound = callback_bound_module_lib_stems();
    let mut outcomes = Vec::new();
    for dir in module_path_dirs() {
        for (file, id) in registered_artifacts(&dir) {
            if is_skipped(&file, skip) {
                log::debug!("[modules] search-path artifact skipped: component disabled");
                continue;
            }
            if is_skipped(&file, &callback_bound) {
                log::debug!("[modules] callback-bound module deferred until requested");
                continue;
            }
            if is_skipped(&file, &configured) {
                outcomes.push(host.load_file_with_config(&file, module_config(id).await));
                continue;
            }
            outcomes.push(host.load_file(&file));
        }
    }
    outcomes
}

#[cfg(test)]
#[path = "search_path_tests.rs"]
mod tests;
