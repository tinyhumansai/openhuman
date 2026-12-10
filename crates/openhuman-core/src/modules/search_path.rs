//! Boot loading of the registered modules staged in the directories named by
//! `OPENHUMAN_MODULE_PATH`; no other directory or file is opened.

use std::path::{Path, PathBuf};

use tinybus::module::{ModuleHost, ModuleInfo};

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

/// The library files for this platform in `dir` named for a registered
/// module, with its id. Directories and other platforms' libraries are left
/// out, so they cannot shadow a loadable library later on the path.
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
                .is_some_and(|e| e == std::env::consts::DLL_EXTENSION)
                && file.is_file()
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

/// Load the registered modules staged on the module search path, leaving out
/// disabled modules (`skip` holds their library stems) and callback-bound ones.
pub fn load_enabled(host: &ModuleHost, skip: &[String]) -> Vec<Result<ModuleInfo, tinybus::Error>> {
    let callback_bound = callback_bound_module_lib_stems();
    let mut outcomes = Vec::new();
    for dir in module_path_dirs() {
        for (file, _) in registered_artifacts(&dir) {
            if is_skipped(&file, skip) {
                log::debug!("[modules] search-path artifact skipped: component disabled");
                continue;
            }
            if is_skipped(&file, &callback_bound) {
                log::debug!("[modules] callback-bound module deferred until requested");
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
