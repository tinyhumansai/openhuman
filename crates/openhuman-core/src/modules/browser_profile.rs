//! Which profile folder a TinyComputer browser session opens on.

use crate::config::BrowserConfig;
use std::path::Path;

/// The profile folder a session asks for: `[browser] profile_path` under the
/// persistent profile mode, unless the client opens on a fresh profile
/// (`BrowserClient::with_fresh_profile`); `None` is a fresh, throwaway one.
pub(super) fn session_profile(browser: &BrowserConfig, fresh_profile: bool) -> Option<String> {
    if fresh_profile || browser.profile_mode != "persistent" {
        return None;
    }
    browser.profile_path.clone()
}

const PRIVATE_REFUSAL: &str = "browser profile folder must be private to this account";
const RELATIVE_REFUSAL: &str = "persistent profile requires an absolute profile_path";

/// Makes a persistent profile folder owner-only (0700 on Unix), creating it
/// when missing. `None` is a fresh profile and needs nothing. A relative path
/// is refused before anything on disk is touched.
pub(in crate::modules) fn ensure_private(profile: Option<&str>) -> Result<(), &'static str> {
    match profile {
        Some(path) if !Path::new(path).is_absolute() => Err(RELATIVE_REFUSAL),
        Some(path) => make_private(Path::new(path)).map_err(|_| PRIVATE_REFUSAL),
        None => Ok(()),
    }
}

#[cfg(unix)]
fn make_private(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

    match std::fs::metadata(path) {
        Ok(meta) if !meta.is_dir() => return Err(std::io::Error::other("not a folder")),
        Ok(meta) if meta.permissions().mode() & 0o777 == 0o700 => return Ok(()),
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => std::fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(path)?,
        Err(error) => return Err(error),
    }
    // The umask filters the mode a new folder is created with, so the final
    // mode is always set here.
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn make_private(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
#[path = "browser_profile_tests.rs"]
mod tests;
