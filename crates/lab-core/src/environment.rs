//! Where something ran.
//!
//! Two runs can be compared when everything here is the same, except what the experiment changes on purpose. So each run
//! takes this with it, and whoever compares looks for differences instead of trusting that there are none.

use crate::event::{Pressure, Thermal};
use crate::id::HostId;
use crate::private::Sealer;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// Where something ran. What nobody found out is not there.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Environment {
    /// The version of the lab.
    pub lab: String,
    /// The computer. A fingerprint, that does not say whose it is.
    pub host: Option<HostId>,
    /// The system and its version, such as `macOS 27.0 (26A428)`.
    pub os: Option<String>,
    /// `aarch64` or `x86_64`.
    pub arch: Option<String>,
    /// The processor, as it calls itself.
    pub cpu: Option<String>,
    /// How many performance cores it has, or how many cores if they are all the same.
    pub performance_cores: Option<u32>,
    /// How many efficiency cores it has.
    pub efficiency_cores: Option<u32>,
    /// How much memory it has.
    pub memory_bytes: Option<u64>,
    /// `ac` or `battery`.
    pub power: Option<String>,
    /// The energy mode: `automatic`, `low` or `high`.
    pub power_mode: Option<String>,
    /// How hot it was at the beginning.
    pub thermal: Option<Thermal>,
    /// How short of memory it was at the beginning.
    pub memory_pressure: Option<Pressure>,
    /// How many programs wanted a processor at the beginning.
    pub load_1m: Option<f64>,
    /// Where it is, as its owner calls it: `Madrid`, `NYC`. It says nothing about where the model runs.
    pub site: Option<String>,
    /// What it reaches the network through: `wifi`, `ethernet`, `vpn`.
    pub network: Option<String>,
    /// Who gives that connection, as `lab.toml` calls them. A label of the owner, that nobody has checked.
    pub isp: Option<String>,
    /// Claude Code, if it took part.
    pub claude: Option<ClaudeSetup>,
    /// The program that was measured, if it was not Claude Code: its name and a fingerprint of its content. One that
    /// somebody builds again says the same version, and is another one.
    pub program: Option<String>,
    /// Which version of each tool took part, such as `rustc` or `git`.
    pub tools: BTreeMap<String, String>,
}

/// Claude Code, as it was set up for a run.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClaudeSetup {
    /// Its version.
    pub version: Option<String>,
    /// The model that was asked for, by its whole name.
    pub model: Option<String>,
    /// The effort that was asked for.
    pub effort: Option<String>,
    /// `headless`, `text`, `json`, `interactive` or `sdk`.
    pub mode: Option<String>,
    /// The mode of its permissions.
    pub permission_mode: Option<String>,
    /// The fingerprint of everything else that sets it up: settings, instructions, servers, hooks.
    pub configuration: Option<String>,
    /// Which folder it took for the one of the user. Nothing if nobody knows, as in records from before this was written.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub user_folder: Option<UserFolder>,
    /// The plugins that somebody gave to the session, by their names, and a fingerprint of what each one has. Never where
    /// they were.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub plugins: BTreeMap<String, String>,
    /// The terminal or the multiplexer that showed it. Nothing: none, or ours, that draws nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terminal: Option<TerminalSetup>,
}

/// The folder where Claude Code looks for what is of the user, which is `~/.claude` if nobody says another one.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UserFolder {
    /// One that was made for the run, with nothing of anybody.
    Made,
    /// One that was there: the fingerprint of its real path, with the key of the lab.
    There(String),
}

impl UserFolder {
    /// The one at this path. Nothing if it is not there.
    pub fn at(path: &Path, sealer: &Sealer) -> Option<Self> {
        let real = std::fs::canonicalize(path).ok()?;
        Some(Self::There(sealer.fingerprint(real.as_os_str().as_bytes())))
    }
}

/// A terminal or a multiplexer that somebody else made.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TerminalSetup {
    /// Which one, as in [`Terminal::name`](crate::experiment::Terminal::name).
    pub name: String,
    /// Its version, if it says it.
    pub version: Option<String>,
}

/// Something that is not the same in two environments.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Difference {
    /// What it is, such as `claude.version` or `tools.rustc`.
    pub what: String,
    /// What the first one says.
    pub one: String,
    /// What the other one says.
    pub other: String,
}

/// What changes by itself from one run to the next. It is written down, and it does not forbid to compare. Nor does the
/// folder of the user: what is in it counts, and `claude.configuration` says that.
const STATE: [&str; 5] = ["thermal", "memory_pressure", "load_1m", "power", "claude.user_folder"];

impl Environment {
    /// What is not the same, apart from the names in `allowed` and from the state of the machine, which changes by
    /// itself. A name allows what is inside of it too: `tools` allows `tools.rustc`.
    pub fn differences(&self, other: &Self, allowed: &[&str]) -> Vec<Difference> {
        let (one, two) = (flat(self), flat(other));
        let covers = |name: &str, what: &str| {
            what.strip_prefix(name).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        };
        let is_allowed = |what: &str| allowed.iter().chain(&STATE).any(|name| covers(name, what));
        let names: std::collections::BTreeSet<_> = one.keys().chain(two.keys()).collect();
        let say = |value: Option<&String>| value.cloned().unwrap_or_else(|| "unknown".to_owned());
        names
            .into_iter()
            .filter(|what| one.get(*what) != two.get(*what) && !is_allowed(what))
            .map(|what| Difference { what: what.clone(), one: say(one.get(what)), other: say(two.get(what)) })
            .collect()
    }
}

/// Everything that is known, by its name with points.
fn flat(environment: &Environment) -> BTreeMap<String, String> {
    fn walk(name: String, value: serde_json::Value, all: &mut BTreeMap<String, String>) {
        match value {
            serde_json::Value::Null => {}
            serde_json::Value::Object(fields) => {
                for (field, value) in fields {
                    walk(if name.is_empty() { field } else { format!("{name}.{field}") }, value, all);
                }
            }
            serde_json::Value::String(text) => {
                all.insert(name, text);
            }
            other => {
                all.insert(name, other.to_string());
            }
        }
    }
    let mut all = BTreeMap::new();
    walk(String::new(), serde_json::to_value(environment).unwrap_or_default(), &mut all);
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_nobody_allowed_is_a_difference() {
        let one = Environment {
            os: Some("macOS 27.0".into()),
            load_1m: Some(1.0),
            claude: Some(ClaudeSetup {
                version: Some("2.1.358".into()),
                effort: Some("high".into()),
                ..Default::default()
            }),
            tools: [("rustc".to_owned(), "1.100.1".to_owned())].into(),
            ..Default::default()
        };
        let mut two = one.clone();
        two.load_1m = Some(60.0);
        assert_eq!(one.differences(&two, &[]), []);
        two.claude.as_mut().unwrap().version = Some("2.1.359".into());
        two.tools.clear();
        let found = one.differences(&two, &[]);
        assert_eq!(found.iter().map(|one| one.what.as_str()).collect::<Vec<_>>(), ["claude.version", "tools.rustc"]);
        assert_eq!(found[1].other, "unknown");
        assert_eq!(one.differences(&two, &["claude.version", "tools"]), []);
        assert_eq!(one.differences(&two, &["claude.v", "too"]).len(), 2);
    }

    #[test]
    fn a_folder_of_the_user_is_known_by_its_real_path_and_does_not_say_it() {
        let place = tempfile::tempdir().unwrap();
        let (sealer, folder, link) = (Sealer::new([1; 32]), place.path().join("ada"), place.path().join("link"));
        std::fs::create_dir(&folder).unwrap();
        std::os::unix::fs::symlink(&folder, &link).unwrap();
        let one = UserFolder::at(&folder, &sealer).unwrap();
        assert_eq!(UserFolder::at(&link, &sealer), Some(one.clone()));
        assert_ne!(UserFolder::at(place.path(), &sealer), Some(one.clone()));
        assert_eq!(UserFolder::at(&place.path().join("nothing"), &sealer), None);
        assert!(!serde_json::to_string(&one).unwrap().contains("ada"));
        // Runs from before it was written down can be compared with those of now.
        let of = |user_folder| Environment {
            claude: Some(ClaudeSetup { user_folder, ..Default::default() }),
            ..Default::default()
        };
        assert_eq!(of(None).differences(&of(Some(one)), &[]), []);
        assert_eq!(of(None).differences(&of(Some(UserFolder::Made)), &[]), []);
    }

    #[test]
    fn another_provider_of_the_connection_is_another_environment() {
        let of = |isp: &str| Environment { network: Some("wifi".into()), isp: Some(isp.into()), ..Default::default() };
        let found = of("one").differences(&of("two"), &["network"]);
        assert_eq!((found.len(), found[0].what.as_str()), (1, "isp"));
        assert_eq!(of("one").differences(&of("two"), &["isp"]), []);
        // What was written before anybody could say it is still read.
        assert_eq!(serde_json::from_str::<Environment>(r#"{"network":"wifi"}"#).unwrap().isp, None);
    }
}
