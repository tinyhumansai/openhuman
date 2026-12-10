use super::*;

#[test]
fn held_listener_accepts_any_loopback_and_refuses_public_without_token() {
    let loopback: std::net::SocketAddr = "127.0.0.2:7788".parse().unwrap();
    let public: std::net::SocketAddr = "0.0.0.0:7788".parse().unwrap();
    assert!(!refuses_held_listener(loopback, false));
    assert!(refuses_held_listener(public, false));
    assert!(!refuses_held_listener(public, true));
}
