//! With packets of UDP, and the errors that come back for them. Linux keeps those for the socket that sent the packet
//! (`IP_RECVERR`), so nobody needs root to read them.

use super::{End, Hop, Walk, Walker};
use crate::arm::Place;
use crate::failure::Failure;
use crate::units::Dice;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};

/// What the packets are.
pub const WITH: &str = "udp";

/// How they are made.
pub const HOW: &str = "with packets of UDP to a port where nobody listens; many servers do not answer them";

/// The longest that anybody waits for a hop. Less if a step may take less.
const WAIT: Duration = Duration::from_secs(1);

/// From where and to where. They are always the same, because routers that have several ways choose one by the ports, and
/// another port would look like another way. The second one is that of `traceroute`.
const PORTS: (u16, u16) = (40_434, 33_434);

/// Asks every hop once.
pub async fn walk(place: &Place) -> Result<Walk, Failure> {
    let place = place.clone();
    let work = tokio::task::spawn_blocking(move || all(&place).map_err(|problem| Failure::io(&problem)));
    work.await.unwrap_or_else(|_| Err(Failure::new("the walk broke")))
}

fn all(place: &Place) -> io::Result<Walk> {
    let server = SocketAddr::new(place.address.ip(), PORTS.1);
    let socket = open(server.is_ipv6())?;
    if let Some(interface) = &place.via {
        interface.bind(&socket, server.is_ipv6())?;
    }
    let mark = Dice::new(Dice::any_seed()).throw().to_ne_bytes();
    let mut walker = Walker::default();
    loop {
        let (hop, end) = ask(&socket, server, walker.next() as u8, mark, place.limit.min(WAIT))?;
        if let Some(walk) = walker.add(hop, end) {
            return Ok(walk);
        }
    }
}

/// A socket that keeps the errors.
fn open(v6: bool) -> io::Result<UdpSocket> {
    let any: IpAddr = if v6 { Ipv6Addr::UNSPECIFIED.into() } else { Ipv4Addr::UNSPECIFIED.into() };
    // If somebody has our port, another one is better than nothing.
    let socket = UdpSocket::bind((any, PORTS.0)).or_else(|_| UdpSocket::bind((any, 0)))?;
    socket.set_nonblocking(true)?;
    let (level, option) =
        if v6 { (libc::IPPROTO_IPV6, libc::IPV6_RECVERR) } else { (libc::IPPROTO_IP, libc::IP_RECVERR) };
    let yes: libc::c_int = 1;
    // SAFETY: the descriptor is open while `socket` is, and the option takes a whole number of 4 bytes, which is what we
    // point at.
    let result = unsafe { libc::setsockopt(socket.as_raw_fd(), level, option, (&raw const yes).cast(), 4) };
    if result == 0 { Ok(socket) } else { Err(io::Error::last_os_error()) }
}

/// Sends a packet that may make so many hops, and waits for what comes back.
fn ask(
    socket: &UdpSocket,
    server: SocketAddr,
    hops: u8,
    mark: [u8; 8],
    wait: Duration,
) -> io::Result<(Hop, Option<End>)> {
    if server.is_ipv6() {
        rustix::net::sockopt::set_ipv6_unicast_hops(socket, Some(hops))?;
    } else {
        socket.set_ttl(u32::from(hops))?;
    }
    // What came too late for an earlier hop would be told in the place of sending.
    while next(socket)?.is_some() {}
    socket.take_error()?;
    let mut packet = [0; 24];
    packet[..8].copy_from_slice(&mark);
    packet[8] = hops;
    let start = Instant::now();
    socket.send_to(&packet, server)?;
    loop {
        let Some(left) = wait.checked_sub(start.elapsed()).filter(|left| !left.is_zero()) else {
            return Ok((Hop::Silent, None));
        };
        let left = Timespec { tv_sec: left.as_secs() as _, tv_nsec: left.subsec_nanos().into() };
        match poll(&mut [PollFd::new(socket, PollFlags::IN)], Some(&left)) {
            Ok(_) | Err(rustix::io::Errno::INTR) => {}
            Err(problem) => return Err(problem.into()),
        }
        let took = start.elapsed();
        if let Some((error, sent)) = next(socket)? {
            // What it brings back of our packet says for which one it is. Some hops bring too little to know.
            if sent.len() > 8 && (sent[..8] != mark || sent[8] != hops) {
                continue;
            }
            let Some(from) = error.from else { return Err(io::Error::from_raw_os_error(error.number)) };
            let end = match error.says() {
                Says::Passed => None,
                Says::Closed => Some(End::Reached),
                Says::NoWay => Some(End::Refused),
                Says::Else => continue,
            };
            return Ok((Hop::Answered { from, took }, end));
        }
        // Somebody listens there after all.
        if let Ok((_, from)) = socket.recv_from(&mut [0; 64])
            && from.ip() == server.ip()
        {
            return Ok((Hop::Answered { from: from.ip(), took }, Some(End::Reached)));
        }
    }
}

/// An error that came back for a packet: `struct sock_extended_err` of `linux/errqueue.h`, and who sent it.
#[derive(Debug, PartialEq, Eq)]
struct Error {
    number: i32,
    v6: bool,
    kind: u8,
    code: u8,
    /// Nothing if it is this computer that could not send it.
    from: Option<IpAddr>,
}

/// What an error means for a walk.
#[derive(Debug, PartialEq, Eq)]
enum Says {
    /// The packet made all its hops.
    Passed,
    /// It got to the server, and nobody listens there.
    Closed,
    /// There is no way, or nobody may take it.
    NoWay,
    /// Something else, such as that the packet is too large.
    Else,
}

impl Error {
    /// By RFC 792 and RFC 4443.
    fn says(&self) -> Says {
        match (self.v6, self.kind, self.code) {
            (false, 11, _) | (true, 3, _) => Says::Passed,
            (false, 3, 3) | (true, 1, 4) => Says::Closed,
            // Too large for what comes next.
            (false, 3, 4) => Says::Else,
            (false, 3, _) | (true, 1, _) => Says::NoWay,
            _ => Says::Else,
        }
    }
}

/// The next error that the system keeps, with what it has of the packet that it is for. Nothing if there is none.
fn next(socket: &UdpSocket) -> io::Result<Option<(Error, Vec<u8>)>> {
    let mut packet = [0_u8; 64];
    loop {
        let mut control = [0_u64; 64];
        let mut part = libc::iovec { iov_base: packet.as_mut_ptr().cast(), iov_len: packet.len() };
        // SAFETY: it is a structure of numbers and pointers, and one of zeros has no name, no parts and no control.
        let mut message: libc::msghdr = unsafe { std::mem::zeroed() };
        message.msg_iov = &raw mut part;
        message.msg_iovlen = 1;
        message.msg_control = control.as_mut_ptr().cast();
        message.msg_controllen = size_of_val(&control) as _;
        // SAFETY: the descriptor is open while `socket` is borrowed. `message` points at `part` and `control`, and `part`
        // at `packet`, with the size of each. All of them live until the call returns, and nobody else uses them.
        let size =
            unsafe { libc::recvmsg(socket.as_raw_fd(), &raw mut message, libc::MSG_ERRQUEUE | libc::MSG_DONTWAIT) };
        let Ok(size) = usize::try_from(size) else {
            let problem = io::Error::last_os_error();
            match problem.kind() {
                io::ErrorKind::WouldBlock => return Ok(None),
                io::ErrorKind::Interrupted => continue,
                _ => return Err(problem),
            }
        };
        let control: Vec<u8> = control.iter().flat_map(|word| word.to_ne_bytes()).collect();
        // One that we cannot read is not for us, and the next one can be.
        if let Some(error) = read(&control) {
            return Ok(Some((error, packet[..size.min(packet.len())].to_vec())));
        }
    }
}

/// Finds the error among the messages of control. Behind the last one there are zeros.
fn read(control: &[u8]) -> Option<Error> {
    const WORD: usize = size_of::<usize>();
    // The size with the header, the level and the type.
    const HEADER: usize = WORD + 8;
    let mut rest = control;
    loop {
        let size = usize::from_ne_bytes(rest.get(..WORD)?.try_into().ok()?);
        let number = |at: usize| Some(i32::from_ne_bytes(rest.get(at..at + 4)?.try_into().ok()?));
        let (level, kind) = (number(WORD)?, number(WORD + 4)?);
        let inside = rest.get(HEADER..size)?;
        if [(libc::IPPROTO_IP, libc::IP_RECVERR), (libc::IPPROTO_IPV6, libc::IPV6_RECVERR)].contains(&(level, kind)) {
            return error(inside);
        }
        rest = rest.get(size.checked_next_multiple_of(WORD)?..)?;
    }
}

fn error(bytes: &[u8]) -> Option<Error> {
    let number = i32::from_ne_bytes(bytes.get(..4)?.try_into().ok()?);
    let [origin, kind, code, ..] = *bytes.get(4..16)? else { return None };
    // Who sent it is behind, as an address of the system.
    let from = bytes.get(16..).and_then(|address| {
        match libc::c_int::from(u16::from_ne_bytes(address.get(..2)?.try_into().ok()?)) {
            libc::AF_INET => Some(IpAddr::from(<[u8; 4]>::try_from(address.get(4..8)?).ok()?)),
            libc::AF_INET6 => Some(IpAddr::from(<[u8; 16]>::try_from(address.get(8..24)?).ok()?)),
            _ => None,
        }
    });
    // 2 and 3 are ICMP and ICMPv6. Whatever else there is comes from this computer.
    let far = matches!(origin, 2 | 3);
    Some(Error { number, v6: origin == 3, kind, code, from: from.filter(|_| far) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A message of control as Linux writes it.
    fn message(level: i32, kind: i32, inside: &[u8]) -> Vec<u8> {
        let word = size_of::<usize>();
        let mut bytes = (word + 8 + inside.len()).to_ne_bytes().to_vec();
        bytes.extend(level.to_ne_bytes());
        bytes.extend(kind.to_ne_bytes());
        bytes.extend(inside);
        bytes.resize(bytes.len().next_multiple_of(word), 0);
        bytes
    }

    fn inside(number: i32, [origin, kind, code]: [u8; 3], address: &[u8]) -> Vec<u8> {
        let mut bytes = number.to_ne_bytes().to_vec();
        bytes.extend([origin, kind, code, 0]);
        bytes.extend([0; 8]);
        bytes.extend(address);
        bytes
    }

    fn four(address: [u8; 4]) -> Vec<u8> {
        let family = (libc::AF_INET as u16).to_ne_bytes();
        [&family[..], &[0, 0], &address, &[0; 8]].concat()
    }

    fn six(address: Ipv6Addr) -> Vec<u8> {
        let family = (libc::AF_INET6 as u16).to_ne_bytes();
        [&family[..], &[0; 6], &address.octets(), &[0; 4]].concat()
    }

    #[test]
    fn what_linux_keeps_is_read() {
        let passed = inside(libc::EHOSTUNREACH, [2, 11, 0], &four([198, 51, 100, 7]));
        // Another message goes before, as when somebody asks for the time of each packet.
        let mut control = message(libc::SOL_SOCKET, 29, &[1; 12]);
        control.extend(message(0, 11, &passed));
        control.resize(512, 0);
        let found = read(&control).unwrap();
        assert_eq!((found.from, found.says()), (Some([198, 51, 100, 7].into()), Says::Passed));

        let server = Ipv6Addr::new(0x2001, 0xdb8, 0, 0, 0, 0, 0, 9);
        let closed = message(41, 25, &inside(libc::ECONNREFUSED, [3, 1, 4], &six(server)));
        let found = read(&closed).unwrap();
        assert_eq!((found.from, found.says()), (Some(server.into()), Says::Closed));

        let local = message(0, 11, &inside(libc::EMSGSIZE, [1, 0, 0], &four([0; 4])));
        assert_eq!(read(&local).unwrap().from, None);
    }

    #[test]
    fn what_an_error_means_is_in_its_type() {
        let says = |v6, kind, code| Error { number: 0, v6, kind, code, from: None }.says();
        assert_eq!([says(false, 11, 0), says(true, 3, 0)], [Says::Passed, Says::Passed]);
        assert_eq!([says(false, 3, 3), says(true, 1, 4)], [Says::Closed, Says::Closed]);
        assert_eq!([says(false, 3, 13), says(true, 1, 1)], [Says::NoWay, Says::NoWay]);
        assert_eq!([says(false, 3, 4), says(true, 2, 0), says(false, 12, 0)], [Says::Else, Says::Else, Says::Else]);
    }

    #[test]
    fn a_damaged_message_is_no_error_and_does_not_break() {
        let whole = message(0, 11, &inside(libc::EHOSTUNREACH, [2, 11, 0], &four([198, 51, 100, 7])));
        for cut in 0..whole.len() {
            if let Some(found) = read(&whole[..cut]) {
                panic!("{cut}: {found:?}");
            }
        }
        for size in [0, 1, 15, 16, 17, usize::MAX] {
            let mut bytes = whole.clone();
            bytes[..size_of::<usize>()].copy_from_slice(&size.to_ne_bytes());
            assert_eq!(read(&bytes), None, "{size}");
        }
        assert_eq!(read(&[0; 512]), None);
    }
}
