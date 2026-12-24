//! What a server cannot do without: its program, the variables that it wants, and another computer.

use crate::config::{Server, Transport};
use lab_core::Observed;
use serde::Serialize;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

/// What a server depends on, as it is written down. Nothing is started to know it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Needs {
    /// Its program, as it is written. Nothing: it is not one, it has an address.
    pub command: Option<String>,
    /// Whether that program is on this computer. It is unknown for an address.
    pub there: Observed<bool>,
    /// The variables that its settings ask for, by name.
    pub wants: Vec<String>,
    /// Those of them that are not there, and that have nothing in their place.
    pub missing: Vec<String>,
    /// The computer where what we ask goes: `this computer`, or the name of another one.
    pub goes_to: Observed<String>,
}

/// What we say of an address of this computer.
pub const HERE: &str = "this computer";

impl Needs {
    /// What this server needs.
    pub fn of(server: &Server) -> Self {
        let (command, there, goes_to) = match &server.transport {
            Transport::Stdio { command, args, env, folder } => {
                let path = env.get("PATH").cloned().or_else(|| std::env::var("PATH").ok());
                let there = if command.contains("${") {
                    Observed::unknown("its name has a variable that is not there")
                } else {
                    Observed::Known(find(command, path.as_deref(), folder.as_deref()).is_some())
                };
                (Some(lab_core::private::scrub(command)), there, said_by(args))
            }
            Transport::Http { url, .. } | Transport::Other { url, .. } => {
                let goes_to = Observed::from_option(host(url), "its address has no name of a computer");
                (None, Observed::unknown("it is an address, and nobody has asked it"), goes_to)
            }
        };
        Self { command, there, wants: server.wants.clone(), missing: server.missing.clone(), goes_to }
    }
}

/// A program can go anywhere. If it is told an address, that is most likely where.
fn said_by(args: &[String]) -> Observed<String> {
    let mut hosts: Vec<String> = Vec::new();
    for arg in args {
        let Some(at) = arg.find("https://").or_else(|| arg.find("http://")) else { continue };
        hosts.extend(host(&arg[at..]).filter(|host| !hosts.contains(host)));
    }
    if hosts.is_empty() {
        return Observed::unknown("a program can go wherever it wants, and its settings do not say where");
    }
    Observed::estimated(hosts.join(", "), "the addresses in its arguments")
}

/// The computer of an address, without a login and without a port.
fn host(url: &str) -> Option<String> {
    let (_, rest) = url.split_once("://")?;
    let place = rest.split(['/', '?', '#']).next()?;
    let place = place.rsplit_once('@').map_or(place, |(_, place)| place);
    let name = if place.starts_with('[') {
        &place[..=place.find(']')?]
    } else {
        place.split_once(':').map_or(place, |(name, _)| name)
    };
    let here = name == "localhost" || name == "[::1]" || name.starts_with("127.");
    (!name.is_empty()).then(|| if here { HERE.to_owned() } else { lab_core::private::scrub(name) })
}

/// The file of a program, as the system looks for it.
fn find(command: &str, path: Option<&str>, folder: Option<&Path>) -> Option<PathBuf> {
    let from = |place: &Path| folder.map_or_else(|| place.to_owned(), |folder| folder.join(place));
    let runs = |file: &PathBuf| file.metadata().is_ok_and(|is| is.is_file() && is.permissions().mode() & 0o111 != 0);
    if command.is_empty() {
        return None;
    }
    if command.contains('/') {
        return Some(from(Path::new(command))).filter(runs);
    }
    std::env::split_paths(path?).map(|place| from(&place).join(command)).find(runs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_there_or_not() {
        let home = tempfile::tempdir().unwrap();
        let bin = home.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        for (name, mode) in [("runs", 0o755), ("does-not", 0o644)] {
            std::fs::write(bin.join(name), "").unwrap();
            std::fs::set_permissions(bin.join(name), std::fs::Permissions::from_mode(mode)).unwrap();
        }
        let path = format!("/nowhere:{}", bin.display());
        let find = |command: &str| find(command, Some(&path), Some(home.path())).is_some();
        assert!(find("runs") && find("bin/runs") && find("./bin/runs"));
        assert!(find(bin.join("runs").to_str().unwrap()));
        for wrong in ["does-not", "bin", "bin/does-not", "./runs", "nobody", ""] {
            assert!(!find(wrong), "{wrong}");
        }
        assert!(super::find("runs", None, None).is_none());
    }

    #[test]
    fn where_what_we_ask_goes() {
        for (url, expected) in [
            ("https://ada:secret@example.com:8443/mcp?key=a", Some("example.com")),
            ("http://localhost:3000/mcp", Some(HERE)),
            ("http://127.0.0.1/mcp", Some(HERE)),
            ("http://[::1]:80/mcp", Some(HERE)),
            ("http://[2001:db8::1]:80/mcp", Some("[2001:db8::1]")),
            ("http:///mcp", None),
            ("nothing", None),
        ] {
            assert_eq!(host(url).as_deref(), expected, "{url}");
        }
        let said = |args: &[&str]| said_by(&args.iter().map(ToString::to_string).collect::<Vec<_>>());
        assert!(matches!(said(&["--stdio", "/data"]), Observed::Unknown(_)));
        let proxied = said(&["mcp-remote", "--url=https://example.com/mcp", "https://example.com/other"]);
        assert_eq!(proxied.value().map(String::as_str), Some("example.com"));
        assert!(!proxied.is_known());
    }
}
