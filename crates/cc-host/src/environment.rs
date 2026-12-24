//! Where a run happens.

use crate::{child, identity, sampler, sys};
use lab_core::environment::Environment;
use lab_core::lab::Lab;
use lab_core::private::scrub;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// How long a tool may take to say its version.
const LIMIT: Duration = Duration::from_secs(10);

/// Everything that is known about where a run happens, with the versions of these tools. A tool that is not there, or
/// that does not say its version in ten seconds, is not in the answer. Claude Code says nothing here: whoever starts it
/// knows how it was set up.
pub fn environment(lab: &Lab, tools: &[&str]) -> Environment {
    let cores = sys::core_counts();
    let memory = sys::memory();
    let versions = std::thread::scope(|scope| {
        let all: Vec<_> = tools.iter().map(|tool| (*tool, scope.spawn(|| version(tool)))).collect();
        all.into_iter().filter_map(|(tool, asked)| Some((name(tool), asked.join().ok()??))).collect()
    });
    let way = sys::default_interface();
    let network = way.as_deref().and_then(sys::interface_kind);
    let isp = way.as_deref().and_then(|name| lab.config.isp.of(name, network.unwrap_or_default()));
    Environment {
        lab: env!("CARGO_PKG_VERSION").to_owned(),
        host: identity::host_id(),
        os: sys::os(),
        arch: Some(std::env::consts::ARCH.to_owned()),
        cpu: sys::processor(),
        performance_cores: cores.performance,
        efficiency_cores: cores.efficiency,
        memory_bytes: memory.total,
        power: sys::on_battery().map(|battery| if battery { "battery" } else { "ac" }.to_owned()),
        power_mode: sys::power_mode(),
        thermal: sys::thermal(),
        memory_pressure: memory.pressure,
        load_1m: sampler::load_1m(),
        site: lab.config.site.clone(),
        network: network.map(str::to_owned),
        isp: isp.map(str::to_owned),
        claude: None,
        // Whoever measures one says it.
        program: None,
        tools: versions,
    }
}

/// What this computer reaches the network through: `wifi`, `ethernet`, `vpn`, `cellular`.
pub fn network() -> Option<String> {
    sys::interface_kind(&sys::default_interface()?).map(str::to_owned)
}

/// A tool can be given with its path, and its name is only the end of it.
fn name(tool: &str) -> String {
    Path::new(tool).file_name().map_or_else(|| tool.to_owned(), |name| name.to_string_lossy().into_owned())
}

/// Where the program with this name is, as a shell would find it.
pub fn find_program(name: &str) -> Option<PathBuf> {
    let good = |path: &PathBuf| rustix::fs::access(path, rustix::fs::Access::EXEC_OK).is_ok() && path.is_file();
    if name.contains('/') {
        return Some(PathBuf::from(name)).filter(good);
    }
    std::env::split_paths(&std::env::var_os("PATH")?).map(|folder| folder.join(name)).find(good)
}

/// The version that a tool says it has. Nothing if it is not there, or does not say it in time.
pub fn version(tool: &str) -> Option<String> {
    let arguments: &[&str] = match name(tool).as_str() {
        "go" | "zig" | "kubectl" => &["version"],
        "tmux" | "ssh" => &["-V"],
        "java" | "javac" | "xcodebuild" => &["-version"],
        _ => &["--version"],
    };
    let mut command = Command::new(tool);
    command.args(arguments).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // To ask for a version must not install one.
    command.env("RUSTUP_AUTO_INSTALL", "0").env("NO_COLOR", "1").env("DISABLE_AUTOUPDATER", "1");
    let finished = child::measure(command, Some(LIMIT)).ok()?;
    if !finished.ok() {
        return None;
    }
    let said = |bytes: &[u8]| find_version(&String::from_utf8_lossy(bytes));
    said(&finished.stdout).or_else(|| said(&finished.stderr))
}

/// The version in the first line that says something: the first word that has a number, a point and a number. Without
/// one, the whole line.
fn find_version(text: &str) -> Option<String> {
    let line = text.lines().map(str::trim).find(|line| !line.is_empty())?;
    let version = line.split([' ', ',', '(', ')', '"', '/']).find_map(|word| {
        let start = word.find(|letter: char| letter.is_ascii_digit())?;
        // `v1.2`, `go1.26` and `OpenSSH_10.0p2` have one, and `sha256` has none.
        let short = start <= 8 && !word[start..].contains("..");
        let (major, rest) = word[start..].split_once('.')?;
        let good = major.bytes().all(|b| b.is_ascii_digit()) && rest.starts_with(|c: char| c.is_ascii_digit());
        (short && good).then(|| word[start..].trim_end_matches([':', ';', '.']).to_owned())
    });
    Some(version.unwrap_or_else(|| scrub(line).chars().take(80).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_as_tools_write_them() {
        for (text, version) in [
            ("rustc 1.100.1 (ab12cd34e 2026-11-20)", "1.100.1"),
            ("git version 2.54.0 (Apple Git-160)", "2.54.0"),
            ("2.1.358 (Claude Code)\n", "2.1.358"),
            ("v24.3.0", "24.3.0"),
            ("go version go1.26.1 darwin/arm64", "1.26.1"),
            ("\n  tmux 3.6a", "3.6a"),
            ("OpenSSH_10.0p2, LibreSSL 3.3.6", "10.0p2"),
            ("openjdk version \"21.0.2\" 2024-01-16", "21.0.2"),
            ("built from sha256 abc", "built from sha256 abc"),
        ] {
            assert_eq!(find_version(text).as_deref(), Some(version), "{text}");
        }
        assert_eq!(find_version("\n \n"), None);
    }

    #[test]
    fn programs_are_where_the_shell_finds_them() {
        assert!(find_program("sh").unwrap().ends_with("sh"));
        assert_eq!(find_program("/bin/sh").unwrap(), Path::new("/bin/sh"));
        assert_eq!(find_program("no-such-program"), None);
        assert_eq!(find_program("/etc/hosts"), None);
    }

    #[test]
    fn where_we_are() {
        let folder = tempfile::tempdir().unwrap();
        let text = "site = \"here\"\nisp = { wifi = \"wifi\", ethernet = \"ethernet\", vpn = \"vpn\" }";
        std::fs::write(folder.path().join("lab.toml"), text).unwrap();
        let lab = Lab::open(folder.path()).unwrap();
        let angry = folder.path().join("angry");
        std::fs::write(&angry, "#!/bin/sh\necho 1.2.3\nexit 1\n").unwrap();
        let all = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        std::fs::set_permissions(&angry, all).unwrap();
        let angry = angry.to_string_lossy().into_owned();
        let found = environment(&lab, &["cargo", "no-such-tool", &angry]);
        assert_eq!(found.site.as_deref(), Some("here"));
        // Each one is called here as what it is, so whoever gives the connection has the name of the way out.
        let named = found.network.clone().filter(|kind| ["wifi", "ethernet", "vpn"].contains(&kind.as_str()));
        assert_eq!(found.isp, named);
        assert_eq!(found.tools.keys().collect::<Vec<_>>(), ["cargo"]);
        assert!(found.os.is_some() && found.memory_bytes.unwrap() > 1 << 28, "{found:?}");
        assert!(found.performance_cores.unwrap() > 0, "{found:?}");
        assert_eq!(found.differences(&environment(&lab, &["cargo"]), &[]), []);
    }
}
