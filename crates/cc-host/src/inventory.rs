//! What a machine is, to know it before anything changes.
//!
//! It only looks. Files are told by name and size and never opened, addresses and names of volumes and people are left
//! out, and everything goes through [`lab_core::private::scrub`] at the end.

use crate::environment::{environment, find_program, version};
use crate::{Sampler, sys};
use anyhow::Result;
use lab_core::environment::Environment;
use lab_core::lab::Lab;
use lab_core::private::scrub;
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// What we ask for its version, if it is there.
const TOOLS: [&str; 32] = [
    "git",
    "gh",
    "rustc",
    "cargo",
    "rustup",
    "sccache",
    "cargo-nextest",
    "rust-analyzer",
    "clang",
    "ld",
    "make",
    "cmake",
    "ninja",
    "node",
    "npm",
    "pnpm",
    "bun",
    "deno",
    "python3",
    "uv",
    "go",
    "java",
    "swift",
    "xcodebuild",
    "docker",
    "tmux",
    "zellij",
    "rg",
    "fd",
    "ast-grep",
    "jq",
    "claude",
];

/// How many programs of the background to show.
const TOP: usize = 15;
/// How long to look at how busy the machine is and what it draws.
const LOOK: Duration = Duration::from_millis(500);

#[derive(Debug, Serialize)]
struct Inventory {
    environment: Environment,
    free_bytes: Option<u64>,
    /// How busy the processors are, from 0 to 1, how hot and how much is drawn, before we start anything ourselves.
    cpu_ratio: Option<f64>,
    temperature_c: Option<f64>,
    power_w: Option<f64>,
    battery_percent: Option<u32>,
    memory_available_bytes: Option<u64>,
    swap_used_bytes: Option<u64>,
    limits: BTreeMap<&'static str, Option<u64>>,
    terminal: BTreeMap<&'static str, String>,
    shell: Shell,
    /// Where the tools are that have more than one place to come from.
    tool_places: BTreeMap<&'static str, String>,
    drives: Vec<Drive>,
    volumes: Vec<Volume>,
    network: Network,
    background: Vec<Busy>,
    spotlight: Option<Spotlight>,
}

/// A disk that is a thing.
#[derive(Debug, Clone, Serialize)]
pub(crate) struct Drive {
    pub model: Option<String>,
    pub connection: Option<String>,
    pub place: Option<String>,
    pub solid: Option<bool>,
}

#[derive(Debug, Serialize)]
struct Shell {
    login: Option<String>,
    version: Option<String>,
    /// The files that a shell reads when it starts, by name and size.
    startup_files: BTreeMap<String, u64>,
}

#[derive(Debug, PartialEq, Serialize)]
struct Volume {
    at: String,
    total_bytes: u64,
    free_bytes: u64,
}

#[derive(Debug, Serialize)]
struct Network {
    through: Option<String>,
    /// The kinds of the interfaces that lead everywhere, the first one first.
    default_routes: Vec<String>,
    /// The interfaces with an address that others can reach.
    interfaces: BTreeMap<String, Interface>,
    name_servers: Vec<String>,
    /// The variables that send traffic through somebody. Only their names.
    proxies: Vec<&'static str>,
}

#[derive(Debug, Default, Serialize)]
struct Interface {
    kind: Option<&'static str>,
    v4: bool,
    v6: bool,
}

/// All the processes with one name.
#[derive(Debug, Default, Clone, PartialEq, Serialize)]
struct Busy {
    name: String,
    processes: u32,
    /// Of one processor, so 200 are two of them.
    cpu_percent: f64,
    rss_bytes: u64,
}

#[derive(Debug, Serialize)]
struct Spotlight {
    volumes_on: u32,
    volumes_off: u32,
    /// What its programs use now, of one processor.
    cpu_percent: f64,
}

/// Everything that is known of this machine, without what is private.
pub fn take(lab: &Lab) -> Result<Value> {
    // What is asked below starts dozens of programs, so this comes first.
    let mut sampler = Sampler::new(lab.root());
    std::thread::sleep(LOOK);
    let now = sampler.sample();
    let programs = programs();
    let inventory = Inventory {
        environment: environment(lab, &TOOLS),
        free_bytes: now.disk_free_bytes,
        cpu_ratio: now.cpu,
        temperature_c: now.temperature_c,
        power_w: now.power_w,
        battery_percent: sys::battery_percent(),
        memory_available_bytes: now.memory_available_bytes,
        swap_used_bytes: now.swap_used_bytes,
        limits: limits(),
        terminal: ["TERM_PROGRAM", "TERM_PROGRAM_VERSION", "TERM", "COLORTERM", "LANG"]
            .into_iter()
            .filter_map(|name| Some((name, std::env::var(name).ok()?)))
            .chain(["TMUX", "ZELLIJ", "SSH_CONNECTION"].into_iter().filter_map(|name| {
                // What they say is about this session, and that they are there is enough.
                std::env::var_os(name).map(|_| (name, "set".to_owned()))
            }))
            .collect(),
        shell: shell(),
        tool_places: ["git", "rustc", "node", "python3", "claude", "rg"]
            .into_iter()
            .filter_map(|tool| Some((tool, find_program(tool)?.display().to_string())))
            .collect(),
        drives: sys::drives(),
        volumes: sys::ask("df", &["-Pkl"]).map(|text| volumes(&text)).unwrap_or_default(),
        network: network(),
        spotlight: sys::spotlight().map(|(volumes_on, volumes_off)| Spotlight {
            volumes_on,
            volumes_off,
            cpu_percent: programs
                .iter()
                .filter(|one| one.name == "mds" || one.name.starts_with("mds_") || one.name.starts_with("mdworker"))
                .map(|one| one.cpu_percent)
                .sum(),
        }),
        background: programs.into_iter().take(TOP).collect(),
    };
    let mut value = serde_json::to_value(inventory)?;
    let user = std::env::var("USER").ok().filter(|user| user.len() > 2);
    clean(&mut value, user.as_deref());
    Ok(value)
}

/// Takes out what looks private, and the name of whoever is logged in, wherever it is.
fn clean(value: &mut Value, user: Option<&str>) {
    let plain = |text: &str| {
        let text = scrub(text);
        match user {
            Some(user) => text.replace(user, "<user>"),
            None => text,
        }
    };
    match value {
        Value::String(text) => *text = plain(text),
        Value::Array(all) => all.iter_mut().for_each(|one| clean(one, user)),
        Value::Object(fields) => {
            *fields = std::mem::take(fields)
                .into_iter()
                .map(|(name, mut value)| {
                    clean(&mut value, user);
                    (plain(&name), value)
                })
                .collect();
        }
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

/// What one process may have. Nothing means that there is no limit.
fn limits() -> BTreeMap<&'static str, Option<u64>> {
    use rustix::process::{Resource, getrlimit};
    [("open_files", Resource::Nofile), ("processes", Resource::Nproc), ("stack_bytes", Resource::Stack)]
        .into_iter()
        .map(|(name, what)| (name, getrlimit(what).current))
        .collect()
}

fn shell() -> Shell {
    let login = std::env::var("SHELL").ok();
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    // Zsh looks for its own in another folder if somebody says so.
    let zsh = std::env::var_os("ZDOTDIR").map_or_else(|| home.clone(), PathBuf::from);
    let mut files: Vec<PathBuf> = ["zshenv", "zprofile", "zshrc", "zlogin", "profile", "bashrc", "bash.bashrc"]
        .iter()
        .flat_map(|name| [Path::new("/etc").join(name), Path::new("/etc/zsh").join(name)])
        .collect();
    files.extend([".zshenv", ".zprofile", ".zshrc", ".zlogin"].iter().map(|name| zsh.join(name)));
    files.extend(
        [
            ".profile",
            ".bash_profile",
            ".bash_login",
            ".bashrc",
            ".config/fish/config.fish",
            ".config/nushell/config.nu",
        ]
        .iter()
        .map(|name| home.join(name)),
    );
    let startup_files = files
        .into_iter()
        .filter_map(|path| {
            let size = std::fs::metadata(&path).ok()?.len();
            let shown = match path.strip_prefix(&home) {
                Ok(inside) => Path::new("~").join(inside),
                Err(_) => path,
            };
            Some((shown.display().to_string(), size))
        })
        .collect();
    Shell { version: login.as_deref().and_then(version), login, startup_files }
}

/// Where macOS and Xcode have volumes that are only for them. They share the disk with the others, or nobody writes there.
const OF_THE_SYSTEM: [&str; 3] = ["/System/", "/private/var/run/", "/Library/Developer/CoreSimulator/"];

/// What `df -Pkl` says of what is on a disk. How somebody calls a disk of theirs is not said.
fn volumes(text: &str) -> Vec<Volume> {
    let one = |line: &str| {
        let words: Vec<_> = line.split_whitespace().collect();
        // A name can have spaces, so we count from the column with the percent.
        let percent = words.iter().position(|word| word.ends_with('%'))?;
        if !words[0].starts_with("/dev/") || words[0].starts_with("/dev/loop") || percent < 4 {
            return None;
        }
        let kib = |at: usize| words.get(at)?.parse::<u64>().ok().map(|kib| kib * 1024);
        let at = words.get(percent + 1..)?.join(" ");
        if at != "/System/Volumes/Data" && OF_THE_SYSTEM.iter().any(|start| at.starts_with(start)) {
            return None;
        }
        let named = ["/Volumes/", "/media/", "/run/media/", "/mnt/"].into_iter().find(|start| at.starts_with(start));
        Some(Volume {
            at: named.map_or(at, |start| format!("{start}…")),
            total_bytes: kib(percent - 3)?,
            free_bytes: kib(percent - 1)?,
        })
    };
    text.lines().filter_map(one).collect()
}

fn network() -> Network {
    let kind = |name: &String| sys::interface_kind(name).unwrap_or("unknown").to_owned();
    let mut name_servers: Vec<String> = sys::name_servers().iter().map(|server| describe(server)).collect();
    name_servers.sort();
    name_servers.dedup();
    Network {
        through: crate::environment::network(),
        default_routes: sys::default_routes().iter().map(kind).collect(),
        interfaces: interfaces(),
        name_servers,
        proxies: ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"]
            .into_iter()
            .filter(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()))
            .collect(),
    }
}

/// Whose a server of names is, without the address if it says where somebody is.
fn describe(server: &str) -> String {
    // An address of version 6 can have the interface behind.
    let Ok(address) = server.split('%').next().unwrap_or(server).parse::<IpAddr>() else {
        return "something that is not an address".to_owned();
    };
    let known = match address {
        IpAddr::V4(address) => match address.octets() {
            [1, 1, 1, _] | [1, 0, 0, _] => Some("Cloudflare"),
            [8, 8, 8, 8] | [8, 8, 4, 4] => Some("Google"),
            [9, 9, 9, _] | [149, 112, 112, _] => Some("Quad9"),
            [208, 67, 222 | 220, _] => Some("OpenDNS"),
            [100, 100, 100, 100] => Some("Tailscale"),
            [127, ..] => Some("this computer"),
            [10, ..] | [192, 168, ..] | [172, 16..=31, ..] | [169, 254, ..] => Some("the local network"),
            [100, 64..=127, ..] => Some("a VPN or the provider"),
            _ => None,
        },
        IpAddr::V6(address) => match address.segments() {
            [0x2606, 0x4700, 0x4700, ..] => Some("Cloudflare"),
            [0x2001, 0x4860, 0x4860, ..] => Some("Google"),
            [0x2620, 0xfe, ..] => Some("Quad9"),
            _ if address.is_loopback() => Some("this computer"),
            [0xfe80..=0xfebf, ..] | [0xfc00..=0xfdff, ..] => Some("the local network"),
            _ => None,
        },
    };
    known.unwrap_or("another one, probably of the provider").to_owned()
}

/// The interfaces that are up and have an address that is not only for this computer or for this cable.
fn interfaces() -> BTreeMap<String, Interface> {
    let mut all: BTreeMap<String, Interface> = BTreeMap::new();
    let mut first: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: `first` is ours to write, and what is put there we give back below.
    if unsafe { libc::getifaddrs(&mut first) } != 0 {
        return all;
    }
    let mut next = first;
    while !next.is_null() {
        // SAFETY: it is one of the list, which is there until we give it back.
        let one = unsafe { &*next };
        next = one.ifa_next;
        let up = one.ifa_flags & libc::IFF_UP as libc::c_uint != 0;
        if !up || one.ifa_addr.is_null() || one.ifa_name.is_null() {
            continue;
        }
        // SAFETY: the name is a text that ends in a zero, in the same list.
        let name = unsafe { std::ffi::CStr::from_ptr(one.ifa_name) }.to_string_lossy().into_owned();
        // SAFETY: every address begins with its family.
        let family = i32::from(unsafe { (*one.ifa_addr).sa_family });
        let reachable = match family {
            libc::AF_INET => {
                // SAFETY: an address of this family is a `sockaddr_in`. It could be anywhere, so we copy it.
                let address = unsafe { one.ifa_addr.cast::<libc::sockaddr_in>().read_unaligned() };
                let address = std::net::Ipv4Addr::from(u32::from_be(address.sin_addr.s_addr));
                !address.is_loopback() && !address.is_link_local()
            }
            libc::AF_INET6 => {
                // SAFETY: an address of this family is a `sockaddr_in6`. It could be anywhere, so we copy it.
                let address = unsafe { one.ifa_addr.cast::<libc::sockaddr_in6>().read_unaligned() };
                let address = std::net::Ipv6Addr::from(address.sin6_addr.s6_addr);
                !address.is_loopback() && !address.is_unicast_link_local()
            }
            _ => false,
        };
        if reachable {
            let kind = sys::interface_kind(&name);
            let interface = all.entry(name).or_default();
            interface.kind = kind;
            interface.v4 |= family == libc::AF_INET;
            interface.v6 |= family == libc::AF_INET6;
        }
    }
    // SAFETY: it is the list that we got, once, and nobody looks at it any more.
    unsafe { libc::freeifaddrs(first) };
    all
}

/// Everything that runs, by name, what uses the processor most first. `ps` may see what is of others, and we may not.
fn programs() -> Vec<Busy> {
    // The name and not the whole command, which can have anything in it.
    let arguments: &[&str] =
        if cfg!(target_os = "macos") { &["-Aceo", "pcpu=,rss=,comm="] } else { &["-eo", "pcpu=,rss=,comm="] };
    sys::ask("ps", arguments).map(|text| by_name(&text)).unwrap_or_default()
}

fn by_name(text: &str) -> Vec<Busy> {
    let mut all: BTreeMap<&str, Busy> = BTreeMap::new();
    for line in text.lines() {
        let Some((cpu, rest)) = line.trim_start().split_once(char::is_whitespace) else { continue };
        let Some((rss, name)) = rest.trim_start().split_once(char::is_whitespace) else { continue };
        // In some languages the point is a comma.
        let (Ok(cpu), Ok(rss)) = (cpu.replace(',', ".").parse::<f64>(), rss.parse::<u64>()) else { continue };
        let one = all.entry(name.trim()).or_default();
        one.processes += 1;
        one.cpu_percent += cpu;
        one.rss_bytes += rss * 1024;
    }
    let mut all: Vec<_> = all.into_iter().map(|(name, one)| Busy { name: name.to_owned(), ..one }).collect();
    all.sort_by(|one, other| other.cpu_percent.total_cmp(&one.cpu_percent).then(other.rss_bytes.cmp(&one.rss_bytes)));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volumes_without_their_names() {
        let text = "Filesystem 1024-blocks Used Available Capacity Mounted on\n\
                    /dev/disk3s1 1000 400 600 40% /\n\
                    /dev/disk5s1 10 1 9 10% /Volumes/Ada's Photos\n\
                    /dev/disk3s6 1000 9 600 2% /System/Volumes/VM\n\
                    /dev/disk3s5 1000 300 600 34% /System/Volumes/Data\n\
                    /dev/disk9s1 99 98 1 99% /Library/Developer/CoreSimulator/Volumes/iOS_1\n\
                    devfs 1 1 0 100% /dev\n\
                    /dev/loop3 5 5 0 100% /snap/x\n";
        let found = volumes(text);
        assert_eq!(found[0], Volume { at: "/".into(), total_bytes: 1_024_000, free_bytes: 614_400 });
        assert_eq!(found.iter().map(|one| &one.at).collect::<Vec<_>>(), ["/", "/Volumes/…", "/System/Volumes/Data"]);
    }

    #[test]
    fn servers_of_names_do_not_say_where_somebody_is() {
        assert_eq!(describe("1.1.1.1"), "Cloudflare");
        assert_eq!(describe("192.168.1.1"), "the local network");
        assert_eq!(describe("fe80::1%en0"), "the local network");
        assert!(!describe("80.58.61.250").contains("80"));
        assert!(!describe("x.y").contains("x.y"));
    }

    #[test]
    fn programs_with_one_name_are_one() {
        let found = by_name("  1.5  1000 my app\n 0.5 24 my app\n 9,0 1 other\nbroken\n");
        assert_eq!(found[0].name, "other");
        let app = Busy { name: "my app".into(), processes: 2, cpu_percent: 2.0, rss_bytes: 1_048_576 };
        assert_eq!(found[1], app);
    }

    #[test]
    fn nothing_says_who_is_there() {
        let mut value = serde_json::json!({"a": ["/Users/ada/x", "of ada"], "~ada": {"b": "ada@example.com"}});
        clean(&mut value, Some("ada"));
        assert!(!value.to_string().contains("ada"), "{value}");
    }

    #[test]
    fn this_machine_can_be_told() {
        let folder = tempfile::tempdir().unwrap();
        let found = take(&Lab::open(folder.path()).unwrap()).unwrap();
        assert!(found["volumes"].as_array().is_some_and(|all| !all.is_empty()), "{found}");
        assert!(found["background"].as_array().is_some_and(|all| !all.is_empty()), "{found}");
        assert!(found["environment"]["tools"]["git"].is_string(), "{found}");
        assert!(found["cpu_ratio"].as_f64().is_some_and(|busy| (0.0..=1.0).contains(&busy)), "{found}");
        // Not every machine says these two. Whoever reads has to see that nobody knows.
        assert!(found.get("temperature_c").is_some() && found.get("power_w").is_some(), "{found}");
        // It only looks.
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
    }
}
