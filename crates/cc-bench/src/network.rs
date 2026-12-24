//! How the network was just before a run and just after it: a few TCP handshakes with the address of the provider, that
//! `cc-net` makes. No TLS, no HTTP, no credential, and outside of the time that is measured.
//!
//! A slow evening of the network and a slow change of ours look the same in the time of a run. With this in the record
//! somebody can tell them apart. It is what there was around the run and not during it, so it is an estimate, and if
//! nobody can know it, the record says why.

use crate::record::Found;
use cc_net::arm::Place;
use cc_net::near::{self, Near};
use cc_net::target::Target;
use lab_core::Observed;
use lab_core::experiment::{Arm, Claude};
use serde_json::Value;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;
use tokio::runtime::Runtime;

/// Who answers if nobody says another address.
const PROVIDER: &str = "https://api.anthropic.com";
/// The variable with another address.
const BASE_URL: &str = "ANTHROPIC_BASE_URL";
/// How many handshakes there are on each side of a run.
const TRIES: u32 = 8;
/// And how long all of them may take.
const LIMIT: Duration = Duration::from_secs(2);
/// No file of settings is larger.
const LARGEST: u64 = 4 << 20;
/// Why there is no distance to our own provider.
const OURS: &str = "our own provider answers, on this computer, so there is no network in between";
/// Another cloud answers with one of these, and Claude Code works out by itself where that is.
const CLOUDS: [(&str, &str); 5] = [
    ("CLAUDE_CODE_USE_BEDROCK", "Amazon Bedrock"),
    ("CLAUDE_CODE_USE_VERTEX", "Google Vertex"),
    ("CLAUDE_CODE_USE_FOUNDRY", "Microsoft Foundry"),
    ("CLAUDE_CODE_USE_MANTLE", "Amazon Bedrock"),
    ("CLAUDE_CODE_USE_ANTHROPIC_AWS", "Amazon Web Services"),
];
/// With one of these a proxy opens the connection, and what is behind it cannot be seen from here.
const PROXIES: [&str; 6] = ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"];

/// The way to the provider of one run.
#[derive(Debug)]
pub struct Road {
    /// Who it is, and what to call it. If not, why nobody knows how far it is.
    to: Result<(Target, String), String>,
    place: Option<Place>,
    seen: Near,
}

impl Road {
    /// Of a run that is set up like this, in this folder. What it says does not leave this computer.
    pub fn of(claude: &Claude, arm: &Arm, work: &Path) -> Self {
        if claude.simulate.is_some() {
            return Self::unknown(OURS);
        }
        let mut settings = Vec::new();
        for name in [".claude/settings.json", ".claude/settings.local.json"] {
            // What a task or an experiment brings. What the user has in their own folder is theirs, and nobody opens it.
            let text = crate::files::read_inside(work, Path::new(name), LARGEST);
            settings.extend(text.and_then(|text| serde_json::from_slice::<Value>(&text).ok()));
        }
        settings.extend(claude.settings.clone());
        Self { to: provider(&arm.env, &settings, |name| std::env::var_os(name)), place: None, seen: Near::default() }
    }

    fn unknown(why: &str) -> Self {
        Self { to: Err(why.to_owned()), place: None, seen: Near::default() }
    }

    /// Goes there and back a few times. Once just before the run, and once just after it.
    pub fn look(&mut self, runtime: &Runtime) {
        let Ok((target, _)) = &self.to else { return };
        let place = match self.place.take() {
            Some(place) => Ok(place),
            None => runtime.block_on(near::find(target, LIMIT)),
        };
        let near = match place {
            Ok(place) => {
                let near = runtime.block_on(near::look(&place, TRIES, LIMIT));
                self.place = Some(place);
                near
            }
            Err(why) => Near { lost: TRIES, why: Some(why), ..Near::default() },
        };
        self.seen.trips.extend(near.trips);
        self.seen.lost += near.lost;
        self.seen.why = near.why.or(self.seen.why.take());
    }

    /// What goes into the record.
    pub fn metrics(&self) -> [(String, Observed<f64>); 2] {
        let trips = &self.seen.trips;
        let say = |value: Option<f64>, what: &str| match (&self.to, value) {
            (Err(why), _) => Observed::unknown(why.clone()),
            (Ok((_, name)), Some(value)) => {
                let lost = match self.seen.lost {
                    0 => String::new(),
                    lost => format!(", without {lost} that got no answer"),
                };
                let how = format!(
                    "{what} {} TCP handshakes with {name}, just before the run and just after it{lost}. A file of \
                     settings that the experiment does not bring could say another address, and nobody opened one",
                    trips.len()
                );
                Observed::estimated(value, how)
            }
            (Ok((_, name)), None) => {
                let why = self.seen.why.as_ref().map_or("there was no time", |why| why.0.as_str());
                Observed::unknown(format!("{name} did not answer enough TCP handshakes: {why}"))
            }
        };
        [
            ("rtt_ms".to_owned(), say(cc_net::units::median(trips), "the middle one of")),
            (
                "jitter_ms".to_owned(),
                say(cc_net::path::jitter(trips), "how much each one differs from the one before, of"),
            ),
        ]
    }
}

/// Does it, and if these words start Claude Code with the real provider, looks at the network just before and just after.
/// `ours` is whether our own provider answers.
pub(crate) fn around<T>(
    words: &[String],
    arm: &Arm,
    ours: bool,
    work: &Path,
    found: &mut Found,
    does: impl FnOnce(&mut Found) -> T,
) -> T {
    if !crate::spends::starts_claude(words) {
        return does(found);
    }
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build();
    let (mut road, runtime) = match runtime {
        _ if ours => (Road::unknown(OURS), None),
        Ok(runtime) => (Road::of(&Claude::default(), arm, work), Some(runtime)),
        Err(problem) => (Road::unknown(&format!("nobody could look: {problem}")), None),
    };
    runtime.iter().for_each(|runtime| road.look(runtime));
    let done = does(found);
    runtime.iter().for_each(|runtime| road.look(runtime));
    found.metrics.extend(road.metrics());
    done
}

/// Which address Claude Code asks, by the variables of its arm, the settings that we can see, and the variables that
/// there are here. An address that somebody wrote is not in what this says: its name can be private.
fn provider(
    arm: &BTreeMap<String, String>,
    settings: &[Value],
    here: impl Fn(&str) -> Option<OsString>,
) -> Result<(Target, String), String> {
    let said = |name: &str| -> Result<Option<String>, String> {
        let from_settings = settings.iter().filter_map(|one| {
            let value = one.get("env")?.get(name)?;
            Some(value.as_str().map_or_else(|| value.to_string(), str::to_owned))
        });
        let mut all: Vec<String> = arm.get(name).cloned().into_iter().chain(from_settings).collect();
        all.dedup();
        match all.len() {
            0 => Ok(here(name).map(|value| value.to_string_lossy().into_owned())),
            1 => Ok(all.pop()),
            _ => Err(format!("the experiment says two different things in {name}")),
        }
    };
    let is_on = |value: &str| !["", "0", "false"].contains(&value.trim().to_lowercase().as_str());
    for (name, who) in CLOUDS {
        if said(name)?.is_some_and(|value| is_on(&value)) {
            return Err(format!("{name} is on, so {who} answers, at an address that Claude Code works out by itself"));
        }
    }
    for name in PROXIES {
        if said(name)?.is_some_and(|value| !value.trim().is_empty()) {
            return Err(format!("{name} says that a proxy stands in between, and what is behind it cannot be seen"));
        }
    }
    match said(BASE_URL)?.filter(|url| !url.trim().is_empty()) {
        None => Ok((PROVIDER.parse()?, "api.anthropic.com".to_owned())),
        Some(url) => {
            let target: Target = url
                .trim()
                .parse()
                .map_err(|_| format!("what {BASE_URL} says is not an address that can be measured"))?;
            let is_here = target.host == "localhost" || target.literal().is_some_and(|ip| ip.is_loopback());
            let here = if is_here { ", which is on this computer," } else { "" };
            Ok((target, format!("the address in {BASE_URL}{here}")))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn env(all: &[(&str, &str)]) -> BTreeMap<String, String> {
        all.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect()
    }

    fn nothing(_: &str) -> Option<OsString> {
        None
    }

    #[test]
    fn the_address_is_the_one_that_claude_code_asks() {
        let (target, name) = provider(&env(&[]), &[], nothing).unwrap();
        assert_eq!((target.to_string().as_str(), name.as_str()), ("api.anthropic.com:443", "api.anthropic.com"));
        let own = env(&[(BASE_URL, "https://gateway.example:8443/v1")]);
        let (target, name) = provider(&own, &[], |_| Some("".into())).unwrap();
        assert_eq!(target.to_string(), "gateway.example:8443");
        // The name of a computer of somebody stays with them.
        assert!(name.contains(BASE_URL) && !name.contains("gateway"), "{name}");
        // What there is here counts if the experiment says nothing.
        let here = |name: &str| (name == BASE_URL).then(|| OsString::from("http://127.0.0.1:9"));
        let (target, name) = provider(&env(&[]), &[json!({ "fastMode": false })], here).unwrap();
        assert!(target.port == 9 && name.contains("on this computer"), "{name}");
        let settings = [json!({ "env": { BASE_URL: "https://other.example" } })];
        assert_eq!(provider(&env(&[]), &settings, here).unwrap().0.host, "other.example");
        assert!(provider(&own, &settings, here).unwrap_err().contains("two different"));
    }

    #[test]
    fn what_nobody_can_know_has_its_reason_and_no_secret() {
        for (name, value, why) in [
            ("CLAUDE_CODE_USE_BEDROCK", "1", "Amazon Bedrock answers"),
            ("CLAUDE_CODE_USE_VERTEX", "true", "Google Vertex answers"),
            ("HTTPS_PROXY", "http://me:hunter2@proxy.example:3128", "a proxy stands in between"),
            (BASE_URL, "https://me:hunter2@gateway.example", "not an address"),
            (BASE_URL, "://", "not an address"),
        ] {
            let said = provider(&env(&[(name, value)]), &[], nothing).unwrap_err();
            assert!(said.contains(why) && !said.contains("hunter2") && !said.contains("example"), "{said}");
        }
        // Off is off.
        for off in ["0", "", "false"] {
            assert!(provider(&env(&[("CLAUDE_CODE_USE_BEDROCK", off)]), &[], nothing).is_ok());
        }
    }

    #[test]
    fn there_are_numbers_only_if_somebody_answers() {
        let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(1).enable_all().build().unwrap();
        let road = |url: &str| Road {
            to: provider(&env(&[(BASE_URL, url)]), &[], nothing),
            place: None,
            seen: Near::default(),
        };
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let mut good = road(&format!("http://{}", listener.local_addr().unwrap()));
        good.look(&runtime);
        good.look(&runtime);
        for (name, value) in good.metrics() {
            let Observed::Estimated { value, method } = value else { panic!("{name} is {value:?}") };
            assert!(value >= 0.0 && method.contains("16 TCP handshakes"), "{name}: {method}");
        }
        assert_eq!(good.metrics()[0].1.value(), cc_net::units::median(&good.seen.trips).as_ref());

        // No system lets anybody connect to all computers at once, so nothing leaves this one.
        let mut nobody = road("https://255.255.255.255");
        nobody.look(&runtime);
        for (name, value) in nobody.metrics() {
            assert!(matches!(&value, Observed::Unknown(why) if why.contains("did not answer")), "{name}: {value:?}");
        }
        let mut ours = Road::unknown("ours");
        ours.look(&runtime);
        assert_eq!(ours.metrics()[0].1, Observed::unknown("ours"));
    }
}
