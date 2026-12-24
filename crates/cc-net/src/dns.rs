//! From a name to its addresses: as the system does it, or asking one server without anybody's cache in between.

use crate::failure::Failure;
use crate::reach::Interface;
use crate::tcp;
use crate::units::Dice;
use std::fmt;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::time::Instant;

/// Which kind of address.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Family {
    /// IPv4.
    V4,
    /// IPv6.
    V6,
}

impl Family {
    /// The one of this address.
    pub fn of(address: IpAddr) -> Self {
        if address.is_ipv4() { Self::V4 } else { Self::V6 }
    }

    /// As it is written in a label.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::V4 => "ipv4",
            Self::V6 => "ipv6",
        }
    }

    /// The number of its records.
    fn record(self) -> u16 {
        match self {
            Self::V4 => 1,
            Self::V6 => 28,
        }
    }
}

/// Who turns a name into addresses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolver {
    /// The one of the system, with its caches.
    System,
    /// This server, asked directly.
    Server(SocketAddr),
}

impl std::str::FromStr for Resolver {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        if text == "system" {
            return Ok(Self::System);
        }
        let bare = text.trim_matches(['[', ']']).parse::<IpAddr>().map(|ip| SocketAddr::new(ip, 53));
        bare.or_else(|_| text.parse())
            .map(Self::Server)
            .map_err(|_| format!("{text:?} is neither \"system\" nor the address of a server, such as 9.9.9.9"))
    }
}

impl fmt::Display for Resolver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::System => f.write_str("system"),
            Self::Server(server) if server.port() == 53 => server.ip().fmt(f),
            Self::Server(server) => server.fmt(f),
        }
    }
}

/// What a resolver answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// The addresses, in its order.
    pub addresses: Vec<IpAddr>,
    /// Whether the answer did not fit in one packet and had to come again over TCP.
    pub over_tcp: bool,
    /// How many packets came that were not the answer to what we asked.
    pub strays: u32,
}

/// Asks for the addresses of a name, and says how long it took.
pub async fn resolve(
    resolver: Resolver,
    host: &str,
    family: Family,
    via: Option<&Interface>,
    limit: Duration,
) -> Result<(Answer, Duration), Failure> {
    let start = Instant::now();
    let work = async {
        match resolver {
            Resolver::System => system(host, family).await,
            Resolver::Server(server) => ask(server, host, family, via).await,
        }
    };
    let answer = crate::failure::within(limit, work).await?;
    let took = start.elapsed();
    if answer.addresses.is_empty() {
        return Err(Failure::new(format!("the name has no address of {}", family.as_str())));
    }
    Ok((answer, took))
}

/// The address that the system would use first for this name.
pub async fn preferred(host: &str) -> Result<IpAddr, Failure> {
    let mut found = tokio::net::lookup_host((host, 0)).await.map_err(|problem| lost(&problem))?;
    found.next().map(|one| one.ip()).ok_or_else(|| Failure::new("the name has no address"))
}

fn lost(problem: &std::io::Error) -> Failure {
    match problem.raw_os_error() {
        Some(_) => Failure::io(problem),
        None => Failure::new("the system does not find the name"),
    }
}

/// As every program does it. The system does not say whether it knew the answer already.
async fn system(host: &str, family: Family) -> Result<Answer, Failure> {
    let found = tokio::net::lookup_host((host, 0)).await.map_err(|problem| lost(&problem))?;
    let mut addresses: Vec<IpAddr> = found.map(|one| one.ip()).filter(|ip| Family::of(*ip) == family).collect();
    addresses.dedup();
    Ok(Answer { addresses, over_tcp: false, strays: 0 })
}

/// Asks one server: over UDP, and over TCP if the answer does not fit.
async fn ask(server: SocketAddr, host: &str, family: Family, via: Option<&Interface>) -> Result<Answer, Failure> {
    let id = Dice::new(Dice::any_seed()).throw() as u16;
    let question = question(id, host, family).map_err(Failure::new)?;
    let socket = tcp::udp(server, via).await.map_err(|problem| Failure::io(&problem))?;
    let failed = |problem: std::io::Error| Failure::io(&problem);
    socket.send(&question).await.map_err(failed)?;
    let mut strays = 0;
    // Larger than what we say that we take, so that a server that does not listen is still read whole.
    let mut packet = [0; 4096];
    loop {
        let size = socket.recv(&mut packet).await.map_err(failed)?;
        match read(&packet[..size], &question, family) {
            Read::NotOurs => strays += 1,
            Read::Truncated => break,
            Read::No(why) => return Err(Failure::new(why)),
            Read::Yes(addresses) => return Ok(Answer { addresses, over_tcp: false, strays }),
        }
    }
    let (mut stream, _) = tcp::connect(server, via).await?;
    let mut message = u16::try_from(question.len()).unwrap_or(0).to_be_bytes().to_vec();
    message.extend_from_slice(&question);
    stream.write_all(&message).await.map_err(failed)?;
    let size = stream.read_u16().await.map_err(failed)?;
    let mut whole = vec![0; usize::from(size)];
    stream.read_exact(&mut whole).await.map_err(failed)?;
    match read(&whole, &question, family) {
        Read::Yes(addresses) => Ok(Answer { addresses, over_tcp: true, strays }),
        Read::No(why) => Err(Failure::new(why)),
        Read::NotOurs | Read::Truncated => Err(Failure::new("what the resolver answers is not DNS")),
    }
}

const HEADER: usize = 12;
/// The records at the end of our question: one, that says how large a packet we take.
const EXTRA: [u8; 11] = [0, 0, 41, 0x04, 0xd0, 0, 0, 0, 0, 0, 0];

/// A question for one kind of address of one name (RFC 1035), that says that we take 1232 bytes (RFC 6891).
pub fn question(id: u16, host: &str, family: Family) -> Result<Vec<u8>, String> {
    let host = crate::target::name(host)?;
    let mut bytes = Vec::with_capacity(64);
    for word in [id, 0x0100, 1, 0, 0, 1] {
        bytes.extend_from_slice(&word.to_be_bytes());
    }
    for label in host.split('.') {
        bytes.push(label.len() as u8);
        bytes.extend_from_slice(label.as_bytes());
    }
    bytes.push(0);
    bytes.extend_from_slice(&family.record().to_be_bytes());
    bytes.extend_from_slice(&1_u16.to_be_bytes());
    bytes.extend_from_slice(&EXTRA);
    Ok(bytes)
}

/// What a packet turned out to be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    /// The addresses. There may be none.
    Yes(Vec<IpAddr>),
    /// The resolver says no, and this is why.
    No(&'static str),
    /// It did not fit.
    Truncated,
    /// It does not answer what we asked, or cannot be understood.
    NotOurs,
}

/// Reads an answer to this question. Whatever is not one is [`Read::NotOurs`], so that who sends rubbish, or an answer
/// to another question, does not end the wait for the good one.
pub fn read(packet: &[u8], question: &[u8], family: Family) -> Read {
    parse(packet, question, family).unwrap_or(Read::NotOurs)
}

fn parse(packet: &[u8], question: &[u8], family: Family) -> Option<Read> {
    let word = |at: usize| Some(u16::from_be_bytes([*packet.get(at)?, *packet.get(at + 1)?]));
    let flags = word(2)?;
    if word(0)? != u16::from_be_bytes([question[0], question[1]]) || flags & 0x8000 == 0 {
        return None;
    }
    let asked = question.get(HEADER..question.len() - EXTRA.len())?;
    let code = flags & 0xf;
    // A server that did not understand may answer without the question.
    if code != 0 && word(4)? == 0 {
        return Some(refusal(code));
    }
    let mut at = HEADER + asked.len();
    if word(4)? != 1 || !packet.get(HEADER..at)?.eq_ignore_ascii_case(asked) {
        return None;
    }
    if code != 0 {
        return Some(refusal(code));
    }
    if flags & 0x0200 != 0 {
        return Some(Read::Truncated);
    }
    let mut addresses = Vec::new();
    for _ in 0..word(6)? {
        at = after_name(packet, at)?;
        let (record, class, size) = (word(at)?, word(at + 2)?, usize::from(word(at + 8)?));
        let data = packet.get(at + 10..at + 10 + size)?;
        at += 10 + size;
        // Names in between (CNAME) are stepped over: the addresses behind them are in the same answer.
        if class != 1 || record != family.record() {
            continue;
        }
        addresses.push(match family {
            Family::V4 => Ipv4Addr::from(<[u8; 4]>::try_from(data).ok()?).into(),
            Family::V6 => Ipv6Addr::from(<[u8; 16]>::try_from(data).ok()?).into(),
        });
    }
    Some(Read::Yes(addresses))
}

fn refusal(code: u16) -> Read {
    Read::No(match code {
        1 => "the resolver did not understand the question",
        2 => "the resolver could not find out",
        3 => "the name does not exist",
        5 => "the resolver refuses to answer",
        _ => "the resolver says that something is wrong",
    })
}

/// Where a name ends. One that goes on somewhere else ends here for us, so nobody can make us go round in circles.
fn after_name(packet: &[u8], mut at: usize) -> Option<usize> {
    loop {
        let size = *packet.get(at)?;
        match size {
            0 => return Some(at + 1),
            1..=63 => at += 1 + usize::from(size),
            0xc0.. => return Some(at + 2),
            _ => return None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    /// An answer with these records, each with a name that points at the question.
    fn answer(question: &[u8], flags: u16, records: &[(u16, &[u8])]) -> Vec<u8> {
        let mut packet = question[..question.len() - EXTRA.len()].to_vec();
        packet[2..4].copy_from_slice(&flags.to_be_bytes());
        packet[6..8].copy_from_slice(&(records.len() as u16).to_be_bytes());
        packet[10..12].copy_from_slice(&[0, 0]);
        for (record, data) in records {
            packet.extend_from_slice(&[0xc0, 0x0c]);
            packet.extend_from_slice(&record.to_be_bytes());
            packet.extend_from_slice(&[0, 1, 0, 0, 0, 60]);
            packet.extend_from_slice(&(data.len() as u16).to_be_bytes());
            packet.extend_from_slice(data);
        }
        packet
    }

    #[test]
    fn a_question_is_the_one_of_the_rfc() {
        let bytes = question(0x1234, "Example.com", Family::V6).unwrap();
        let mut expected = vec![0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 1];
        expected.extend_from_slice(b"\x07example\x03com\x00\x00\x1c\x00\x01");
        expected.extend_from_slice(&EXTRA);
        assert_eq!(bytes, expected);
        assert!(question(1, "a..b", Family::V4).is_err());
    }

    #[test]
    fn addresses_come_out_from_behind_other_names() {
        let asked = question(7, "example.com", Family::V4).unwrap();
        let packet = answer(&asked, 0x8180, &[(5, b"\x01a\xc0\x0c"), (1, &[192, 0, 2, 1]), (1, &[192, 0, 2, 2])]);
        let expected = vec![IpAddr::from([192, 0, 2, 1]), IpAddr::from([192, 0, 2, 2])];
        assert_eq!(read(&packet, &asked, Family::V4), Read::Yes(expected));
        assert_eq!(read(&answer(&asked, 0x8180, &[]), &asked, Family::V4), Read::Yes(vec![]));
        assert_eq!(read(&answer(&asked, 0x8183, &[]), &asked, Family::V4), Read::No("the name does not exist"));
        assert_eq!(read(&answer(&asked, 0x8380, &[]), &asked, Family::V4), Read::Truncated);
    }

    #[test]
    fn what_answers_something_else_is_not_ours() {
        let asked = question(7, "example.com", Family::V4).unwrap();
        let good = answer(&asked, 0x8180, &[(1, &[192, 0, 2, 1])]);
        for other in [
            answer(&question(8, "example.com", Family::V4).unwrap(), 0x8180, &[(1, &[6, 6, 6, 6])]),
            answer(&question(7, "example.org", Family::V4).unwrap(), 0x8180, &[(1, &[6, 6, 6, 6])]),
            answer(&question(7, "example.com", Family::V6).unwrap(), 0x8180, &[(1, &[6, 6, 6, 6])]),
            answer(&asked, 0x0100, &[]),
            answer(&asked, 0x8180, &[(1, &[6, 6, 6])]),
            good[..good.len() - 1].to_vec(),
        ] {
            assert_eq!(read(&other, &asked, Family::V4), Read::NotOurs, "{other:?}");
        }
    }

    proptest! {
        #[test]
        fn no_packet_breaks_the_reader(mut packet in proptest::collection::vec(any::<u8>(), 0..600), like in any::<bool>()) {
            let asked = question(7, "example.com", Family::V4).unwrap();
            if like {
                // So that it gets past the beginning and into the records.
                let start = answer(&asked, 0x8180, &[]);
                packet.splice(0..0, start);
                packet[7] = 9;
            }
            let _ = read(&packet, &asked, Family::V4);
        }
    }
}
