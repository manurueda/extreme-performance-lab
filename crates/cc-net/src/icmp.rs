//! Echoes (`ping`) without root, where the system lets a user send them.

use crate::failure::Failure;
use crate::reach::Interface;
use crate::units::Dice;
use rustix::net::{AddressFamily, SocketType, ipproto, socket};
use std::io;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;
use tokio::net::UdpSocket;
use tokio::time::Instant;

/// How many bytes of ours go in each echo. With the headers it is as large as that of `ping`.
const PAYLOAD: usize = 56;

/// Sends echoes to one address.
#[derive(Debug)]
pub struct Pinger {
    socket: UdpSocket,
    v6: bool,
    /// What tells our echoes from those of others. Linux puts another number where the identifier goes, so we do not
    /// look at that one.
    mark: [u8; 16],
    sequence: u16,
}

impl Pinger {
    /// Opens the socket. The system may say no: on Linux that is for `net.ipv4.ping_group_range` to say.
    pub fn open(to: IpAddr, via: Option<&Interface>) -> io::Result<Self> {
        let v6 = to.is_ipv6();
        let (family, protocol) =
            if v6 { (AddressFamily::INET6, ipproto::ICMPV6) } else { (AddressFamily::INET, ipproto::ICMP) };
        let socket = std::net::UdpSocket::from(socket(family, SocketType::DGRAM, Some(protocol))?);
        rustix::io::fcntl_setfd(&socket, rustix::io::FdFlags::CLOEXEC)?;
        if let Some(interface) = via {
            interface.bind(&socket, v6)?;
        }
        socket.set_nonblocking(true)?;
        socket.connect(SocketAddr::new(to, 0))?;
        let mut dice = Dice::new(Dice::any_seed());
        let mut mark = [0; 16];
        mark[..8].copy_from_slice(&dice.throw().to_ne_bytes());
        mark[8..].copy_from_slice(&dice.throw().to_ne_bytes());
        Ok(Self { socket: UdpSocket::from_std(socket)?, v6, mark, sequence: 0 })
    }

    /// One there and back. An answer to an earlier one, that had already been given up, does not count.
    pub async fn ping(&mut self, limit: Duration) -> Result<Duration, Failure> {
        self.sequence = self.sequence.wrapping_add(1);
        let message = message(self.v6, self.sequence, &self.mark);
        let failed = |problem: io::Error| Failure::io(&problem);
        let start = Instant::now();
        crate::failure::within(limit, async {
            self.socket.send(&message).await.map_err(failed)?;
            let mut packet = [0; 1500];
            loop {
                let size = self.socket.recv(&mut packet).await.map_err(failed)?;
                let took = start.elapsed();
                if is_answer(&packet[..size], self.v6, self.sequence, &self.mark) {
                    return Ok(took);
                }
            }
        })
        .await
    }
}

/// An echo (RFC 792 and RFC 4443).
fn message(v6: bool, sequence: u16, mark: &[u8; 16]) -> Vec<u8> {
    let mut bytes = vec![0; 8 + PAYLOAD];
    bytes[0] = if v6 { 128 } else { 8 };
    bytes[4..6].copy_from_slice(&mark[..2]);
    bytes[6..8].copy_from_slice(&sequence.to_be_bytes());
    bytes[8..24].copy_from_slice(mark);
    // For IPv6 the system does it, because it needs the addresses.
    if !v6 {
        let sum = checksum(&bytes);
        bytes[2..4].copy_from_slice(&sum.to_be_bytes());
    }
    bytes
}

/// Whether this is what comes back from that echo. A Mac puts the header of IP before it, and Linux does not.
fn is_answer(packet: &[u8], v6: bool, sequence: u16, mark: &[u8; 16]) -> bool {
    let header = match packet.first() {
        Some(first) if !v6 && first >> 4 == 4 => usize::from(first & 15) * 4,
        _ => 0,
    };
    let Some(message) = packet.get(header..) else { return false };
    message.len() >= 24
        && message[0] == if v6 { 129 } else { 0 }
        && message[6..8] == sequence.to_be_bytes()
        && message[8..24] == *mark
}

/// The sum of the Internet (RFC 1071).
fn checksum(bytes: &[u8]) -> u16 {
    let mut sum: u32 =
        bytes.chunks(2).map(|two| u32::from(two[0]) << 8 | two.get(1).map_or(0, |b| u32::from(*b))).sum();
    while sum > 0xffff {
        sum = (sum & 0xffff) + (sum >> 16);
    }
    !(sum as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_checksum_is_the_one_of_the_rfc() {
        // The example of RFC 1071, section 3, whose sum is ddf2.
        assert_eq!(checksum(&[0x00, 0x01, 0xf2, 0x03, 0xf4, 0xf5, 0xf6, 0xf7]), !0xddf2);
        // A message with its sum inside adds up to nothing.
        assert_eq!(checksum(&message(false, 9, &[3; 16])), 0);
    }

    #[test]
    fn only_the_answer_to_this_echo_counts() {
        let mark = [5; 16];
        let mut answer = message(false, 9, &mark);
        assert!(!is_answer(&answer, false, 9, &mark), "the echo itself is not its answer");
        answer[0] = 0;
        assert!(is_answer(&answer, false, 9, &mark));
        assert!(!is_answer(&answer, false, 10, &mark));
        assert!(!is_answer(&answer, false, 9, &[6; 16]));
        let mut with_header = vec![0x46; 24];
        with_header.extend_from_slice(&answer);
        assert!(is_answer(&with_header, false, 9, &mark));
        for cut in 0..with_header.len() {
            is_answer(&with_header[..cut], false, 9, &mark);
        }
    }
}
