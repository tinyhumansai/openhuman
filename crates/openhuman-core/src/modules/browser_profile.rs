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

/// Makes the profile folder readable by this account only (mode 0700 on
/// Unix), creating it when missing.
///
/// # Errors
///
/// Returns a message without the path when the folder is not a directory or
/// its permissions cannot be set.
pub(in crate::modules) fn ensure_private(path: &Path) -> Result<(), String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::{DirBuilderExt, PermissionsExt};

        match std::fs::metadata(path) {
            Ok(meta) if !meta.is_dir() => Err("profile path is not a folder".to_owned()),
            Ok(meta) => {
                if meta.permissions().mode() & 0o077 != 0 {
                    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
                        .map_err(|error| format!("profile folder permissions: {}", error.kind()))?;
                }
                Ok(())
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                std::fs::DirBuilder::new()
                    .recursive(true)
                    .mode(0o700)
                    .create(path)
                    .map_err(|error| format!("profile folder creation: {}", error.kind()))?;
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o700))
                    .map_err(|error| format!("profile folder permissions: {}", error.kind()))
            }
            Err(error) => Err(format!("profile folder: {}", error.kind())),
        }
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        Ok(())
    }
}

#[cfg(test)]
#[path = "browser_profile_tests.rs"]
mod tests;
