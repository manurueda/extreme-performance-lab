//! What macOS says to somebody who is not root.

pub(crate) mod iokit;
pub(crate) mod mach;
pub(crate) mod process;
mod smc;
pub(crate) mod sysctl;

use crate::inventory::Drive;
use crate::sampler::{Cores, Disks, Kind, Memory, Ticks};
use iokit::Object;
use lab_core::event::{Pressure, Thermal};
use std::ffi::{CStr, c_char, c_int};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

pub(crate) use process::{WAITED_IO, file, processes, start, usage};

/// How long a small program of the system may take to answer.
const SHORT: Duration = Duration::from_secs(5);

/// What went by from one reading to the next. The counters of the kernel have 32 bits, and they go around.
pub(crate) fn since(now: u64, before: u64) -> u64 {
    now.wrapping_sub(before) & u64::from(u32::MAX)
}

pub(crate) fn cores() -> Option<Vec<Ticks>> {
    mach::processors()
}

/// Of which kind each processor is, in the order of their numbers.
pub(crate) fn kinds() -> Vec<Kind> {
    let Some(cpus) = Object::at(c"IODeviceTree:/cpus") else { return Vec::new() };
    let mut all: Vec<(i64, Kind)> = cpus
        .children(c"IODeviceTree")
        .iter()
        .filter_map(|cpu| {
            let number = cpu.property("logical-cpu-id")?.number()?;
            let kind = match cpu.property("cluster-type")?.bytes()?.first()? {
                b'P' => Kind::Performance,
                b'E' => Kind::Efficiency,
                _ => Kind::Unknown,
            };
            Some((number, kind))
        })
        .collect();
    all.sort_by_key(|(number, _)| *number);
    // The numbers have to be 0, 1, 2… or else we do not know which one is which.
    let whole = all.iter().enumerate().all(|(at, (number, _))| i64::try_from(at) == Ok(*number));
    if whole { all.into_iter().map(|(_, kind)| kind).collect() } else { Vec::new() }
}

pub(crate) fn memory() -> Memory {
    let total = sysctl::number("hw.memsize");
    let page = sysctl::number("hw.pagesize").unwrap_or(16384);
    let pages = mach::memory();
    let bytes = |count: u32| u64::from(count) * page;
    let compressed = pages.as_ref().map(|pages| bytes(pages.compressor_page_count));
    let used = pages.as_ref().map(|pages| {
        // What programs wrote and cannot be thrown away, what the kernel holds, and what is compressed.
        bytes(pages.internal_page_count.saturating_sub(pages.purgeable_count))
            + bytes(pages.wire_count)
            + bytes(pages.compressor_page_count)
    });
    Memory {
        total,
        used,
        available: total.zip(used).map(|(total, used)| total.saturating_sub(used)),
        compressed,
        swap_used: sysctl::swap_used(),
        pressure: match sysctl::number("kern.memorystatus_vm_pressure_level") {
            Some(1) => Some(Pressure::Normal),
            Some(2) => Some(Pressure::Warning),
            Some(4) => Some(Pressure::Critical),
            _ => None,
        },
    }
}

/// How busy the graphics processor is, from 0 to 1. The names are not documented, so any of them can be missing.
pub(crate) fn gpu() -> Option<f64> {
    iokit::services(c"IOAccelerator")
        .iter()
        .filter_map(|gpu| gpu.property("PerformanceStatistics")?.get("Device Utilization %")?.number())
        .max()
        .map(|percent| (percent as f64 / 100.0).clamp(0.0, 1.0))
}

/// What went to and came from the disks that are a thing, and not a file inside of another disk.
pub(crate) fn disks() -> Disks {
    let (mut read, mut written, mut took) = (0, 0, 0);
    for driver in iokit::services(c"IOBlockStorageDriver") {
        let how = driver.property_above("Protocol Characteristics").and_then(|all| all.get("Physical Interconnect"));
        if how.and_then(|how| how.text()).as_deref() == Some("Virtual Interface") {
            continue;
        }
        let Some(counts) = driver.property("Statistics") else { continue };
        let count = |name| counts.get(name).and_then(|n| n.number()).and_then(|n| u64::try_from(n).ok()).unwrap_or(0);
        read += count("Bytes (Read)");
        written += count("Bytes (Write)");
        // In nanoseconds, from when each one is asked for until it is done.
        took += count("Total Time (Read)") + count("Total Time (Write)");
    }
    // Some drivers count what they read and leave the rest at zero. No machine starts without writing something.
    let some = |count| (count > 0).then_some(count);
    Disks { read: some(read), written: some(written), waiting: None, took_ns: some(took) }
}

unsafe extern "C" {
    fn notify_register_check(name: *const c_char, token: *mut c_int) -> u32;
    fn notify_get_state(token: c_int, state: *mut u64) -> u32;
}

/// What the kernel says about heat. `NSProcessInfo.thermalState` says less: it still calls it fair when the machine has
/// begun to slow down.
pub(crate) fn thermal() -> Option<Thermal> {
    static TOKEN: OnceLock<Option<c_int>> = OnceLock::new();
    let token = (*TOKEN.get_or_init(|| {
        let mut token = 0;
        // SAFETY: the name ends in a zero, and `token` is ours to write.
        let status = unsafe { notify_register_check(c"com.apple.system.thermalpressurelevel".as_ptr(), &mut token) };
        (status == 0).then_some(token)
    }))?;
    let mut level = 0;
    // SAFETY: the token is one that was given to us and that we never cancel, and `level` is ours to write.
    if unsafe { notify_get_state(token, &mut level) } != 0 {
        return None;
    }
    match level {
        0 => Some(Thermal::Nominal),
        1 => Some(Thermal::Fair),
        2 => Some(Thermal::Serious),
        3 | 4 => Some(Thermal::Critical),
        _ => None,
    }
}

/// The one of the hottest core.
pub(crate) fn temperature() -> Option<f64> {
    smc::temperature()
}

/// Only root may know it.
pub(crate) fn chip_energy_uj() -> Option<u64> {
    None
}

/// What the whole machine draws now, with its screen and all that is in it.
pub(crate) fn power_w() -> Option<f64> {
    smc::power()
}

pub(crate) fn on_battery() -> Option<bool> {
    match iokit::power_source()?.as_str() {
        "AC Power" => Some(false),
        "Battery Power" | "UPS Power" => Some(true),
        _ => None,
    }
}

pub(crate) fn os() -> Option<String> {
    let version = sysctl::text("kern.osproductversion")?;
    Some(match sysctl::text("kern.osversion") {
        Some(build) => format!("macOS {version} ({build})"),
        None => format!("macOS {version}"),
    })
}

pub(crate) fn processor() -> Option<String> {
    sysctl::text("machdep.cpu.brand_string")
}

/// How many cores there are of each kind.
pub(crate) fn core_counts() -> Cores {
    let mut cores = Cores::default();
    for level in 0..sysctl::number("hw.nperflevels").unwrap_or(0).min(8) {
        let count = sysctl::number(&format!("hw.perflevel{level}.physicalcpu")).and_then(|n| u32::try_from(n).ok());
        // The fastest ones are the first level, however Apple calls them, and there can be more than two.
        if sysctl::text(&format!("hw.perflevel{level}.name")).as_deref() == Some("Efficiency") {
            cores.efficiency = Some(cores.efficiency.unwrap_or(0) + count.unwrap_or(0));
        } else {
            cores.performance = Some(cores.performance.unwrap_or(0) + count.unwrap_or(0));
        }
    }
    if cores.performance.is_none() {
        cores.performance = sysctl::number("hw.physicalcpu").and_then(|n| u32::try_from(n).ok());
    }
    cores
}

/// What a small program of the system answers, if it does so soon and well.
pub(crate) fn ask(program: &str, arguments: &[&str]) -> Option<String> {
    let mut command = Command::new(program);
    command.args(arguments);
    crate::child::answer(command, SHORT)
}

pub(crate) fn power_mode() -> Option<String> {
    parse_power_mode(&ask("/usr/bin/pmset", &["-g"])?)
}

/// `pmset` calls it `powermode` where there is a high one, and `lowpowermode` where there is not.
fn parse_power_mode(text: &str) -> Option<String> {
    let value = text.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        matches!(words.next(), Some("powermode" | "lowpowermode")).then(|| words.next()).flatten()
    })?;
    match value {
        "0" => Some("automatic".to_owned()),
        "1" => Some("low".to_owned()),
        "2" => Some("high".to_owned()),
        _ => None,
    }
}

/// Which interface what leaves this computer goes through.
pub(crate) fn default_interface() -> Option<String> {
    let text = ask("/sbin/route", &["-n", "get", "default"])?;
    text.lines().find_map(|line| Some(line.trim().strip_prefix("interface:")?.trim().to_owned()))
}

/// What an interface is. Its name does not say it: `en0` is Wi-Fi on a laptop.
pub(crate) fn interface_kind(name: &str) -> Option<&'static str> {
    if ["utun", "ipsec", "ppp", "tun", "tap", "wg"].iter().any(|start| name.starts_with(start)) {
        return Some("vpn");
    }
    /// `_IOWR('i', 173, struct ifreq)`, of `sys/sockio.h`.
    const SIOCGIFFUNCTIONALTYPE: libc::c_ulong =
        0xc000_0000 | ((size_of::<libc::ifreq>() as libc::c_ulong) << 16) | ((b'i' as libc::c_ulong) << 8) | 173;
    // SAFETY: an `ifreq` is made of numbers, and all of them can be zero.
    let mut ask: libc::ifreq = unsafe { std::mem::zeroed() };
    // The last one stays zero, so that the name has an end.
    if name.len() >= ask.ifr_name.len() {
        return None;
    }
    for (to, from) in ask.ifr_name.iter_mut().zip(name.bytes()) {
        *to = from as c_char;
    }
    let socket = rustix::net::socket(rustix::net::AddressFamily::INET, rustix::net::SocketType::DGRAM, None).ok()?;
    // SAFETY: the socket is open, and this request reads and writes one `ifreq`, which `ask` is.
    if unsafe { libc::ioctl(std::os::fd::AsRawFd::as_raw_fd(&socket), SIOCGIFFUNCTIONALTYPE, &mut ask) } != 0 {
        return None;
    }
    // SAFETY: the system has just written this field, and any 32 bits are a number.
    match unsafe { ask.ifr_ifru.ifru_functional_type } {
        1 => Some("loopback"),
        2 => Some("ethernet"),
        3 => Some("wifi"),
        5 => Some("cellular"),
        _ => None,
    }
}

/// The interfaces that lead everywhere, one for each way out.
pub(crate) fn default_routes() -> Vec<String> {
    ask("/usr/sbin/netstat", &["-rn", "-f", "inet"]).map(|text| parse_routes(&text)).unwrap_or_default()
}

/// Destination, gateway, flags and interface, in the columns of `netstat`.
fn parse_routes(text: &str) -> Vec<String> {
    let interface = |line: &str| {
        let mut words = line.split_whitespace();
        (words.next() == Some("default")).then(|| words.nth(2).map(str::to_owned)).flatten()
    };
    text.lines().filter_map(interface).collect()
}

/// The servers of names that the system asks.
pub(crate) fn name_servers() -> Vec<String> {
    let text = ask("/usr/sbin/scutil", &["--dns"]).unwrap_or_default();
    let server = |line: &str| {
        let (name, value) = line.trim().split_once(" : ")?;
        name.starts_with("nameserver[").then(|| value.trim().to_owned())
    };
    text.lines().filter_map(server).collect()
}

/// The disks that are a thing, and not a file inside of another disk.
pub(crate) fn drives() -> Vec<Drive> {
    let text = |all: &Option<iokit::Value>, name: &str| all.as_ref()?.get(name)?.text();
    iokit::services(c"IOBlockStorageDevice")
        .iter()
        .filter_map(|device| {
            let (what, how) = (device.property("Device Characteristics"), device.property("Protocol Characteristics"));
            let connection = text(&how, "Physical Interconnect");
            (connection.as_deref() != Some("Virtual Interface")).then(|| Drive {
                model: text(&what, "Product Name").map(|name| name.trim().to_owned()),
                connection,
                place: text(&how, "Physical Interconnect Location"),
                solid: text(&what, "Medium Type").map(|kind| kind == "Solid State"),
            })
        })
        .collect()
}

/// How full the battery is, in percent.
pub(crate) fn battery_percent() -> Option<u32> {
    parse_battery(&ask("/usr/bin/pmset", &["-g", "batt"])?)
}

fn parse_battery(text: &str) -> Option<u32> {
    let (before, _) = text.split_once('%')?;
    before.rsplit(|letter: char| !letter.is_ascii_digit()).next()?.parse().ok()
}

/// On how many volumes Spotlight looks at what changes, and on how many it does not.
pub(crate) fn spotlight() -> Option<(u32, u32)> {
    let text = ask("/usr/bin/mdutil", &["-s", "-a"])?;
    let count = |what: &str| u32::try_from(text.matches(what).count()).unwrap_or(u32::MAX);
    Some((count("Indexing enabled"), count("Indexing disabled")))
}

/// Something that only this machine has, and that is never shown as it is.
pub(crate) fn machine_secret() -> Option<Vec<u8>> {
    let mut id = [0_u8; 16];
    let wait = libc::timespec { tv_sec: 1, tv_nsec: 0 };
    // SAFETY: the system writes the 16 bytes of a UUID, which is what there is, and only reads `wait`.
    (unsafe { libc::gethostuuid(id.as_mut_ptr(), &wait) } == 0 && id != [0; 16]).then(|| id.to_vec())
}

/// What changes each time that the machine starts.
pub(crate) fn boot() -> Option<String> {
    sysctl::text("kern.bootsessionuuid")
}

/// Text that ends in a zero, or where its place ends.
pub(crate) fn c_text(bytes: &[c_char]) -> String {
    let bytes: Vec<u8> = bytes.iter().map(|byte| *byte as u8).take_while(|byte| *byte != 0).collect();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// A name for the system, which cannot have a zero inside.
fn c_name(text: &str) -> Option<std::ffi::CString> {
    std::ffi::CString::new(text).ok()
}

/// The name of a class or of a plane of IOKit.
type Name = &'static CStr;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_ways_to_write_the_power_mode() {
        assert_eq!(parse_power_mode(" sleep  1\n powermode            2\n").as_deref(), Some("high"));
        assert_eq!(parse_power_mode(" lowpowermode         1\n").as_deref(), Some("low"));
        assert_eq!(parse_power_mode(" powermode 7\n"), None);
        assert_eq!(parse_power_mode(""), None);
    }

    #[test]
    fn ways_out_and_batteries() {
        let text = "Routing tables\n\nInternet:\nDestination Gateway Flags Netif Expire\n\
                    default 192.168.1.1 UGScg en0\ndefault link#22 UCSIg utun4\n127 127.0.0.1 UCS lo0\n";
        assert_eq!(parse_routes(text), ["en0", "utun4"]);
        assert_eq!(parse_battery(" -InternalBattery-0 (id=123)\t87%; charging; 0:40 remaining"), Some(87));
        assert_eq!(parse_battery("Now drawing from 'AC Power'"), None);
    }

    #[test]
    fn the_counters_go_around() {
        assert_eq!(since(5, u64::from(u32::MAX) - 4), 10);
        assert_eq!(since(12, 2), 10);
    }

    #[test]
    fn the_loopback_is_what_it_is() {
        assert_eq!(interface_kind("lo0"), Some("loopback"));
        assert_eq!(interface_kind("utun4"), Some("vpn"));
        assert_eq!(interface_kind("this-name-is-far-too-long"), None);
    }

    #[test]
    fn every_processor_has_its_kind_or_none_has() {
        let kinds = kinds();
        assert!(kinds.is_empty() || Some(kinds.len()) == cores().map(|cores| cores.len()), "{kinds:?}");
    }
}
