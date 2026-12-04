//! Tests for the active-gateway registry.
//!
//! Provisioning a real box needs a daemon, so what is checked here is the part
//! that is true regardless: that there is always a working answer, and that a
//! failed activation leaves the previous gateway in place rather than stranding
//! the user with nothing.

use super::registry;
use super::store;
use super::types::{Confinement, Gateway, GatewaySpec, Reach, DESKTOP_ID};

/// A gateway that cannot possibly activate: the destination is in a reserved
/// TLD, so no test can reach a real machine.
fn unreachable() -> Gateway {
    Gateway {
        id: "unreachable".to_owned(),
        label: "Nowhere".to_owned(),
        spec: GatewaySpec::Box {
            reach: Reach::Ssh(super::types::SshReach {
                destination: "nobody@example.invalid".to_owned(),
                ..Default::default()
            }),
            confinement: Confinement::Docker {
                image: "openhuman-core:latest".to_owned(),
            },
            env: Default::default(),
        },
    }
}

#[test]
fn rpc_goes_to_the_core_in_this_process_once_it_holds_its_port() {
    let _env_lock = crate::test_env::env_lock();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    runtime.block_on(async {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|listener| listener.local_addr())
            .expect("free port")
            .port();
        let desktop = crate::core_process::CoreProcessHandle::new(port);
        assert_eq!(
            registry::current(&desktop).await.err().as_deref(),
            Some(crate::core_process::CORE_NOT_RUNNING)
        );

        desktop
            .bind_listener()
            .await
            .expect("hold the core listener");
        let active = registry::current(&desktop).await.expect("an endpoint");
        let endpoint = desktop.rpc_endpoint().expect("an endpoint");
        desktop.send_terminate_signal().await;

        assert_eq!(active.id, DESKTOP_ID);
        assert_eq!(active.rpc_url, endpoint.url);
        assert_eq!(active.token, Some(endpoint.token));
    });
}

#[tokio::test]
async fn the_desktop_gateway_is_active_by_default() {
    assert_eq!(registry::active_id().await, DESKTOP_ID);
}

#[tokio::test]
async fn a_gateway_that_is_not_active_reports_inactive() {
    let status = registry::status_of("some-other-gateway").await;

    assert_eq!(status, super::types::GatewayStatus::Inactive);
}

#[test]
fn a_failed_activation_leaves_rpc_pointing_somewhere_that_works() {
    let _env_lock = crate::test_env::env_lock();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    runtime.block_on(async {
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|listener| listener.local_addr())
            .expect("free port")
            .port();
        let desktop = crate::core_process::CoreProcessHandle::new(port);
        desktop
            .bind_listener()
            .await
            .expect("hold the core listener");
        let before = registry::current(&desktop)
            .await
            .expect("a working gateway");

        let outcome = registry::activate(&unreachable(), &desktop).await;
        let after = registry::current(&desktop)
            .await
            .expect("a working gateway");
        desktop.send_terminate_signal().await;

        assert!(outcome.is_err(), "example.invalid must not activate");
        assert_eq!(after.rpc_url, before.rpc_url);
    });
}

#[test]
fn a_gateway_is_looked_up_by_the_id_the_frontend_holds() {
    // The renderer stores an id, not a spec, so that an SSH identity path and a
    // remote bearer never reach renderer-accessible storage.
    let desktop = store::get(DESKTOP_ID).expect("the desktop gateway always resolves");

    assert_eq!(desktop.spec, GatewaySpec::Desktop);
}
