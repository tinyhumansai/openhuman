use anyhow::{bail, Result};
// `SocketAddr` + the `http` transport are only reached by the `--transport http`
// arm, which is axum-only and gated with `http-server` (#5048). The stdio arm
// (the default, used by Claude Desktop / Cursor) works under `mcp` alone.
#[cfg(feature = "http-server")]
use std::net::SocketAddr;

use crate::core::logging::CliLogDefault;

#[cfg(feature = "http-server")]
use super::http::{serve_http, HttpServerConfig};
use super::module::ServerSession;

/// Environment variable carrying the bearer the HTTP transport requires.
pub const MCP_AUTH_TOKEN_ENV_VAR: &str = "OPENHUMAN_MCP_AUTH_TOKEN";

#[cfg(feature = "http-server")]
const MCP_TOKEN_FILE: &str = "mcp.token";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum McpTransport {
    Stdio,
    Http,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct McpCli {
    verbose: bool,
    transport: McpTransport,
    bind_host: String,
    port: u16,
}

/// Parse the `mcp` arguments; `None` means help was requested.
fn parse_cli(args: &[String]) -> Result<Option<McpCli>> {
    let mut cli = McpCli {
        verbose: false,
        transport: McpTransport::Stdio,
        bind_host: "127.0.0.1".to_string(),
        port: 9300,
    };

    let mut index = 0usize;
    while index < args.len() {
        match args[index].as_str() {
            "-v" | "--verbose" => {
                cli.verbose = true;
                index += 1;
            }
            "--transport" => {
                let value = args
                    .get(index + 1)
                    .ok_or_else(|| anyhow::anyhow!("missing value for --transport"))?;
                cli.transport = match value.as_str() {
                    "stdio" => McpTransport::Stdio,
                    "http" => McpTransport::Http,
                    other => bail!("unknown --transport value `{other}` (expected stdio or http)"),
                };
                index += 2;
            }
            "--host" => {
                cli.bind_host = args
                    .get(index + 1)
                    .ok_or_else(|| anyhow::anyhow!("missing value for --host"))?
                    .clone();
                index += 2;
            }
            "--port" => {
                let raw = args
                    .get(index + 1)
                    .ok_or_else(|| anyhow::anyhow!("missing value for --port"))?;
                cli.port = raw
                    .parse()
                    .map_err(|_| anyhow::anyhow!("invalid --port value `{raw}`"))?;
                index += 2;
            }
            arg if arg == "--auth-token" || arg.starts_with("--auth-token=") => bail!(
                "--auth-token is not accepted on the command line; set {MCP_AUTH_TOKEN_ENV_VAR} instead"
            ),
            "-h" | "--help" => return Ok(None),
            other => bail!("unknown mcp arg: {other}"),
        }
    }
    Ok(Some(cli))
}

#[cfg(feature = "http-server")]
fn env_token(value: Option<std::ffi::OsString>) -> Result<Option<String>> {
    let Some(value) = value else {
        return Ok(None);
    };
    let value = value
        .into_string()
        .map_err(|_| anyhow::anyhow!("{MCP_AUTH_TOKEN_ENV_VAR} is not valid UTF-8"))?;
    let token = value.trim();
    if token.is_empty() {
        bail!("{MCP_AUTH_TOKEN_ENV_VAR} is set but empty");
    }
    if !is_header_safe(token) {
        bail!("{MCP_AUTH_TOKEN_ENV_VAR} must contain only printable ASCII characters");
    }
    Ok(Some(token.to_string()))
}

#[cfg(feature = "http-server")]
fn is_header_safe(token: &str) -> bool {
    token.bytes().all(|byte| byte.is_ascii_graphic())
}

/// The token stored in `path` when it is a private regular file of ours;
/// otherwise a new token written there owner-only.
#[cfg(feature = "http-server")]
fn stored_or_new_token(path: &std::path::Path) -> Result<String> {
    if let Some(token) = read_private_token(path) {
        log::debug!(
            "[mcp_server] reusing the bearer token at {}",
            path.display()
        );
        return Ok(token);
    }
    let _lock = crate::security::secret_storage::file_store::lock_for_write(path)?;
    if let Some(token) = read_private_token(path) {
        return Ok(token);
    }
    let token = crate::core::auth::generate_token();
    crate::core::auth::write_token_file(path, &token)?;
    log::warn!(
        "[mcp_server] no {MCP_AUTH_TOKEN_ENV_VAR} set; generated an owner-only bearer token at {}",
        path.display()
    );
    Ok(token)
}

#[cfg(feature = "http-server")]
fn read_private_token(path: &std::path::Path) -> Option<String> {
    #[cfg(unix)]
    let mut file = {
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
            .open(path)
            .ok()?
    };
    #[cfg(not(unix))]
    let mut file = std::fs::File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    if !meta.is_file() {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        // SAFETY: `geteuid` takes no arguments and mutates no process state.
        let euid = unsafe { libc::geteuid() };
        if meta.uid() != euid || meta.mode() & 0o077 != 0 {
            return None;
        }
    }
    let mut contents = String::new();
    std::io::Read::read_to_string(&mut file, &mut contents).ok()?;
    let token = contents.trim();
    (!token.is_empty() && is_header_safe(token)).then(|| token.to_string())
}

pub fn run_stdio_from_cli(args: &[String]) -> Result<()> {
    let env_value = std::env::var_os(MCP_AUTH_TOKEN_ENV_VAR);
    let Some(cli) = parse_cli(args)? else {
        print_help();
        return Ok(());
    };

    init_mcp_logging(cli.verbose);

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;

    match cli.transport {
        McpTransport::Stdio => {
            log::debug!("[mcp_server] starting stdio MCP server");
            rt.block_on(run_stdio_module())?;
        }
        McpTransport::Http => {
            #[cfg(feature = "http-server")]
            {
                let (bind_host, port) = (&cli.bind_host, cli.port);
                let bind_addr: SocketAddr =
                    format!("{bind_host}:{port}").parse().map_err(|err| {
                        anyhow::anyhow!("invalid bind address `{bind_host}:{port}`: {err}")
                    })?;
                let env_token = env_token(env_value)?;
                rt.block_on(async {
                    let host_config = crate::config::load_config_with_timeout()
                        .await
                        .map_err(anyhow::Error::msg)?;
                    let auth_token = match env_token {
                        Some(token) => token,
                        None => stored_or_new_token(
                            &host_config.config_path.with_file_name(MCP_TOKEN_FILE),
                        )?,
                    };
                    log::debug!("[mcp_server] starting HTTP/SSE MCP server bind={bind_addr}");
                    serve_http(
                        HttpServerConfig {
                            bind_addr,
                            auth_token,
                        },
                        &host_config,
                        None,
                    )
                    .await
                })?;
            }
            #[cfg(not(feature = "http-server"))]
            {
                let _ = (&cli.bind_host, cli.port, &env_value);
                bail!("mcp --transport http unavailable: built without the http-server feature");
            }
        }
    }
    Ok(())
}

async fn run_stdio_module() -> Result<()> {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

    let config = crate::core::runtime::DispatchCtx::process_default()
        .load_config()
        .await
        .map_err(anyhow::Error::msg)?;
    let session = ServerSession::open(&config).await?;
    let cancellation = tokio_util::sync::CancellationToken::new();
    let result = async {
        let mut input = tokio::io::BufReader::new(tokio::io::stdin()).lines();
        let mut output = tokio::io::stdout();
        while let Some(line) = input.next_line().await? {
            let snapshot = session
                .submit(serde_json::Map::new(), line, &cancellation)
                .await?;
            if let tinymcp_bus::ServerOperationState::Complete {
                response: Some(response),
            } = snapshot.state
            {
                output.write_all(response.as_bytes()).await?;
                output.write_all(b"\n").await?;
                output.flush().await?;
            }
        }
        Ok::<(), anyhow::Error>(())
    }
    .await;
    let cleanup = session.close().await;
    result?;
    cleanup?;
    Ok(())
}

/// Initialize logging for the MCP server.
///
/// MCP servers run as subprocesses of clients (Claude Desktop, Cursor, …) which
/// surface the server's stderr to the user when something goes wrong. We
/// therefore always install the tracing subscriber — otherwise `log::error!` /
/// `log::warn!` events get silently dropped and field-debugging requires
/// re-running with `--verbose`.
///
/// Default level is `warn` to keep the stderr stream quiet under normal use
/// while still surfacing problems; `--verbose` promotes it to `debug` so
/// `[mcp_server]` traces become visible. A user-set `RUST_LOG` always wins.
fn init_mcp_logging(verbose: bool) {
    if std::env::var_os("RUST_LOG").is_none() {
        let level = if verbose { "debug" } else { "warn" };
        std::env::set_var("RUST_LOG", level);
    }
    crate::core::logging::init_for_cli_run(verbose, CliLogDefault::Global);
}

fn print_help() {
    eprintln!("Usage: openhuman-core mcp [options]");
    eprintln!();
    eprintln!("Start an opt-in Model Context Protocol server.");
    eprintln!();
    eprintln!("Transports:");
    eprintln!("  (default)           stdio — newline-delimited JSON-RPC on stdin/stdout");
    eprintln!("  --transport http    Streamable HTTP + SSE on a local bind address");
    eprintln!();
    eprintln!("Options:");
    eprintln!("  -v, --verbose           Log at debug level on stderr");
    eprintln!("  --transport <stdio|http>  Transport (default: stdio)");
    eprintln!("  --host <addr>           Bind host for HTTP transport (default: 127.0.0.1)");
    eprintln!("  --port <port>           Bind port for HTTP transport (default: 9300)");
    eprintln!();
    eprintln!("Environment:");
    eprintln!("  OPENHUMAN_MCP_AUTH_TOKEN  Bearer the HTTP transport requires; without it a");
    eprintln!("                            token is generated and written to mcp.token beside");
    eprintln!("                            config.toml (owner-only)");
    eprintln!();
    eprintln!("Tools exposed (stdio and HTTP):");
    eprintln!("  core.list_tools, core.tool_instructions");
    eprintln!("  agent.list_subagents, agent.run_subagent");
    eprintln!("  memory.recall, memory.fetch, memory.list, memory.learn, memory.forget");
    eprintln!();
    eprintln!("Logging is written to stderr. Stdio protocol messages use stdout only.");
}

#[cfg(test)]
#[path = "stdio_tests.rs"]
mod tests;
