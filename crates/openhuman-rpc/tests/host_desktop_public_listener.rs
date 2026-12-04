//! `host::desktop` refuses a handed-in listener on a public address when no
//! operator token backs the endpoint. Its own test binary because a runtime
//! claims a process-wide slot.
#![cfg(feature = "server")]

use std::sync::Arc;
use std::time::Duration;

use openhuman_rpc::embed::ServiceSet;
use openhuman_rpc::host::{desktop_builder, serve_desktop, DesktopOptions};
use tokio_util::sync::CancellationToken;

#[test]
fn a_public_listener_without_an_operator_token_is_refused() {
    let workspace = tempfile::tempdir().expect("workspace tempdir");
    let config_dir = workspace.path().join(".openhuman");
    std::fs::create_dir_all(&config_dir).expect("config directory");
    std::fs::write(
        config_dir.join("config.toml"),
        "[secrets]\nencrypt = false\n",
    )
    .expect("unencrypted test config");
    std::env::set_var("HOME", workspace.path());
    std::env::set_var("USERPROFILE", workspace.path());
    std::env::set_var("TOKIO_WORKER_THREADS", "2");
    std::env::set_var("OPENHUMAN_KEYRING_BACKEND", "memory");
    std::env::set_var(
        "OPENHUMAN_KEYRING_MASTER_KEY",
        "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
    );
    std::env::set_var("OPENHUMAN_WORKSPACE", workspace.path());
    std::env::remove_var("OPENHUMAN_STORAGE_URL");
    std::env::remove_var("OPENHUMAN_CORE_TOKEN");
    std::env::set_var("BACKEND_URL", "http://127.0.0.1:9");

    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .enable_all()
                .thread_stack_size(16 * 1024 * 1024)
                .build()
                .expect("tokio runtime");
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                runtime.block_on(async {
                    let held = Arc::new(
                        std::net::TcpListener::bind("0.0.0.0:0").expect("bind public listener"),
                    );
                    let options = DesktopOptions {
                        host: None,
                        port: None,
                        socketio: false,
                        rpc_token: None,
                    };
                    let builder = desktop_builder(&options).services(ServiceSet {
                        rpc_http: true,
                        socketio: false,
                        cron: false,
                        channels: false,
                        login_gated: false,
                        update_scheduler: false,
                        memory_queue: false,
                        skill_catalog_refresh: false,
                        mcp_boot: false,
                        integrations: false,
                        memory_sync: false,
                    });
                    let (ready_tx, _ready_rx) = tokio::sync::oneshot::channel();
                    let outcome = tokio::time::timeout(
                        Duration::from_secs(120),
                        serve_desktop(builder, Some(held), CancellationToken::new(), ready_tx),
                    )
                    .await
                    .expect("the refusal arrives within the timeout");
                    let error = outcome.expect_err("a public listener needs an operator token");
                    assert!(
                        error.to_string().contains("refusing to bind"),
                        "unexpected error: {error}"
                    );
                });
            }));
            runtime.shutdown_timeout(Duration::from_secs(1));
            if let Err(payload) = result {
                std::panic::resume_unwind(payload);
            }
        })
        .expect("test thread")
        .join()
        .expect("test thread should not panic");
}
