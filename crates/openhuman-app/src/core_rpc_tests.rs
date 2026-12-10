use super::redact_url_for_log;
use super::relay_bearer_header;
use crate::test_env::env_lock;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

const PROXY_VARS: [&str; 4] = ["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"];
const NO_PROXY_VARS: [&str; 2] = ["NO_PROXY", "no_proxy"];

/// Answers every connection with `response` and counts the connections.
fn serve(response: String) -> (SocketAddr, Arc<AtomicUsize>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let connections = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&connections);
    std::thread::spawn(move || {
        for mut stream in listener.incoming().map_while(Result::ok) {
            counter.fetch_add(1, Ordering::SeqCst);
            let _ = stream.read(&mut [0u8; 4096]);
            let _ = stream.write_all(response.as_bytes());
        }
    });
    (addr, connections)
}

fn response(status_line: &str, extra_header: &str) -> String {
    format!(
        "HTTP/1.1 {status_line}\r\n{extra_header}content-length: 0\r\nconnection: close\r\n\r\n"
    )
}

struct ProxyEnv(Vec<(&'static str, Option<OsString>)>);

impl ProxyEnv {
    fn point_at(proxy: SocketAddr) -> Self {
        let saved = PROXY_VARS
            .iter()
            .chain(&NO_PROXY_VARS)
            .map(|name| (*name, std::env::var_os(name)))
            .collect();
        for name in PROXY_VARS {
            std::env::set_var(name, format!("http://{proxy}"));
        }
        for name in NO_PROXY_VARS {
            std::env::remove_var(name);
        }
        Self(saved)
    }
}

impl Drop for ProxyEnv {
    fn drop(&mut self) {
        for (name, value) in &self.0 {
            match value {
                Some(value) => std::env::set_var(name, value),
                None => std::env::remove_var(name),
            }
        }
    }
}

#[tokio::test]
async fn core_client_connects_directly_when_a_proxy_is_configured() {
    let (proxy, proxy_connections) = serve(response("502 Bad Gateway", ""));
    let (core, core_connections) = serve(response("200 OK", ""));
    let client = {
        let _env_lock = env_lock();
        let _proxy_env = ProxyEnv::point_at(proxy);
        super::core_client_builder().build().unwrap()
    };

    let res = client
        .post(format!("http://{core}/rpc"))
        .header("Authorization", "Bearer tok")
        .send()
        .await
        .unwrap();

    assert_eq!(res.status().as_u16(), 200);
    assert_eq!(core_connections.load(Ordering::SeqCst), 1);
    assert_eq!(proxy_connections.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn core_client_returns_a_redirect_instead_of_following_it() {
    let (target, target_connections) = serve(response("200 OK", ""));
    let (core, _) = serve(response(
        "302 Found",
        &format!("location: http://{target}/rpc\r\n"),
    ));

    let res = super::core_client_builder()
        .build()
        .unwrap()
        .post(format!("http://{core}/rpc"))
        .header("Authorization", "Bearer tok")
        .send()
        .await
        .unwrap();

    assert_eq!(res.status().as_u16(), 302);
    assert_eq!(target_connections.load(Ordering::SeqCst), 0);
}

#[test]
fn bearer_header_present_for_real_token() {
    assert_eq!(
        relay_bearer_header(Some("tok123")).as_deref(),
        Some("Bearer tok123")
    );
    // Surrounding whitespace is trimmed before formatting.
    assert_eq!(
        relay_bearer_header(Some("  tok123  ")).as_deref(),
        Some("Bearer tok123")
    );
}

#[test]
fn bearer_header_absent_for_missing_or_blank_token() {
    assert_eq!(relay_bearer_header(None), None);
    assert_eq!(relay_bearer_header(Some("")), None);
    assert_eq!(relay_bearer_header(Some("   ")), None);
}

#[test]
fn redact_strips_credentials_query_and_path() {
    // Userinfo, query, fragment, and path must not survive into logs; only
    // the scheme://host[:port] surface is kept for transport diagnostics.
    assert_eq!(
        redact_url_for_log("http://user:pass@192.168.1.74:7788/rpc/secret?token=t0k#frag"),
        "http://192.168.1.74:7788/"
    );
    assert_eq!(
        redact_url_for_log("https://core.example.com/rpc"),
        "https://core.example.com/"
    );
    // An unparseable URL degrades to the coarse sentinel.
    assert_eq!(redact_url_for_log("not a url"), "<invalid relay url>");
}

/// A non-loopback `http` URL carrying a bearer must be refused, and the
/// surfaced error must carry the redacted `scheme://host[:port]` form —
/// never the raw secret-bearing userinfo, path, or query (CWE-532).
#[cfg(feature = "gateways")]
#[tokio::test]
async fn insecure_transport_refusal_redacts_url() {
    let err = match super::post_json_rpc(
        "http://user:pass@192.168.1.74:7788/rpc/secret?token=t0k",
        Some("bearer-tok"),
        "body".to_string(),
    )
    .await
    {
        Err(e) => e,
        Ok(_) => panic!("insecure non-loopback + bearer must be refused"),
    };
    assert!(
        !err.contains("pass"),
        "raw userinfo leaked into refusal error: {err}"
    );
    assert!(
        !err.contains("t0k"),
        "raw query token leaked into refusal error: {err}"
    );
    assert!(
        !err.contains("/secret"),
        "raw path leaked into refusal error: {err}"
    );
    assert!(
        err.contains("http://192.168.1.74:7788/"),
        "redacted host should remain for diagnostics: {err}"
    );
}
