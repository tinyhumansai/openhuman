//! The loopback sockets a callback listener owns: one port on `127.0.0.1` and
//! the same port on `::1`, so a redirect to `localhost` reaches this process
//! whichever family the browser resolves it to.

use std::io;
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr};

use tokio::net::{TcpListener, TcpSocket, TcpStream};

const EPHEMERAL_PAIR_ATTEMPTS: usize = 8;

#[cfg(unix)]
const ADDRESS_FAMILY_UNSUPPORTED: i32 = nix::libc::EAFNOSUPPORT;
/// `WSAEAFNOSUPPORT`.
#[cfg(windows)]
const ADDRESS_FAMILY_UNSUPPORTED: i32 = 10047;

pub(super) struct LoopbackSockets {
    port: u16,
    v4: TcpListener,
    /// `None` only on a host without an IPv6 loopback address.
    v6: Option<TcpListener>,
}

/// An accepted connection with both of its addresses.
pub(super) struct Accepted {
    pub(super) stream: TcpStream,
    pub(super) local: SocketAddr,
    pub(super) peer: SocketAddr,
}

impl LoopbackSockets {
    /// Bind `port` on both loopback families; `0` picks a port free on both.
    pub(super) fn bind(port: u16) -> Result<Self, String> {
        let mut last_err = None;
        for _ in 0..EPHEMERAL_PAIR_ATTEMPTS {
            let v4 = listen((Ipv4Addr::LOCALHOST, port).into())
                .map_err(|err| format!("bind 127.0.0.1:{port} failed: {err}"))?;
            let bound = v4
                .local_addr()
                .map_err(|err| format!("local_addr of 127.0.0.1:{port} failed: {err}"))?
                .port();
            match listen_v6(bound) {
                Ok(v6) => {
                    return Ok(Self {
                        port: bound,
                        v4,
                        v6,
                    })
                }
                Err(err) if port == 0 && err.kind() == io::ErrorKind::AddrInUse => {
                    last_err = Some(err);
                }
                Err(err) => return Err(format!("bind [::1]:{bound} failed: {err}")),
            }
        }
        Err(format!(
            "no port free on both 127.0.0.1 and ::1 after {EPHEMERAL_PAIR_ATTEMPTS} tries: {}",
            last_err.map(|err| err.to_string()).unwrap_or_default()
        ))
    }

    pub(super) fn port(&self) -> u16 {
        self.port
    }

    /// The next connection on either family.
    pub(super) async fn accept(&self) -> io::Result<Accepted> {
        let (stream, peer) = match &self.v6 {
            Some(v6) => tokio::select! {
                accepted = self.v4.accept() => accepted?,
                accepted = v6.accept() => accepted?,
            },
            None => self.v4.accept().await?,
        };
        let local = stream.local_addr()?;
        Ok(Accepted {
            stream,
            local,
            peer,
        })
    }
}

fn listen(addr: SocketAddr) -> io::Result<TcpListener> {
    let socket = match addr {
        SocketAddr::V4(_) => TcpSocket::new_v4()?,
        SocketAddr::V6(_) => TcpSocket::new_v6()?,
    };
    #[cfg(not(windows))]
    socket.set_reuseaddr(true)?;
    socket.bind(addr)?;
    socket.listen(16)
}

fn listen_v6(port: u16) -> io::Result<Option<TcpListener>> {
    match listen((Ipv6Addr::LOCALHOST, port).into()) {
        Ok(listener) => Ok(Some(listener)),
        Err(err)
            if err.kind() == io::ErrorKind::AddrNotAvailable
                || err.raw_os_error() == Some(ADDRESS_FAMILY_UNSUPPORTED) =>
        {
            log::info!("[loopback-oauth] no IPv6 loopback on this host ({err})");
            Ok(None)
        }
        Err(err) => Err(err),
    }
}
