//! The other machines, as `hosts.toml` in the lab says.

use anyhow::{Context, Result, bail};
use lab_core::lab::Lab;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Every machine, by the name that its owner gives it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hosts {
    /// `[host.NAME]`.
    #[serde(default, rename = "host")]
    pub hosts: BTreeMap<String, Host>,
}

/// Another machine. What is not here, ssh takes from its own configuration.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Host {
    /// Its address, or its name in the configuration of ssh.
    pub address: String,
    /// The user there.
    pub user: Option<String>,
    /// The port.
    pub port: Option<u16>,
    /// The file with the private key. Only ssh reads it.
    pub identity: Option<PathBuf>,
    /// The file with the keys of the machines that we know. By default, that of ssh.
    pub known_hosts: Option<PathBuf>,
    /// Where to work there. By default `~/.cache/cc-remote`.
    #[serde(default)]
    pub folder: String,
    /// Folders with programs there, before those of the system.
    #[serde(default)]
    pub path: Vec<String>,
    /// Variables for every command there, such as `CARGO_HOME`.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
}

impl Hosts {
    /// Reads `hosts.toml` of the lab. Paths of files in it are from there.
    pub fn read(lab: &Lab) -> Result<Self> {
        let path = lab.root().join("hosts.toml");
        if !path.exists() {
            bail!("there is no {}: it says which machines there are, `[host.NAME]` with an `address`", path.display());
        }
        let mut all: Self = lab_core::read_toml(&path)?;
        for (name, host) in &mut all.hosts {
            host.look().with_context(|| format!("{}: host.{name}", path.display()))?;
            for file in [&mut host.identity, &mut host.known_hosts].into_iter().flatten() {
                *file = whole(file, lab.root());
            }
        }
        Ok(all)
    }

    /// One of them.
    pub fn get(&self, name: &str) -> Result<&Host> {
        self.hosts.get(name).with_context(|| {
            let known: Vec<_> = self.hosts.keys().map(String::as_str).collect();
            format!("hosts.toml has no `{name}`, only: {}", known.join(", "))
        })
    }
}

impl Host {
    /// Whether what it says can be used.
    fn look(&self) -> Result<()> {
        let odd = |text: &str| text.is_empty() || text.starts_with('-') || text.contains(char::is_whitespace);
        if odd(&self.address) || self.user.as_deref().is_some_and(odd) {
            bail!("`address` and `user` are words, and do not begin with -");
        }
        if !self.folder.is_empty() && !self.folder.starts_with('/') && !self.folder.starts_with("~/") {
            bail!("`folder` begins with / or with ~/");
        }
        if let Some(name) = self.env.keys().find(|name| !is_variable(name)) {
            bail!("`{name}` is not the name of a variable");
        }
        if let Some(path) = self.path.iter().find(|path| !path.starts_with('/') || path.contains(':')) {
            bail!("`{path}` in `path` is not a folder from the root");
        }
        Ok(())
    }
}

/// Whether a shell takes it as the name of a variable.
pub(crate) fn is_variable(name: &str) -> bool {
    !name.starts_with(|one: char| one.is_ascii_digit())
        && !name.is_empty()
        && name.chars().all(|one| one.is_ascii_alphanumeric() || one == '_')
}

fn whole(file: &Path, from: &Path) -> PathBuf {
    match (file.strip_prefix("~"), std::env::var_os("HOME")) {
        (Ok(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => from.join(file),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Result<Hosts> {
        let folder = tempfile::tempdir()?;
        std::fs::write(folder.path().join("hosts.toml"), text)?;
        Hosts::read(&Lab::open(folder.path())?)
    }

    #[test]
    fn only_what_makes_sense() {
        let all = read("[host.mini]\naddress = \"mini.example\"\nidentity = \"keys/mini\"\n").unwrap();
        assert!(all.get("mini").unwrap().identity.as_ref().unwrap().ends_with("keys/mini"));
        assert!(all.get("mini").unwrap().identity.as_ref().unwrap().is_absolute());
        assert!(all.get("maxi").unwrap_err().to_string().contains("only: mini"));
        for wrong in [
            "address = \"-oProxyCommand=evil\"",
            "address = \"a b\"",
            "address = \"a\"\nuser = \"-l\"",
            "address = \"a\"\nfolder = \"here\"",
            "address = \"a\"\nenv = { \"A;B\" = \"1\" }",
            "address = \"a\"\npath = [\"bin\"]",
            "address = \"a\"\nadress = \"b\"",
        ] {
            assert!(read(&format!("[host.x]\n{wrong}\n")).is_err(), "{wrong}");
        }
        let folder = tempfile::tempdir().unwrap();
        assert!(Hosts::read(&Lab::open(folder.path()).unwrap()).unwrap_err().to_string().contains("[host.NAME]"));
    }
}
