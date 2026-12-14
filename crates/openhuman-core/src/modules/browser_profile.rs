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
        Some(path) => make_private(Path::new(path)).map_err(|error| {
            tracing::debug!(
                kind = ?error.kind(),
                %error,
                "[browser_profile] making the profile folder private failed"
            );
            PRIVATE_REFUSAL
        }),
        None => Ok(()),
    }
}

#[cfg(unix)]
fn make_private(path: &Path) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

    let private = || std::fs::Permissions::from_mode(0o700);
    match std::fs::metadata(path) {
        Ok(meta) if !meta.is_dir() => return Err(std::io::Error::other("not a folder")),
        Ok(meta) if meta.permissions().mode() & 0o777 == 0o700 => return Ok(()),
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            // Each missing folder is created and made owner-only before its
            // child, since the umask filters a new folder's mode and could
            // leave an ancestor the owner cannot enter. Existing ancestors
            // are left as they are.
            let missing: Vec<&Path> = path.ancestors().take_while(|dir| !dir.exists()).collect();
            for dir in missing.into_iter().rev() {
                match std::fs::DirBuilder::new().mode(0o700).create(dir) {
                    Ok(()) => std::fs::set_permissions(dir, private())?,
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
                    Err(error) => return Err(error),
                }
            }
        }
        Err(error) => return Err(error),
    }
    std::fs::set_permissions(path, private())
}

#[cfg(not(unix))]
fn make_private(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

#[cfg(test)]
#[path = "browser_profile_tests.rs"]
mod tests;
