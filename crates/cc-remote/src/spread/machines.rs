//! Which machines can take part, and why the others cannot.

use super::Options;
use super::work::Work;
use crate::check::{Fit, fit, here, there};
use crate::hosts::Host;
use anyhow::{Context, Result, bail};
use cc_cache::files::Input;
use std::collections::BTreeMap;
use std::path::Path;
use std::time::Duration;

/// How long a machine has to say which tools it has. rustup may have to bring one.
const PATIENCE: Duration = Duration::from_secs(600);

/// The files of a workspace that choose the toolchain, and its settings.
pub(crate) const FIRST: [&str; 4] = ["rust-toolchain", "rust-toolchain.toml", ".cargo/config", ".cargo/config.toml"];

/// Where a toolchain has the source of the standard library, if somebody has installed it.
const STD: &str = "lib/rustlib/src/rust";

/// A machine that takes part.
#[derive(Debug, Clone, Default)]
pub(crate) struct Machine {
    pub name: String,
    /// Nothing: this one.
    pub host: Option<Host>,
    /// The version of nextest that it has.
    pub nextest: String,
    /// How many processors it has.
    pub cores: u32,
    /// Its compiler itself, without rustup in between.
    pub compiler: String,
    /// What to tell that one, so that it calls the source of the standard library as we do.
    pub std: String,
}

/// What it is needed for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Need {
    /// To run what is made here.
    Run,
    /// To make what runs here.
    Build,
    /// To make libraries for a build of here, with the macros that are made here.
    Crates,
}

/// What the script `info.sh` finds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Tools {
    rustc: String,
    cargo: String,
    nextest: String,
    config: String,
    native: bool,
    sysroot: String,
    /// Whether it has the source of the standard library.
    source: bool,
}

fn read(text: &str) -> Tools {
    let mut tools = Tools::default();
    for line in text.lines() {
        let (name, value) = line.split_once(' ').unwrap_or((line, ""));
        let value = value.trim().to_owned();
        match name {
            "rustc" => tools.rustc = value,
            "cargo" => tools.cargo = value,
            "nextest" => tools.nextest = value,
            "config" => tools.config = value,
            "native" => tools.native = true,
            "sysroot" => tools.sysroot = value,
            "source" => tools.source = true,
            _ => {}
        }
    }
    tools
}

/// Whether a variable changes what Cargo makes. Those that name a program or a place of one machine are its own.
fn is_flag(name: &str) -> bool {
    let named = ["RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "CARGO_BUILD_RUSTFLAGS", "CARGO_BUILD_TARGET"];
    let other = ["CARGO_INCREMENTAL", "MACOSX_DEPLOYMENT_TARGET", "CFLAGS", "CXXFLAGS", "LDFLAGS", "RUSTC_BOOTSTRAP"];
    named.contains(&name)
        || other.contains(&name)
        || name.starts_with("CARGO_PROFILE_")
        || (name.starts_with("CARGO_TARGET_") && name.ends_with("_RUSTFLAGS"))
}

/// The variables of here that change what Cargo makes.
pub(crate) fn flags() -> BTreeMap<String, String> {
    let text = |(name, value): (std::ffi::OsString, std::ffi::OsString)| {
        Some((name.into_string().ok()?, value.into_string().ok()?)).filter(|(name, _)| is_flag(name))
    };
    std::env::vars_os().filter_map(text).collect()
}

/// Variables that a machine has of its own and that say another thing than ours.
fn other_flags(theirs: &BTreeMap<String, String>, ours: &BTreeMap<String, String>) -> Vec<String> {
    theirs
        .iter()
        .filter(|(name, value)| is_flag(name) && ours.get(*name) != Some(value))
        .map(|(name, _)| name.clone())
        .collect()
}

/// The variables for what runs on another machine: the flags, the toolchain, and those that somebody names.
pub(crate) fn variables(options: &Options, host: &Host) -> Result<BTreeMap<String, String>> {
    let mut all = flags();
    if !host.env.contains_key("RUSTUP_TOOLCHAIN")
        && let Ok(toolchain) = std::env::var("RUSTUP_TOOLCHAIN")
    {
        all.insert("RUSTUP_TOOLCHAIN".to_owned(), toolchain);
    }
    for name in &options.env {
        let value = std::env::var(name).with_context(|| format!("the variable {name} is not here, or is not text"))?;
        all.insert(name.clone(), value);
    }
    Ok(all)
}

/// Those that can take part, and why the others cannot.
pub(crate) fn gather(
    options: &Options,
    root: &Path,
    stage: &Path,
    tree: &[Input],
    need: Need,
) -> Result<(Vec<Machine>, BTreeMap<String, String>)> {
    let root = root.to_str().context("the folder of the workspace has a name that is not text")?;
    let script = include_str!("info.sh");
    let work = Work { script, args: vec![root.to_owned()], ..Default::default() };
    let ran = work.here(PATIENCE)?;
    if ran.code != 0 {
        bail!("nobody can say which tools this machine has: {}", ran.last_words());
    }
    let ours = read(&ran.text("info")?);
    if ours.rustc.is_empty() || ours.cargo.is_empty() {
        bail!("there is no Cargo here");
    }
    let about = here(&[])?;
    // The rest is not needed yet.
    let is_first = |file: &&Input| file.path.strip_prefix("w/").is_some_and(|path| FIRST.contains(&path));
    let files: Vec<_> = tree.iter().filter(is_first).cloned().collect();

    let look = |name: &str, host: &Host| -> Result<Machine> {
        if ours.native {
            bail!("`target-cpu=native` is another thing on each machine");
        }
        let their = there(&options.ssh, host, &[])?;
        if !their.lacks.is_empty() {
            bail!("it has no {}", their.lacks.join(", "));
        }
        let (from, to, says) = match need {
            Need::Run | Need::Crates => (&about, &their, "what is made here does not run there"),
            Need::Build => (&their, &about, "what is made there does not run here"),
        };
        match fit(from, to) {
            Fit::Yes => {}
            Fit::Perhaps(_) if options.perhaps => {}
            // The words of `check` are for what is made there.
            Fit::Perhaps(_) if need != Need::Build => {
                bail!(
                    "what is made here may not run there, because the system there is older or of another kind: \
                       --perhaps tries it"
                )
            }
            Fit::Perhaps(why) => bail!("what is made there may not run here: {why}. --perhaps tries it"),
            Fit::No(_) => bail!("{says}: there it is {} on {}", their.system, their.machine),
        }
        let work = Work { script, args: vec!["w".to_owned()], env: variables(options, host)?, files: files.clone() };
        let ran = work.there(&options.ssh, host, stage, PATIENCE)?;
        if ran.code != 0 || ran.late {
            bail!("it cannot say which tools it has");
        }
        let theirs = read(&ran.text("info")?);
        let short = |text: &str| text.split(';').next().unwrap_or_default().to_owned();
        if need == Need::Crates {
            if theirs.rustc.is_empty() || theirs.sysroot.is_empty() {
                bail!("it has no rustc where `path` and `env` of hosts.toml say: CARGO_HOME, RUSTUP_HOME");
            }
            if theirs.rustc != ours.rustc {
                bail!("its compiler is another one: {}, and here {}", short(&theirs.rustc), short(&ours.rustc));
            }
            // The compiler looks into it for some messages, and then the same library gets another hash.
            if theirs.source != ours.source {
                let who = if ours.source { "there" } else { "here" };
                bail!(
                    "only one of the two has the source of the standard library: `rustup component add rust-src` {who}"
                );
            }
        }
        if need == Need::Build {
            if theirs.rustc.is_empty() || theirs.cargo.is_empty() {
                bail!("it has no Cargo where `path` and `env` of hosts.toml say: CARGO_HOME, RUSTUP_HOME");
            }
            if (&theirs.rustc, &theirs.cargo) != (&ours.rustc, &ours.cargo) {
                bail!("its toolchain is another one: {}, and here {}", short(&theirs.rustc), short(&ours.rustc));
            }
            let other = other_flags(&host.env, &flags());
            if !other.is_empty() {
                bail!("its flags are others: {} in hosts.toml", other.join(", "));
            }
            if theirs.config != ours.config || theirs.native {
                bail!("its flags are others: the `config.toml` of Cargo there says something else of builds");
            }
        }
        Ok(Machine {
            name: name.to_owned(),
            host: Some(host.clone()),
            nextest: theirs.nextest,
            cores: their.cores.unwrap_or(1),
            compiler: format!("{}/bin/rustc", theirs.sysroot),
            std: format!("--remap-path-prefix={}/{STD}={}/{STD}", theirs.sysroot, ours.sysroot),
        })
    };
    let look = &look;
    let found: Vec<_> = std::thread::scope(|scope| {
        let threads: Vec<_> = options.hosts.iter().map(|(name, host)| scope.spawn(move || look(name, host))).collect();
        threads
            .into_iter()
            .map(|thread| thread.join().unwrap_or_else(|_| bail!("this program has a mistake")))
            .collect()
    });

    let (mut machines, mut refused) = (Vec::new(), BTreeMap::new());
    for ((name, host), found) in options.hosts.iter().zip(found) {
        match found {
            Ok(machine) => machines.push(machine),
            // Reports travel, and call a machine by its name.
            Err(why) => drop(refused.insert(name.clone(), format!("{why:#}").replace(&host.address, name))),
        }
    }
    if options.here {
        machines.insert(0, Machine { name: "here".to_owned(), nextest: ours.nextest, ..Default::default() });
    }
    if machines.is_empty() {
        let why: Vec<_> = refused.iter().map(|(name, why)| format!("{name}: {why}")).collect();
        bail!("no machine can take part: {}", why.join("; "));
    }
    Ok((machines, refused))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_of_others_are_seen() {
        let map = |all: &[(&str, &str)]| -> BTreeMap<String, String> {
            all.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
        };
        let theirs = map(&[("RUSTFLAGS", "-g"), ("CARGO_HOME", "/x"), ("CARGO_PROFILE_DEV_DEBUG", "0")]);
        assert_eq!(other_flags(&theirs, &map(&[])), ["CARGO_PROFILE_DEV_DEBUG", "RUSTFLAGS"]);
        assert_eq!(other_flags(&theirs, &map(&[("RUSTFLAGS", "-g")])), ["CARGO_PROFILE_DEV_DEBUG"]);
        assert!(is_flag("CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS") && !is_flag("CARGO_TARGET_DIR"));
    }

    /// What the script says of a folder with these settings.
    fn info(home: &str, folder: &str) -> Tools {
        let place = tempfile::tempdir().unwrap();
        let (cargo, work) = (place.path().join("cargo"), place.path().join("up/work"));
        std::fs::create_dir_all(&cargo).unwrap();
        std::fs::create_dir_all(work.join(".cargo")).unwrap();
        std::fs::write(cargo.join("config.toml"), home).unwrap();
        std::fs::write(work.join(".cargo/config.toml"), folder).unwrap();
        let env = [("CARGO_HOME", cargo.to_str().unwrap()), ("RUSTFLAGS", ""), ("CARGO_ENCODED_RUSTFLAGS", "")];
        let env = env.map(|(name, value)| (name.to_owned(), value.to_owned())).into();
        let args = vec![work.to_str().unwrap().to_owned()];
        let ran = Work { script: include_str!("info.sh"), args, env, files: vec![] }.here(PATIENCE).unwrap();
        assert_eq!(ran.code, 0, "{}", ran.last_words());
        read(&ran.text("info").unwrap())
    }

    #[test]
    fn only_settings_that_change_a_program_count() {
        let nothing = info("", "");
        assert_eq!(nothing.config.len(), 64);
        assert!(!nothing.native && !nothing.rustc.is_empty());
        assert!(Path::new(&nothing.sysroot).join("bin/rustc").exists(), "{nothing:?}");
        assert_eq!(Path::new(&nothing.sysroot).join(STD).join("library/std").exists(), nothing.source);
        let other =
            "[registries.x]\ntoken = \"secret\"\n# a word\n[build]\njobs = 3\ntarget-dir = \"/t\"\n[net]\nretry = 1\n";
        assert_eq!(info(other, "").config, nothing.config);
        for change in [
            "[build]\nrustflags = [\"-g\"]\n",
            "build.rustflags = [\"-g\"]\n",
            "[target.x86_64-unknown-linux-gnu]\nlinker = \"clang\"\n",
            "[profile.dev]\nopt-level = 1\n",
        ] {
            assert_ne!(info(change, "").config, nothing.config, "{change}");
            // Wherever it is said.
            assert_eq!(info(change, "").config, info("", change).config);
        }
        assert!(info("[build]\nrustflags = [\"-Ctarget-cpu=native\"]\n", "").native);
    }
}
