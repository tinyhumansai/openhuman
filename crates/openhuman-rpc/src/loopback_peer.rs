//! Which OS user owns the other end of an accepted loopback TCP connection.
//!
//! Both ends of a loopback connection are sockets on this host, so on Linux
//! the kernel's socket table (`/proc/net/tcp`, `/proc/net/tcp6`) has a row for
//! the connecting socket with its owner's uid. Other systems have no lookup
//! here and every peer counts as the current user.

use std::net::SocketAddr;
#[cfg(target_os = "linux")]
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[cfg(not(target_os = "linux"))]
pub fn peer_is_current_user(_local: SocketAddr, _peer: SocketAddr) -> bool {
    true
}

/// Whether the socket connected from `peer` to `local` belongs to the user
/// this process runs as. An unreadable table or a missing row is `false`.
#[cfg(target_os = "linux")]
pub fn peer_is_current_user(local: SocketAddr, peer: SocketAddr) -> bool {
    let table = if peer.is_ipv4() {
        "/proc/net/tcp"
    } else {
        "/proc/net/tcp6"
    };
    let owner = std::fs::read_to_string(table)
        .ok()
        .and_then(|table| socket_owner_uid(&table, local, peer));
    // SAFETY: `geteuid` has no preconditions and cannot fail.
    owner == Some(unsafe { libc::geteuid() })
}

/// The uid column of the row whose local side is `peer` and whose remote side
/// is `local`.
#[cfg(target_os = "linux")]
fn socket_owner_uid(table: &str, local: SocketAddr, peer: SocketAddr) -> Option<u32> {
    table.lines().skip(1).find_map(|row| {
        let mut columns = row.split_whitespace().skip(1);
        let row_local = parse_endpoint(columns.next()?)?;
        let row_remote = parse_endpoint(columns.next()?)?;
        if row_local != peer || row_remote != local {
            return None;
        }
        columns.nth(4)?.parse().ok()
    })
}

/// `ADDRESS:PORT` as the kernel prints it: the address is its network-order
/// bytes shown as native-endian 32-bit hex words, the port is plain hex.
#[cfg(target_os = "linux")]
fn parse_endpoint(column: &str) -> Option<SocketAddr> {
    let (address, port) = column.split_once(':')?;
    let port = u16::from_str_radix(port, 16).ok()?;
    let mut bytes = Vec::with_capacity(16);
    for word in address.as_bytes().chunks(8) {
        let word = u32::from_str_radix(std::str::from_utf8(word).ok()?, 16).ok()?;
        bytes.extend_from_slice(&word.to_ne_bytes());
    }
    let ip = match bytes.len() {
        4 => IpAddr::V4(Ipv4Addr::from(<[u8; 4]>::try_from(bytes).ok()?)),
        16 => IpAddr::V6(Ipv6Addr::from(<[u8; 16]>::try_from(bytes).ok()?)),
        _ => return None,
    };
    Some(SocketAddr::new(ip, port))
}

#[cfg(all(test, target_os = "linux"))]
#[path = "loopback_peer_tests.rs"]
mod tests;
