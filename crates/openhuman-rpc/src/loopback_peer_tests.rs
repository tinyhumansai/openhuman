use super::*;
use std::net::{TcpListener, TcpStream};

const HEADER: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode";

fn word(bytes: [u8; 4]) -> String {
    format!("{:08X}", u32::from_ne_bytes(bytes))
}

fn endpoint(addr: SocketAddr) -> String {
    let address: String = match addr.ip() {
        IpAddr::V4(ip) => word(ip.octets()),
        IpAddr::V6(ip) => ip
            .octets()
            .chunks(4)
            .map(|chunk| word(chunk.try_into().unwrap()))
            .collect(),
    };
    format!("{address}:{:04X}", addr.port())
}

fn row(local: SocketAddr, remote: SocketAddr, uid: u32) -> String {
    format!(
        "   3: {} {} 01 00000000:00000000 00:00000000 00000000 {uid:5}        0 48211 1 0000000000000000 20 4 30 10 -1",
        endpoint(local),
        endpoint(remote)
    )
}

fn table(rows: &[String]) -> String {
    format!("{HEADER}\n{}\n", rows.join("\n"))
}

#[test]
fn owner_of_matching_row_is_returned() {
    for (listener, client, other) in [
        ("127.0.0.1:53824", "127.0.0.1:40112", "127.0.0.1:40113"),
        ("[::1]:53824", "[::1]:40112", "[::1]:40113"),
    ] {
        let listener: SocketAddr = listener.parse().unwrap();
        let client: SocketAddr = client.parse().unwrap();
        let other: SocketAddr = other.parse().unwrap();
        let table = table(&[
            row(listener, client, 1000),
            row(other, listener, 1002),
            row(client, listener, 1001),
        ]);
        assert_eq!(socket_owner_uid(&table, listener, client), Some(1001));
    }
}

#[test]
fn kernel_formatted_loopback_row_is_parsed() {
    let row = "   0: 0100007F:9CB0 0100007F:D240 01 00000000:00000000 00:00000000 00000000  1000        0 1 1 0 20 4 30 10 -1";
    #[cfg(target_endian = "little")]
    assert_eq!(
        socket_owner_uid(
            &table(&[row.to_string()]),
            "127.0.0.1:53824".parse().unwrap(),
            "127.0.0.1:40112".parse().unwrap(),
        ),
        Some(1000)
    );
}

#[test]
fn row_of_another_user_is_not_current_user() {
    let listener: SocketAddr = "127.0.0.1:53824".parse().unwrap();
    let client: SocketAddr = "127.0.0.1:40112".parse().unwrap();
    // SAFETY: `geteuid` has no preconditions and cannot fail.
    let other_user = unsafe { libc::geteuid() } + 1;
    let table = table(&[row(client, listener, other_user)]);
    assert_eq!(socket_owner_uid(&table, listener, client), Some(other_user));
}

#[test]
fn missing_row_is_not_current_user() {
    let listener: SocketAddr = "127.0.0.1:53824".parse().unwrap();
    let client: SocketAddr = "127.0.0.1:40112".parse().unwrap();
    let table = table(&[row(listener, client, 1000)]);
    assert_eq!(socket_owner_uid(&table, listener, client), None);
    assert_eq!(socket_owner_uid("", listener, client), None);
    assert!(!peer_is_current_user(listener, client));
}

#[test]
fn own_connection_is_current_user() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let _client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (accepted, peer) = listener.accept().unwrap();
    assert!(peer_is_current_user(accepted.local_addr().unwrap(), peer));
}
