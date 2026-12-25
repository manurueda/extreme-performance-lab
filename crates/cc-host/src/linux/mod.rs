//! What Linux says to somebody who is not root, in `/proc` and `/sys`.

mod parse;
mod process;

use crate::inventory::Drive;
use crate::sampler::{Cores, Disks, Kind, Memory, Ticks};
use lab_core::event::{Pressure, Thermal};
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) use process::{WAITED_IO, file, processes, start, usage};

/// What went by from one reading to the next. Some counters go back a little, and then nothing went by.
pub(crate) fn since(now: u64, before: u64) -> u64 {
    now.saturating_sub(before)
}

fn text(path: impl AsRef<Path>) -> Option<String> {
    let text = fs::read_to_string(path).ok()?.trim().to_owned();
    (!text.is_empty()).then_some(text)
}

fn number(path: impl AsRef<Path>) -> Option<i64> {
    text(path)?.parse().ok()
}

fn folders(path: &str) -> Vec<PathBuf> {
    let mut all: Vec<_> =
        fs::read_dir(path).into_iter().flatten().filter_map(|entry| Some(entry.ok()?.path())).collect();
    all.sort();
    all
}

pub(crate) fn cores() -> Option<Vec<Ticks>> {
    let all = parse::stat(&text("/proc/stat")?);
    (!all.is_empty()).then_some(all)
}

/// Of which kind each processor is. Only the kernel of a processor with two kinds says it.
pub(crate) fn kinds() -> Vec<Kind> {
    let of = |name: &str| text(format!("/sys/devices/{name}/cpus")).map(|list| parse::list(&list)).unwrap_or_default();
    let (performance, efficiency) = (of("cpu_core"), of("cpu_atom"));
    if performance.is_empty() || efficiency.is_empty() {
        return Vec::new();
    }
    let count = performance.iter().chain(&efficiency).max().map_or(0, |last| last + 1);
    (0..count)
        .map(|cpu| match (performance.contains(&cpu), efficiency.contains(&cpu)) {
            (true, false) => Kind::Performance,
            (false, true) => Kind::Efficiency,
            _ => Kind::Unknown,
        })
        .collect()
}

pub(crate) fn memory() -> Memory {
    let Some(info) = text("/proc/meminfo") else { return Memory::default() };
    let kib = |name| parse::meminfo(&info, name);
    let total = kib("MemTotal");
    let mut available = kib("MemAvailable");
    // Inside of a container there is what its limit leaves, however much the machine has.
    if let Some(left) = room_in_groups() {
        available = Some(available.map_or(left, |available| available.min(left)));
    }
    let pressure = text("/proc/pressure/memory").as_deref().and_then(parse::pressure);
    Memory {
        total,
        used: total.zip(kib("MemAvailable")).map(|(total, available)| total.saturating_sub(available)),
        available,
        compressed: kib("Zswap"),
        swap_used: kib("SwapTotal").zip(kib("SwapFree")).map(|(total, free)| total.saturating_sub(free)),
        pressure: pressure.map(|(some, full)| {
            // Tenths of the last ten seconds in which somebody, or everybody, waited for memory. The lines are ours.
            if full >= 10.0 {
                Pressure::Critical
            } else if some >= 10.0 {
                Pressure::Warning
            } else {
                Pressure::Normal
            }
        }),
    }
}

/// What is left until the tightest limit of the control groups that we are in.
fn room_in_groups() -> Option<u64> {
    let ours = text("/proc/self/cgroup")?;
    let ours = ours.lines().find_map(|line| line.strip_prefix("0::"))?.trim_start_matches('/').to_owned();
    let root = Path::new("/sys/fs/cgroup");
    let whole = root.join(ours);
    whole
        .ancestors()
        .take_while(|folder| folder.starts_with(root))
        .filter_map(|folder| {
            let limit: u64 = text(folder.join("memory.max"))?.parse().ok()?;
            // What it has of files can be thrown away, so it is not in the way.
            let files = text(folder.join("memory.stat")).and_then(|all| parse::field(&all, "inactive_file"));
            let used: u64 = text(folder.join("memory.current"))?.parse().ok()?;
            Some(limit.saturating_sub(used.saturating_sub(files.unwrap_or(0))))
        })
        .min()
}

/// How busy the graphics processor is. Only the driver of AMD says it to anybody.
pub(crate) fn gpu() -> Option<f64> {
    folders("/sys/class/drm")
        .iter()
        .filter_map(|card| number(card.join("device/gpu_busy_percent")))
        .max()
        .map(|percent| (percent as f64 / 100.0).clamp(0.0, 1.0))
}

/// What went to and came from the disks that are a thing, and not made of others.
pub(crate) fn disks() -> Disks {
    // A kernel without pressure stall information has no such file, or one that cannot be read. Then nobody knows.
    let waiting = text("/proc/pressure/io").as_deref().and_then(parse::pressure);
    let waiting = waiting.map(|(some, _)| (some / 100.0).clamp(0.0, 1.0));
    let Some(all) = text("/proc/diskstats") else { return Disks { waiting, ..Disks::default() } };
    let real = |name: &str| {
        // A slash in a name is an exclamation mark there.
        Path::new("/sys/block").join(name.replace('/', "!")).join("device").exists()
    };
    let (read, written) = parse::diskstats(&all, real).unzip();
    Disks { read, written, waiting, took_ns: None }
}

/// How far the hottest zone is on its way to where the kernel begins to slow down, and to stop.
pub(crate) fn thermal() -> Option<Thermal> {
    folders("/sys/class/thermal")
        .iter()
        .filter_map(|zone| {
            let now = number(zone.join("temp"))?;
            let points = (0..32).map_while(|at| {
                let kind = text(zone.join(format!("trip_point_{at}_type")))?;
                Some((kind, number(zone.join(format!("trip_point_{at}_temp"))).unwrap_or(0)))
            });
            parse::thermal(now, &points.collect::<Vec<_>>())
        })
        .max()
}

pub(crate) fn temperature() -> Option<f64> {
    folders("/sys/class/thermal")
        .iter()
        .filter_map(|zone| {
            let kind = text(zone.join("type"))?.to_lowercase();
            let ours = ["x86_pkg_temp", "cpu", "soc", "coretemp", "k10temp"].iter().any(|name| kind.contains(name));
            ours.then(|| number(zone.join("temp"))).flatten().map(|temp| temp as f64 / 1000.0)
        })
        .reduce(f64::max)
}

/// What all the processors have used since some moment, in microjoules. The kernel only tells root, because with it
/// others have found out keys.
pub(crate) fn chip_energy_uj() -> Option<u64> {
    let packages = folders("/sys/class/powercap");
    let packages = packages.iter().filter(|zone| {
        // `intel-rapl:0` is a whole processor, and `intel-rapl:0:1` is a part of it.
        zone.file_name().is_some_and(|name| {
            name.to_string_lossy().strip_prefix("intel-rapl:").is_some_and(|rest| !rest.contains(':'))
        })
    });
    packages
        .filter_map(|zone| u64::try_from(number(zone.join("energy_uj"))?).ok())
        .fold(None, |sum, one| Some(sum.unwrap_or(0) + one))
}

/// There is only the counter.
pub(crate) fn power_w() -> Option<f64> {
    None
}

pub(crate) fn on_battery() -> Option<bool> {
    let supplies = folders("/sys/class/power_supply");
    let kind = |supply: &PathBuf| text(supply.join("type"));
    let battery = supplies.iter().find(|supply| {
        // A mouse has a battery too, and says that it is of a device.
        kind(supply).as_deref() == Some("Battery") && text(supply.join("scope")).as_deref() != Some("Device")
    });
    match battery.and_then(|battery| text(battery.join("status"))) {
        Some(status) => Some(status == "Discharging"),
        None => supplies.iter().any(|supply| kind(supply).as_deref() == Some("Mains")).then_some(false),
    }
}

pub(crate) fn os() -> Option<String> {
    let kernel = text("/proc/sys/kernel/osrelease");
    let name = text("/etc/os-release").and_then(|all| {
        let line = all.lines().find_map(|line| line.strip_prefix("PRETTY_NAME="))?;
        Some(line.trim_matches('"').to_owned())
    });
    match (name, kernel) {
        (Some(name), Some(kernel)) => Some(format!("{name} ({kernel})")),
        (one, other) => one.or(other),
    }
}

pub(crate) fn processor() -> Option<String> {
    let info = text("/proc/cpuinfo")?;
    let line = info.lines().find(|line| line.starts_with("model name"))?;
    Some(line.split_once(':')?.1.trim().to_owned())
}

/// How many cores there are of each kind, or how many there are.
pub(crate) fn core_counts() -> Cores {
    let kinds = kinds();
    let of = |kind| u32::try_from(kinds.iter().filter(|one| **one == kind).count()).ok();
    if kinds.is_empty() {
        let all = cores().and_then(|cores| u32::try_from(cores.len()).ok());
        return Cores { performance: all, efficiency: None };
    }
    Cores { performance: of(Kind::Performance), efficiency: of(Kind::Efficiency) }
}

pub(crate) fn power_mode() -> Option<String> {
    let mode = text("/sys/firmware/acpi/platform_profile")?;
    Some(match mode.as_str() {
        "low-power" | "quiet" | "cool" => "low".to_owned(),
        "balanced" => "automatic".to_owned(),
        "performance" | "balanced-performance" => "high".to_owned(),
        _ => mode,
    })
}

/// Which interface what leaves this computer goes through.
pub(crate) fn default_interface() -> Option<String> {
    default_routes().into_iter().next()
}

pub(crate) fn interface_kind(name: &str) -> Option<&'static str> {
    if ["tun", "tap", "wg", "ppp", "tailscale"].iter().any(|start| name.starts_with(start)) {
        return Some("vpn");
    }
    let folder = Path::new("/sys/class/net").join(name);
    if folder.join("wireless").exists() || folder.join("phy80211").exists() {
        return Some("wifi");
    }
    match number(folder.join("type"))? {
        1 => Some("ethernet"),
        772 => Some("loopback"),
        _ => None,
    }
}

/// The interfaces that lead everywhere, one for each way out.
pub(crate) fn default_routes() -> Vec<String> {
    text("/proc/net/route").map(|text| parse::default_routes(&text)).unwrap_or_default()
}

/// The servers of names that the system asks.
pub(crate) fn name_servers() -> Vec<String> {
    // Where `systemd-resolved` answers, this is whom it asks.
    let text = text("/run/systemd/resolve/resolv.conf").or_else(|| text("/etc/resolv.conf")).unwrap_or_default();
    let server = |line: &str| Some(line.trim().strip_prefix("nameserver")?.trim().to_owned());
    text.lines().filter_map(server).collect()
}

/// The disks that are a thing, and not made of others.
pub(crate) fn drives() -> Vec<Drive> {
    folders("/sys/block")
        .iter()
        .filter(|disk| disk.join("device").exists())
        .map(|disk| {
            let name = disk.file_name().unwrap_or_default().to_string_lossy();
            let connection = match name.get(..2) {
                Some("nv") => Some("NVMe"),
                Some("vd") => Some("Virtual"),
                Some("sd") => Some("SCSI, SATA or USB"),
                Some("mm") => Some("Secure Digital"),
                _ => None,
            };
            Drive {
                model: text(disk.join("device/model")),
                connection: connection.map(str::to_owned),
                place: number(disk.join("removable")).map(|out| if out == 1 { "External" } else { "Internal" }.into()),
                solid: number(disk.join("queue/rotational")).map(|turns| turns == 0),
            }
        })
        .collect()
}

/// How full the battery is, in percent.
pub(crate) fn battery_percent() -> Option<u32> {
    folders("/sys/class/power_supply")
        .iter()
        .find(|supply| text(supply.join("type")).as_deref() == Some("Battery"))
        .and_then(|battery| u32::try_from(number(battery.join("capacity"))?).ok())
}

/// Spotlight is only on a Mac.
pub(crate) fn spotlight() -> Option<(u32, u32)> {
    None
}

/// Something that only this machine has, and that is never shown as it is.
pub(crate) fn machine_secret() -> Option<Vec<u8>> {
    let id = text("/etc/machine-id").or_else(|| text("/var/lib/dbus/machine-id"))?;
    // Of an image that nobody has started yet.
    (id != "uninitialized").then(|| id.into_bytes())
}

/// What changes each time that the machine starts.
pub(crate) fn boot() -> Option<String> {
    text("/proc/sys/kernel/random/boot_id")
}

/// What a small program of the system answers, if it does so soon and well.
pub(crate) fn ask(program: &str, arguments: &[&str]) -> Option<String> {
    let mut command = std::process::Command::new(program);
    command.args(arguments);
    crate::child::answer(command, std::time::Duration::from_secs(5))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_every_linux_says() {
        assert!(!cores().unwrap().is_empty());
        let memory = memory();
        assert!(memory.available.unwrap() <= memory.total.unwrap());
        assert!(boot().is_some());
        assert_eq!(interface_kind("lo"), Some("loopback"));
        assert_eq!(interface_kind("no-such-interface"), None);
    }
}
