//! Which way out this computer uses: the interface, what it is, and the default route.

use lab_core::Observed;
use serde::Serialize;
use std::ffi::{CStr, CString};
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::os::fd::AsFd;

/// What an interface is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// It does not leave this computer.
    Loopback,
    /// A cable.
    Ethernet,
    /// Wi-Fi.
    Wifi,
    /// A mobile network.
    Cellular,
    /// A tunnel. What carries it is behind, and is not seen.
    Vpn,
    /// Made by a program, such as the bridge of some containers.
    Virtual,
    /// The system does not say.
    Unknown,
}

impl Kind {
    /// As it is written in a label.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Loopback => "loopback",
            Self::Ethernet => "ethernet",
            Self::Wifi => "wifi",
            Self::Cellular => "cellular",
            Self::Vpn => "vpn",
            Self::Virtual => "virtual",
            Self::Unknown => "unknown",
        }
    }
}

/// An interface of this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Interface {
    /// As the system calls it. The name does not say what it is: `en0` can be Wi-Fi.
    pub name: String,
    /// What it is.
    pub kind: Kind,
    /// Its number.
    #[serde(skip)]
    pub index: u32,
}

impl Interface {
    /// The one with this name.
    pub fn named(name: &str) -> Result<Self, String> {
        let missing = || format!("there is no interface {name:?} here");
        let text = CString::new(name).map_err(|_| missing())?;
        // SAFETY: `text` is a string that ends in zero and lives until the call returns, and the call only reads it.
        let index = unsafe { libc::if_nametoindex(text.as_ptr()) };
        if index == 0 {
            return Err(missing());
        }
        Ok(Self { name: name.to_owned(), kind: kind(name), index })
    }

    /// Makes a socket go out through here, whatever the routes say.
    pub fn bind(&self, socket: &impl AsFd, v6: bool) -> io::Result<()> {
        use std::os::fd::AsRawFd;
        let fd = socket.as_fd().as_raw_fd();
        #[cfg(target_os = "macos")]
        let result = {
            let (level, option) =
                if v6 { (libc::IPPROTO_IPV6, libc::IPV6_BOUND_IF) } else { (libc::IPPROTO_IP, libc::IP_BOUND_IF) };
            // SAFETY: the descriptor is open while `socket` is borrowed, and the option takes a whole number of 4 bytes,
            // which is what we point at.
            unsafe { libc::setsockopt(fd, level, option, (&raw const self.index).cast(), 4) }
        };
        #[cfg(not(target_os = "macos"))]
        let result = {
            let _ = v6;
            let size = self.name.len() as libc::socklen_t;
            // SAFETY: the descriptor is open while `socket` is borrowed, and the system reads `size` bytes of the name,
            // which has that many.
            unsafe { libc::setsockopt(fd, libc::SOL_SOCKET, libc::SO_BINDTODEVICE, self.name.as_ptr().cast(), size) }
        };
        if result == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
    }
}

/// How this computer would reach an address. Nothing is sent to find out.
pub fn toward(to: IpAddr) -> Observed<Interface> {
    match local_address(to) {
        Ok(local) => match interfaces().into_iter().find(|(_, address)| *address == local) {
            Some((name, _)) => Interface::named(&name).map_or_else(Observed::unknown, Observed::Known),
            None => Observed::unknown("no interface has the address that the system would use"),
        },
        Err(problem) => Observed::unknown(format!("the system has no route: {problem}")),
    }
}

/// The address that we would have for whoever is there.
pub fn local_address(to: IpAddr) -> io::Result<IpAddr> {
    let any: IpAddr = if to.is_ipv4() { Ipv4Addr::UNSPECIFIED.into() } else { Ipv6Addr::UNSPECIFIED.into() };
    let socket = UdpSocket::bind(SocketAddr::new(any, 0))?;
    // For UDP this only chooses the route. The port is the one of `discard`, and nothing goes there anyway.
    socket.connect(SocketAddr::new(to, 9))?;
    Ok(socket.local_addr()?.ip())
}

/// Every interface that is up with each of its addresses.
fn interfaces() -> Vec<(String, IpAddr)> {
    let mut all = Vec::new();
    let mut first: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: the system writes one pointer into `first`, which is ours.
    if unsafe { libc::getifaddrs(&raw mut first) } != 0 {
        return all;
    }
    let mut next = first;
    while !next.is_null() {
        // SAFETY: `next` is not null, and is an entry of the list that `getifaddrs` gave us and that nobody has freed.
        let entry = unsafe { &*next };
        next = entry.ifa_next;
        if entry.ifa_addr.is_null() || entry.ifa_flags & libc::IFF_UP as libc::c_uint == 0 {
            continue;
        }
        // SAFETY: the address is not null and belongs to the same list. Its family says how large it is, and we read
        // only as much as that family has. The system aligns its addresses for the largest of them on neither system,
        // so the reads do not ask for alignment.
        let address: IpAddr = unsafe {
            match i32::from((&raw const (*entry.ifa_addr).sa_family).read_unaligned()) {
                libc::AF_INET => {
                    let address = entry.ifa_addr.cast::<libc::sockaddr_in>().read_unaligned();
                    Ipv4Addr::from(address.sin_addr.s_addr.to_ne_bytes()).into()
                }
                libc::AF_INET6 => {
                    let address = entry.ifa_addr.cast::<libc::sockaddr_in6>().read_unaligned();
                    Ipv6Addr::from(address.sin6_addr.s6_addr).into()
                }
                _ => continue,
            }
        };
        // SAFETY: the name is a string that ends in zero and belongs to the same list.
        let name = unsafe { CStr::from_ptr(entry.ifa_name) };
        all.push((name.to_string_lossy().into_owned(), address));
    }
    // SAFETY: it is the list that `getifaddrs` gave us, it is freed once, and nothing of it is used after.
    unsafe { libc::freeifaddrs(first) };
    all
}

/// Whether the name is one that only tunnels have.
fn is_tunnel(name: &str) -> bool {
    ["utun", "tun", "tap", "ppp", "ipsec", "wg", "tailscale"].iter().any(|start| name.starts_with(start))
}

/// What an interface is, as the system says, and by its name if it says nothing.
#[cfg(target_os = "macos")]
fn kind(name: &str) -> Kind {
    /// `struct ifreq` of `net/if.h`, with the only field that we ask for.
    #[repr(C)]
    struct Request {
        name: [u8; 16],
        kind: u32,
        rest: [u8; 12],
    }
    /// `SIOCGIFFUNCTIONALTYPE`: `_IOWR('i', 173, struct ifreq)`.
    const FUNCTIONAL_TYPE: libc::c_ulong = 0xc020_69ad;
    if is_tunnel(name) {
        return Kind::Vpn;
    }
    let mut request = Request { name: [0; 16], kind: 0, rest: [0; 12] };
    if name.len() >= request.name.len() {
        return Kind::Unknown;
    }
    request.name[..name.len()].copy_from_slice(name.as_bytes());
    let Ok(socket) = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)) else { return Kind::Unknown };
    use std::os::fd::AsRawFd;
    // SAFETY: the socket is open, and the number says that the system reads and writes the 32 bytes of a `struct ifreq`,
    // which is the size of `Request`.
    if unsafe { libc::ioctl(socket.as_raw_fd(), FUNCTIONAL_TYPE, &raw mut request) } != 0 {
        return Kind::Unknown;
    }
    let _ = request.rest;
    match request.kind {
        1 => Kind::Loopback,
        2 if name.starts_with("bridge") || name.starts_with("vmenet") => Kind::Virtual,
        2 => Kind::Ethernet,
        3 | 4 => Kind::Wifi,
        5 => Kind::Cellular,
        6..=8 => Kind::Virtual,
        _ => Kind::Unknown,
    }
}

/// What an interface is, as the system says, and by its name if it says nothing.
#[cfg(not(target_os = "macos"))]
fn kind(name: &str) -> Kind {
    let folder = std::path::Path::new("/sys/class/net").join(name);
    let number = |file: &str| std::fs::read_to_string(folder.join(file)).ok()?.trim().parse::<u32>().ok();
    let kind = number("type");
    // From `linux/if_arp.h`: 772 is loopback, 1 is Ethernet and everything that looks like it, 65534 is a tunnel.
    if kind == Some(772) {
        Kind::Loopback
    } else if folder.join("tun_flags").exists() || kind == Some(65_534) || is_tunnel(name) {
        Kind::Vpn
    } else if folder.join("wireless").exists() || folder.join("phy80211").exists() {
        Kind::Wifi
    } else if name.starts_with("wwan") {
        Kind::Cellular
    } else if folder.join("device").exists() {
        Kind::Ethernet
    } else if folder.exists() {
        Kind::Virtual
    } else {
        Kind::Unknown
    }
}

/// Where everything goes that has no better way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Route {
    /// Through which interface.
    pub interface: Interface,
    /// To whom. A tunnel has nobody.
    pub gateway: Option<String>,
}

/// How this computer reaches the network.
#[derive(Debug, Clone, Serialize)]
pub struct Reach {
    /// The default route of IPv4.
    pub ipv4: Observed<Route>,
    /// The default route of IPv6.
    pub ipv6: Observed<Route>,
}

/// How this computer reaches the network now.
pub fn now() -> Reach {
    Reach { ipv4: default_route(false), ipv6: default_route(true) }
}

/// How long `route` may take to answer.
#[cfg(target_os = "macos")]
const PATIENCE: std::time::Duration = std::time::Duration::from_secs(3);

#[cfg(target_os = "macos")]
fn default_route(v6: bool) -> Observed<Route> {
    use std::process::{Command, Stdio};
    let mut command = Command::new("/sbin/route");
    command.args(["-n", "get", if v6 { "-inet6" } else { "-inet" }, "default"]);
    command.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(problem) => return Observed::unknown(format!("route does not start: {problem}")),
    };
    // What it says fits in a pipe, so it can end before anybody reads.
    let start = std::time::Instant::now();
    while matches!(child.try_wait(), Ok(None)) {
        if start.elapsed() > PATIENCE {
            let _ = child.kill();
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let text = child.wait_with_output().map(|output| output.stdout).unwrap_or_default();
    from_route(&String::from_utf8_lossy(&text))
}

/// What `route -n get default` of a Mac says.
#[cfg(any(target_os = "macos", test))]
fn from_route(text: &str) -> Observed<Route> {
    let field = |name: &str| {
        text.lines().find_map(|line| line.trim().strip_prefix(name)?.strip_prefix(": ").map(|value| value.to_owned()))
    };
    route(field("interface"), field("gateway").filter(|gateway| gateway.parse::<IpAddr>().is_ok()))
}

#[cfg(not(target_os = "macos"))]
fn default_route(v6: bool) -> Observed<Route> {
    let path = if v6 { "/proc/net/ipv6_route" } else { "/proc/net/route" };
    match std::fs::read_to_string(path) {
        Ok(text) => {
            let (interface, gateway) = if v6 { from_ipv6_table(&text) } else { from_ipv4_table(&text) }.unzip();
            route(interface, gateway.flatten())
        }
        Err(problem) => Observed::unknown(format!("{path}: {problem}")),
    }
}

fn route(interface: Option<String>, gateway: Option<String>) -> Observed<Route> {
    match interface {
        Some(name) => match Interface::named(&name) {
            Ok(interface) => Observed::Known(Route { interface, gateway }),
            Err(problem) => Observed::unknown(problem),
        },
        None => Observed::unknown("there is no default route"),
    }
}

/// The default route with the smallest metric in `/proc/net/route`, whose addresses are in the order of the processor.
#[cfg(any(not(target_os = "macos"), test))]
fn from_ipv4_table(text: &str) -> Option<(String, Option<String>)> {
    let routes = text.lines().skip(1).filter_map(|line| {
        let fields: Vec<_> = line.split_whitespace().collect();
        let [name, to, gateway, flags, _, _, metric, mask, ..] = fields[..] else { return None };
        let up = u32::from_str_radix(flags, 16).ok()? & 1 == 1;
        if !up || to != "00000000" || mask != "00000000" {
            return None;
        }
        let gateway = Ipv4Addr::from(u32::from_str_radix(gateway, 16).ok()?.to_ne_bytes());
        let gateway = (!gateway.is_unspecified()).then(|| gateway.to_string());
        Some((metric.parse::<u32>().ok()?, name.to_owned(), gateway))
    });
    routes.min_by_key(|(metric, ..)| *metric).map(|(_, name, gateway)| (name, gateway))
}

/// The same for `/proc/net/ipv6_route`, which has other columns and no title.
#[cfg(any(not(target_os = "macos"), test))]
fn from_ipv6_table(text: &str) -> Option<(String, Option<String>)> {
    let zero = "0".repeat(32);
    let routes = text.lines().filter_map(|line| {
        let fields: Vec<_> = line.split_whitespace().collect();
        let [to, prefix, _, _, gateway, metric, _, _, flags, name] = fields[..] else { return None };
        let flags = u32::from_str_radix(flags, 16).ok()?;
        // Up, and not one of those that say that there is no way (RTF_REJECT).
        if to != zero || prefix != "00" || flags & 1 == 0 || flags & 0x200 != 0 || name == "lo" {
            return None;
        }
        let gateway = Ipv6Addr::from(u128::from_str_radix(gateway, 16).ok()?);
        let gateway = (!gateway.is_unspecified()).then(|| gateway.to_string());
        Some((u32::from_str_radix(metric, 16).ok()?, name.to_owned(), gateway))
    });
    routes.min_by_key(|(metric, ..)| *metric).map(|(_, name, gateway)| (name, gateway))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_stays_here_goes_through_loopback() {
        let here = toward(Ipv4Addr::LOCALHOST.into());
        let here = here.value().unwrap();
        assert_eq!(here.kind, Kind::Loopback);
        assert!(here.name.starts_with("lo"));
        assert!(here.index > 0);
        assert!(Interface::named("nothing0").is_err());
        assert!(Interface::named("with\0zero").is_err());
    }

    #[test]
    fn the_smallest_metric_wins() {
        let table = "Iface\tDestination\tGateway\tFlags\tRefCnt\tUse\tMetric\tMask\tMTU\tWindow\tIRTT\n\
            wlan0\t00000000\t0100A8C0\t0003\t0\t0\t600\t00000000\t0\t0\t0\n\
            eth0\t00000000\t0101A8C0\t0003\t0\t0\t100\t00000000\t0\t0\t0\n\
            old0\t00000000\t0101A8C0\t0002\t0\t0\t1\t00000000\t0\t0\t0\n\
            eth0\t0001A8C0\t00000000\t0001\t0\t0\t100\t00FFFFFF\t0\t0\t0\n";
        assert_eq!(from_ipv4_table(table), Some(("eth0".into(), Some("192.168.1.1".into()))));
        assert_eq!(from_ipv4_table("Iface\n"), None);
        assert_eq!(from_ipv4_table("damaged\n\0\0 x y z\n"), None);
        let none = "0".repeat(32);
        let gateway = "fe800000000000000000000000000001";
        let six = format!(
            "{none} 00 {none} 00 {none} ffffffff 00000001 00000000 00200200 lo\n\
             {none} 00 {none} 00 {gateway} 00000400 00000001 00000000 00000003 eth0\n"
        );
        assert_eq!(from_ipv6_table(&six), Some(("eth0".into(), Some("fe80::1".into()))));
    }

    #[test]
    fn what_a_mac_says_is_read() {
        let name = toward(Ipv4Addr::LOCALHOST.into()).value().unwrap().name.clone();
        let text = format!("   route to: default\ndestination: default\n    gateway: 192.0.2.1\n  interface: {name}\n");
        let route = from_route(&text);
        assert_eq!(route.value().unwrap().gateway.as_deref(), Some("192.0.2.1"));
        assert_eq!(route.value().unwrap().interface.name, name);
        assert_eq!(
            from_route("route: writing to routing socket: not in table"),
            Observed::unknown("there is no default route")
        );
    }

    #[test]
    fn asking_never_breaks() {
        // A machine without a network says so, and one with it names an interface that is there.
        for route in [now().ipv4, now().ipv6] {
            match route {
                Observed::Known(route) => assert!(Interface::named(&route.interface.name).is_ok()),
                other => assert!(matches!(other, Observed::Unknown(_))),
            }
        }
    }
}
