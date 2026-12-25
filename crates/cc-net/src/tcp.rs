//! Opening a connection.

use crate::failure::Failure;
use crate::reach::Interface;
use std::io;
use std::net::SocketAddr;
use std::time::Duration;
use tokio::net::{TcpSocket, TcpStream, UdpSocket};
use tokio::time::Instant;

/// Opens a connection, through this interface if there is one, and says how long it took: about one round trip.
/// Whoever calls it says how long to wait.
pub async fn connect(to: SocketAddr, via: Option<&Interface>) -> Result<(TcpStream, Duration), Failure> {
    let failed = |problem: io::Error| Failure::io(&problem);
    let socket = if to.is_ipv4() { TcpSocket::new_v4() } else { TcpSocket::new_v6() }.map_err(failed)?;
    if let Some(interface) = via {
        interface.bind(&socket, to.is_ipv6()).map_err(failed)?;
    }
    let start = Instant::now();
    let stream = socket.connect(to).await.map_err(failed)?;
    let took = start.elapsed();
    // Every client that streams does this. Without it, the last small piece of a request may wait for an answer.
    lab_core::socket::unless_gone(stream.set_nodelay(true)).map_err(failed)?;
    Ok((stream, took))
}

/// A socket that only talks with this address.
pub async fn udp(to: SocketAddr, via: Option<&Interface>) -> io::Result<UdpSocket> {
    let any: SocketAddr = if to.is_ipv4() { ([0, 0, 0, 0], 0).into() } else { ([0_u16; 8], 0).into() };
    let socket = UdpSocket::bind(any).await?;
    if let Some(interface) = via {
        interface.bind(&socket, to.is_ipv6())?;
    }
    socket.connect(to).await?;
    Ok(socket)
}
