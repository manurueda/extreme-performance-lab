//! What another machine is, what it has, and whether what it makes is good here.

use crate::hosts::Host;
use crate::ssh::{Ssh, Talk, quote, talk_here};
use anyhow::{Result, bail};
use serde::Serialize;
use std::collections::BTreeMap;
use std::time::Duration;

/// How long the programs of a machine have to say their versions.
const PATIENCE: Duration = Duration::from_secs(60);

/// What a machine is. What it does not say is not there.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct About {
    /// `Darwin` or `Linux`.
    pub system: String,
    /// `arm64` or `x86_64`, the same word on every system.
    pub machine: String,
    /// Its version, as it calls it.
    pub version: Option<String>,
    /// Its C library, such as `glibc 2.39`.
    pub libc: Option<String>,
    /// How many processors.
    pub cores: Option<u32>,
    /// How much room there is where we work.
    pub free_bytes: Option<u64>,
    /// Programs that we need and it does not have.
    pub lacks: Vec<String>,
    /// The tools that somebody asked for, with what each says of its version. Nothing if it is not there.
    pub tools: BTreeMap<String, Option<String>>,
}

/// Whether a program that is made there runs here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    /// It does.
    Yes,
    /// It depends, and on this.
    Perhaps(String),
    /// It does not, and this is why.
    No(String),
}

/// Asks another machine.
pub fn there(ssh: &Ssh, host: &Host, tools: &[String]) -> Result<About> {
    let path = host.path.join(":");
    let first = if path.is_empty() { String::new() } else { format!("PATH={}:$PATH\nexport PATH\n", quote(&path)) };
    read(ssh.talk(host, &script(&first, &host.folder, tools), false)?)
}

/// Asks this one the same.
pub fn here(tools: &[String]) -> Result<About> {
    read(talk_here(&script("", "", tools))?)
}

fn script(first: &str, folder: &str, tools: &[String]) -> String {
    let tools: String = tools.iter().map(|name| format!("tool {}\n", quote(name))).collect();
    format!("{first}BASE={}\ntools() {{\n:\n{tools}}}\n{}", quote(folder), include_str!("check.sh"))
}

fn read(mut talk: Talk) -> Result<About> {
    talk.wait_at_most(PATIENCE);
    let mut about = About::default();
    let some = |text: &str| Some(text.trim().to_owned()).filter(|text| !text.is_empty());
    // It never says this many things.
    for _ in 0..10_000 {
        let line = talk.hear(&mut std::io::sink())?;
        let (name, value) = line.split_once(' ').unwrap_or((&line, ""));
        match name {
            "end" => {
                talk.goodbye()?;
                return Ok(about);
            }
            "system" => about.system = value.to_owned(),
            "machine" => {
                about.machine = match value {
                    "aarch64" => "arm64",
                    "amd64" => "x86_64",
                    other => other,
                }
                .to_owned();
            }
            "version" => about.version = some(value),
            "libc" => about.libc = some(value),
            "cores" => about.cores = value.trim().parse().ok(),
            // awk can write a large number with a point.
            "free" => about.free_bytes = value.trim().parse::<f64>().ok().map(|bytes| bytes as u64),
            "lacks" => about.lacks.push(value.to_owned()),
            "tool" => {
                let (tool, says) = value.split_once(' ').unwrap_or((value, ""));
                about.tools.insert(tool.to_owned(), Some(lab_core::private::scrub(says.trim())));
            }
            "no-tool" => drop(about.tools.insert(value.to_owned(), None)),
            _ => {}
        }
    }
    bail!("the other machine does not stop talking")
}

/// The numbers of a version, to compare them: `glibc 2.39` is `[2, 39]`.
fn numbers(text: &str) -> Vec<u32> {
    let first = text.split_whitespace().find(|word| word.starts_with(|one: char| one.is_ascii_digit()));
    first.map(|word| word.split('.').map_while(|part| part.parse().ok()).collect()).unwrap_or_default()
}

/// Whether a program that is made on `there` runs on `here`. What does not depend on the machine is always good.
pub fn fit(there: &About, here: &About) -> Fit {
    if there.system != here.system {
        return Fit::No(format!("it is made for {}, and this is {}", there.system, here.system));
    }
    if there.machine != here.machine {
        if (here.system.as_str(), there.machine.as_str(), here.machine.as_str()) == ("Darwin", "x86_64", "arm64") {
            return Fit::Perhaps("it is made for x86_64, and only runs here with Rosetta".to_owned());
        }
        return Fit::No(format!("it is made for {}, and this is {}", there.machine, here.machine));
    }
    let (what, one, other) = match here.system.as_str() {
        "Darwin" => ("macOS", &there.version, &here.version),
        "Linux" => ("the C library", &there.libc, &here.libc),
        _ => return Fit::Perhaps(format!("nobody has tried it on {}", here.system)),
    };
    let (Some(one), Some(other)) = (one, other) else {
        return Fit::Perhaps(format!("one of them does not say which version of {what} it has"));
    };
    if numbers(one) > numbers(other) {
        let how = if here.system == "Darwin" { "set MACOSX_DEPLOYMENT_TARGET there" } else { "link it statically" };
        return Fit::Perhaps(format!("{what} there is newer ({one}) than here ({other}): {how}"));
    }
    Fit::Yes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn about(system: &str, machine: &str, version: &str) -> About {
        let version = Some(version.to_owned());
        let libc = version.clone().filter(|_| system == "Linux");
        About { system: system.into(), machine: machine.into(), version, libc, ..Default::default() }
    }

    #[test]
    fn what_is_made_there_is_not_always_good_here() {
        let mac = about("Darwin", "arm64", "27.0");
        assert_eq!(fit(&about("Darwin", "arm64", "26.7"), &mac), Fit::Yes);
        assert_eq!(fit(&mac, &mac), Fit::Yes);
        assert!(matches!(fit(&about("Darwin", "arm64", "27.0.1"), &mac), Fit::Perhaps(_)));
        assert!(matches!(fit(&about("Darwin", "x86_64", "26.0"), &mac), Fit::Perhaps(_)));
        assert!(matches!(fit(&about("Linux", "arm64", "glibc 2.39"), &mac), Fit::No(_)));
        let linux = about("Linux", "x86_64", "glibc 2.39");
        assert_eq!(fit(&about("Linux", "x86_64", "glibc 2.9"), &linux), Fit::Yes);
        assert!(matches!(fit(&about("Linux", "x86_64", "glibc 2.41"), &linux), Fit::Perhaps(_)));
        assert!(matches!(fit(&about("Linux", "arm64", "glibc 2.39"), &linux), Fit::No(_)));
        assert!(matches!(fit(&About { libc: None, ..linux.clone() }, &linux), Fit::Perhaps(_)));
    }

    #[test]
    fn this_machine_answers_too() {
        let about = here(&["sh".into(), "no-such-tool".into(), "it's; echo".into()]).unwrap();
        assert!(["Darwin", "Linux"].contains(&about.system.as_str()), "{about:?}");
        assert!(about.cores.is_some_and(|cores| cores > 0) && about.version.is_some(), "{about:?}");
        assert!(about.free_bytes.is_some_and(|bytes| bytes > 0) && about.lacks.is_empty(), "{about:?}");
        assert_eq!(about.tools["no-such-tool"], None);
        assert_eq!(about.tools["it's; echo"], None);
        assert!(about.tools["sh"].is_some());
        assert_eq!(fit(&about, &about), Fit::Yes);
    }
}
