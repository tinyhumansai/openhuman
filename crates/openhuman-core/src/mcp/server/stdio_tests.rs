use super::*;

#[test]
fn cli_help_exits_zero() {
    assert!(run_stdio_from_cli(&["--help".into()]).is_ok());
}

#[test]
fn cli_verbose_advances_to_next_arg() {
    assert!(run_stdio_from_cli(&["--verbose".into(), "--help".into()]).is_ok());
}

fn args(values: &[&str]) -> Vec<String> {
    values.iter().map(|value| (*value).to_string()).collect()
}

#[test]
fn auth_token_flag_is_rejected_and_names_the_env_var() {
    for argv in [
        args(&["--transport", "http", "--auth-token", "secret"]),
        args(&["--auth-token=secret"]),
    ] {
        let error = parse_cli(&argv, None).unwrap_err().to_string();
        assert!(error.contains(MCP_AUTH_TOKEN_ENV_VAR), "{error}");
        assert!(!error.contains("secret"), "{error}");
    }
}

#[test]
fn env_token_is_used_trimmed() {
    let cli = parse_cli(&args(&["--transport", "http"]), Some(" abc \n".into())).unwrap();
    assert_eq!(cli.transport, McpTransport::Http);
    assert_eq!(cli.auth_token.as_deref(), Some("abc"));
}

#[test]
fn blank_env_token_is_an_error() {
    let error = parse_cli(&[], Some("   ".into())).unwrap_err().to_string();
    assert!(error.contains(MCP_AUTH_TOKEN_ENV_VAR), "{error}");
}

#[test]
fn without_env_token_stdio_has_no_token() {
    let cli = parse_cli(&[], None).unwrap();
    assert_eq!(cli.transport, McpTransport::Stdio);
    assert_eq!(cli.auth_token, None);
}

#[test]
fn http_without_a_token_generates_an_owner_only_token_file() {
    let tmp = tempfile::tempdir().unwrap();
    let token = http_token_or_generate(None, tmp.path()).unwrap();
    assert_eq!(token.len(), 64);
    let path = tmp.path().join("mcp.token");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), token);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o077, 0, "unexpected mode {mode:o}");
    }
}

#[test]
fn http_with_an_operator_token_writes_no_file() {
    let tmp = tempfile::tempdir().unwrap();
    let token = http_token_or_generate(Some("operator".into()), tmp.path()).unwrap();
    assert_eq!(token, "operator");
    assert!(!tmp.path().join("mcp.token").exists());
}

#[test]
fn startup_removes_the_token_from_the_environment() {
    let _env = crate::config::TEST_ENV_LOCK.blocking_lock();
    std::env::set_var(MCP_AUTH_TOKEN_ENV_VAR, "from-env");
    assert!(run_stdio_from_cli(&args(&["--help"])).is_ok());
    assert!(std::env::var_os(MCP_AUTH_TOKEN_ENV_VAR).is_none());
}
