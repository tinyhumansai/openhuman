use super::*;

fn args(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_string()).collect()
}

#[test]
fn cli_help_is_parsed_after_other_flags() {
    assert_eq!(parse_cli(&args(&["--help"])).unwrap(), None);
    assert_eq!(parse_cli(&args(&["--verbose", "--help"])).unwrap(), None);
}

#[test]
fn auth_token_flag_is_rejected_and_names_the_env_var() {
    for argv in [
        args(&["--transport", "http", "--auth-token", "secret"]),
        args(&["--auth-token=secret"]),
    ] {
        let error = parse_cli(&argv).unwrap_err().to_string();
        assert!(error.contains(MCP_AUTH_TOKEN_ENV_VAR), "{error}");
        assert!(!error.contains("secret"), "{error}");
    }
}

#[test]
fn startup_removes_the_token_from_the_environment_even_for_help() {
    let _env = crate::config::TEST_ENV_LOCK.blocking_lock();
    std::env::set_var(MCP_AUTH_TOKEN_ENV_VAR, "from-env");
    assert!(run_stdio_from_cli(&args(&["--help"])).is_ok());
    assert!(std::env::var_os(MCP_AUTH_TOKEN_ENV_VAR).is_none());
}

#[cfg(unix)]
#[test]
fn a_non_utf8_env_token_does_not_break_help() {
    use std::os::unix::ffi::OsStringExt;
    let _env = crate::config::TEST_ENV_LOCK.blocking_lock();
    std::env::set_var(
        MCP_AUTH_TOKEN_ENV_VAR,
        std::ffi::OsString::from_vec(vec![0xff, 0xfe]),
    );
    assert!(run_stdio_from_cli(&args(&["--help"])).is_ok());
    assert!(std::env::var_os(MCP_AUTH_TOKEN_ENV_VAR).is_none());
}

#[cfg(feature = "http-server")]
mod http_token {
    use super::super::{env_token, stored_or_new_token, MCP_AUTH_TOKEN_ENV_VAR};

    #[test]
    fn env_token_is_trimmed_and_blank_is_an_error() {
        assert_eq!(
            env_token(Some(" abc \n".into())).unwrap().as_deref(),
            Some("abc")
        );
        let error = env_token(Some("   ".into())).unwrap_err().to_string();
        assert!(error.contains(MCP_AUTH_TOKEN_ENV_VAR), "{error}");
        assert_eq!(env_token(None).unwrap(), None);
    }

    #[test]
    fn a_missing_token_file_is_generated_owner_only_and_then_reused() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("mcp.token");
        let token = stored_or_new_token(&path).unwrap();
        assert_eq!(token.len(), 64);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), token);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o077, 0, "unexpected mode {mode:o}");
        }
        assert_eq!(stored_or_new_token(&path).unwrap(), token);
    }

    #[cfg(unix)]
    #[test]
    fn a_token_file_readable_by_others_is_replaced() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("mcp.token");
        std::fs::write(&path, "shared").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        let token = stored_or_new_token(&path).unwrap();
        assert_ne!(token, "shared");
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "unexpected mode {mode:o}");
    }
}
