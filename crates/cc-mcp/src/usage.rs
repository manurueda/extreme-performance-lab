//! How often each tool of each server was used, from the events of the lab.

use crate::load::percentile;
use anyhow::{Context, Result, bail};
use cc_index::estimated_tokens;
use lab_core::event::{Body, Event, Source};
use lab_core::run::Dataset;
use lab_core::{Observed, SessionId, Stamp, ToolCallId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

/// How often tools were used.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Usage {
    /// How many sessions there were.
    pub sessions: u64,
    /// Lines that nobody understood.
    pub broken: u64,
    /// Whether it was the real provider who thought, if the records of the runs say it.
    pub dataset: Option<Dataset>,
    /// By server and then by tool.
    pub servers: BTreeMap<String, BTreeMap<String, Uses>>,
}

/// How often one tool was used, and how that went.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Uses {
    /// How many times.
    pub times: u64,
    /// Of how many of them somebody says whether they worked.
    pub told: u64,
    /// How many of them are known to have failed.
    pub failed: u64,
    /// How large each answer was, as far as somebody says it.
    pub answer_bytes: Vec<u64>,
    /// Those of them that are known to be of a use that failed.
    pub error_bytes: Vec<u64>,
    /// How long each one took, as far as somebody saw it.
    pub took_ms: Vec<f64>,
    /// In how many of those nobody says it, and it is the time between its beginning and its end.
    pub between: u64,
}

/// One tool in the records, for whoever has to decide about its server.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ToolUse {
    /// The tool.
    pub tool: String,
    /// How many times it was used.
    pub times: u64,
    /// How many of them failed.
    pub failed: Observed<u64>,
    /// The size of its answer: half of them are not larger.
    pub answer_bytes_p50: Observed<u64>,
    /// The largest one.
    pub answer_bytes_max: Observed<u64>,
    /// The size of its answer in tokens, more or less: half of them are not larger.
    pub answer_tokens_p50: Observed<u64>,
    /// The largest one, in tokens too.
    pub answer_tokens_max: Observed<u64>,
    /// How long a use took: half of them were not slower.
    pub took_ms_p50: Observed<f64>,
    /// The same for 95 of each 100. It needs 20 of them.
    pub took_ms_p95: Observed<f64>,
}

/// What the sources say of one use. Several of them can see it.
#[derive(Default)]
struct Seen {
    which: Option<(String, String)>,
    started: Vec<(Source, Stamp)>,
    ok: Option<bool>,
    bytes: Option<u64>,
    said_ms: Option<f64>,
    between_ms: Option<f64>,
}

impl Usage {
    /// Reads files of events. What several sources saw of the same use counts once. The `run.json` next to each file says
    /// who did the thinking, and what the real provider did is never counted together with what ours did.
    pub fn read(files: &[PathBuf]) -> Result<Self> {
        let mut usage = Self::default();
        let mut sessions: HashSet<SessionId> = HashSet::new();
        for file in files {
            let Some(dataset) = dataset(file)? else { continue };
            if let Some(other) = usage.dataset.replace(dataset).filter(|other| *other != dataset) {
                bail!("{}: it is {dataset:?}, others are {other:?}, and they do not go together", file.display());
            }
        }
        let mut seen: HashMap<ToolCallId, Seen> = HashMap::new();
        // Of uses without a name, whoever saw most of them saw them all.
        let mut nameless: BTreeMap<(String, String), HashMap<Source, u64>> = BTreeMap::new();
        for file in files {
            let mut reader = lab_core::jsonl::Reader::<Event>::open(file)?;
            for event in reader.by_ref() {
                let event = event?;
                sessions.extend(event.session_id.clone());
                match event.body {
                    Body::ToolStarted { tool, mcp_server, .. } => {
                        let which = which(&tool, mcp_server.as_deref());
                        match (event.tool_call_id, which) {
                            (Some(call), which) => {
                                let seen = seen.entry(call).or_default();
                                seen.which = seen.which.take().or(which);
                                seen.started.push((event.source, event.at));
                            }
                            (None, Some(which)) => {
                                *nameless.entry(which).or_default().entry(event.source).or_default() += 1;
                            }
                            (None, None) => {}
                        }
                    }
                    Body::ToolFinished { tool, ok, output, duration_ms, .. } => {
                        let Some(call) = event.tool_call_id else { continue };
                        let seen = seen.entry(call).or_default();
                        seen.which = seen.which.take().or_else(|| which(&tool, None));
                        seen.ok = seen.ok.or(ok);
                        // One can see the answer, and another only what Claude Code put in its place.
                        seen.bytes = seen.bytes.max(output.map(|output| output.bytes));
                        seen.said_ms = seen.said_ms.or(duration_ms.filter(|ms| ms.is_finite() && *ms >= 0.0));
                        // Two sources do not see it at the same moment, so both ends have to be of the same one.
                        let began = seen.started.iter().find(|(source, _)| *source == event.source);
                        let between = began.map(|(_, at)| event.at.since(*at).as_secs_f64() * 1e3);
                        seen.between_ms = seen.between_ms.or(between);
                    }
                    _ => {}
                }
            }
            usage.broken += reader.broken();
        }
        for one in seen.into_values() {
            let Some(which) = &one.which else { continue };
            let uses = usage.of(which);
            uses.times += 1;
            uses.told += u64::from(one.ok.is_some());
            uses.failed += u64::from(one.ok == Some(false));
            uses.answer_bytes.extend(one.bytes);
            uses.error_bytes.extend(one.bytes.filter(|_| one.ok == Some(false)));
            uses.between += u64::from(one.said_ms.is_none() && one.between_ms.is_some());
            uses.took_ms.extend(one.said_ms.or(one.between_ms));
        }
        for (which, sources) in nameless {
            usage.of(&which).times += sources.values().max().copied().unwrap_or_default();
        }
        for uses in usage.servers.values_mut().flat_map(BTreeMap::values_mut) {
            uses.answer_bytes.sort_unstable();
            uses.error_bytes.sort_unstable();
            uses.took_ms.sort_by(f64::total_cmp);
        }
        usage.sessions = sessions.len() as u64;
        Ok(usage)
    }

    fn of(&mut self, (server, tool): &(String, String)) -> &mut Uses {
        self.servers.entry(server.clone()).or_default().entry(tool.clone()).or_default()
    }

    /// How often the tools of this server were used, by the name that it has in the settings.
    pub fn server(&self, name: &str) -> BTreeMap<String, Uses> {
        self.servers.get(&plain(name)).cloned().unwrap_or_default()
    }

    /// How often this tool was used.
    pub fn tool(&self, server: &str, tool: &str) -> Uses {
        self.server(server).get(&plain(tool)).cloned().unwrap_or_default()
    }

    /// How each tool of this server was used, first the `known` ones in their order, and then the others.
    pub fn each(&self, server: &str, known: &[&str]) -> Vec<(String, Uses)> {
        let mut used = self.server(server);
        let mut all: Vec<(String, Uses)> =
            known.iter().map(|tool| ((*tool).to_owned(), used.remove(&plain(tool)).unwrap_or_default())).collect();
        all.extend(used);
        all
    }

    /// Each tool of this server: those that were used, and of the `known` ones also those that were not.
    pub fn tools(&self, server: &str, known: &[&str]) -> Observed<Vec<ToolUse>> {
        if self.sessions == 0 {
            return Observed::unknown("there is no session in the records");
        }
        let mut all: Vec<ToolUse> = self.each(server, known).iter().map(|(tool, uses)| uses.summary(tool)).collect();
        all.sort_by(|a, b| b.times.cmp(&a.times).then_with(|| a.tool.cmp(&b.tool)));
        Observed::Known(all)
    }
}

impl Uses {
    /// How large the answers were that are not known to be errors, the smallest first.
    pub fn good_bytes(&self) -> Vec<u64> {
        let mut good = self.answer_bytes.clone();
        for error in &self.error_bytes {
            if let Ok(at) = good.binary_search(error) {
                good.remove(at);
            }
        }
        good
    }

    fn summary(&self, tool: &str) -> ToolUse {
        // What only some of the uses have is worked out from those.
        let of = |known: u64, what: &str| {
            let some = format!("{what} is known of {known} of its {} uses", self.times);
            (known < self.times).then_some(some)
        };
        let none = |what: &str| match self.times {
            0 => "nobody used it".to_owned(),
            _ => format!("no source says {what}"),
        };
        let failed = match (self.told, of(self.told, "how it went")) {
            (0, _) => Observed::unknown(none("how its uses went")),
            (_, Some(method)) => Observed::estimated(self.failed, method),
            (_, None) => Observed::Known(self.failed),
        };
        let bytes = |value: Option<u64>| match (value, of(self.answer_bytes.len() as u64, "the size")) {
            (None, _) => Observed::unknown(none("how large its answers were")),
            (Some(value), Some(method)) => Observed::estimated(value, method),
            (Some(value), None) => Observed::Known(value),
        };
        let took = |percent: f64| {
            let count = self.took_ms.len() as u64;
            let Some(value) = percentile(&self.took_ms, percent) else {
                let few = format!("it needs 20 uses with a time, and there are {count}");
                return Observed::unknown(if count == 0 { none("how long it took") } else { few });
            };
            let mut method: Vec<String> = of(count, "the time").into_iter().collect();
            if self.between > 0 {
                method.push(format!("for {} it is from when its beginning was seen until its end was", self.between));
            }
            if method.is_empty() { Observed::Known(value) } else { Observed::estimated(value, method.join("; ")) }
        };
        let p50 = bytes(self.answer_bytes.get(self.answer_bytes.len().saturating_sub(1) / 2).copied());
        let max = bytes(self.answer_bytes.last().copied());
        ToolUse {
            tool: tool.to_owned(),
            times: self.times,
            failed,
            answer_tokens_p50: in_tokens(&p50),
            answer_tokens_max: in_tokens(&max),
            answer_bytes_p50: p50,
            answer_bytes_max: max,
            took_ms_p50: took(50.0),
            took_ms_p95: took(95.0),
        }
    }
}

/// A size in tokens, worked out as for the schemas. Only the provider knows how many they are.
fn in_tokens(bytes: &Observed<u64>) -> Observed<u64> {
    const HOW: &str = "one for every 3.5 bytes";
    match bytes {
        Observed::Known(bytes) => Observed::estimated(estimated_tokens(*bytes), HOW),
        Observed::Estimated { value, method } => {
            Observed::estimated(estimated_tokens(*value), format!("{HOW}; {method}"))
        }
        Observed::Unknown(why) => Observed::Unknown(why.clone()),
    }
}

/// Who did the thinking in the run of this file. Nothing if it is not of a run.
fn dataset(file: &Path) -> Result<Option<Dataset>> {
    #[derive(Deserialize)]
    struct Run {
        dataset: Dataset,
    }
    let run = file.with_file_name("run.json");
    match std::fs::read(&run) {
        Ok(bytes) => {
            let run: Run = serde_json::from_slice(&bytes).with_context(|| run.display().to_string())?;
            Ok(Some(run.dataset))
        }
        Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(problem) => Err(problem).with_context(|| run.display().to_string()),
    }
}

/// Claude Code calls them `mcp__server__tool`, with a `_` for whatever is no letter, digit, `_` or `-`.
fn which(tool: &str, server: Option<&str>) -> Option<(String, String)> {
    let long = tool.strip_prefix("mcp__").and_then(|rest| match server {
        Some(server) => {
            rest.strip_prefix(&plain(server)).and_then(|rest| rest.strip_prefix("__")).map(|tool| (server, tool))
        }
        None => rest.split_once("__"),
    });
    let (server, tool) = long.or(server.map(|server| (server, tool)))?;
    Some((plain(server), plain(tool)))
}

fn plain(name: &str) -> String {
    name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::clock::{Clock, ManualClock};
    use lab_core::private::Sealed;

    #[test]
    fn each_use_counts_once() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("events.jsonl");
        let mut writer = lab_core::jsonl::Writer::open(&path).unwrap();
        let now = ManualClock::new().now();
        let mut write = |source, call: Option<&str>, body| {
            let mut event = Event::new(now, source, body);
            event.session_id = Some("s".into());
            event.tool_call_id = call.map(Into::into);
            writer.write(&event).unwrap();
        };
        let started = |tool: &str, server: Option<&str>| Body::ToolStarted {
            tool: tool.into(),
            mcp_server: server.map(Into::into),
            input: None,
        };
        let finished = |tool: &str, ok| Body::ToolFinished {
            tool: tool.into(),
            ok: Some(ok),
            duration_ms: None,
            output: Some(Sealed::size_only(10)),
            exit_code: None,
        };
        write(Source::Cli, Some("1"), started("mcp__my_docs__search", None));
        write(Source::Hook, Some("1"), started("search", Some("my docs")));
        write(Source::Hook, Some("1"), finished("mcp__my_docs__search", false));
        write(Source::Cli, Some("1"), finished("mcp__my_docs__search", false));
        write(Source::Cli, Some("2"), started("Read", None));
        write(Source::Cli, Some("3"), finished("mcp__other__a", true));
        write(Source::Hook, None, started("mcp__other__b", None));
        write(Source::Otel, None, started("mcp__other__b", None));
        write(Source::Otel, None, started("mcp__other__b", None));
        let usage = Usage::read(&[path]).unwrap();
        let search = usage.tool("my docs", "search");
        assert_eq!((search.times, search.told, search.failed, &search.answer_bytes[..]), (1, 1, 1, &[10][..]));
        assert_eq!(usage.tool("other", "a").times, 1);
        assert_eq!(usage.tool("other", "b").times, 2);
        assert_eq!((usage.sessions, usage.servers.len()), (1, 2));
        assert!(usage.server("nobody").is_empty());
    }
    /// Twenty uses of one tool, whose answers and times are known, and what is said of them.
    #[test]
    fn a_tool_has_its_sizes_and_its_times() {
        let home = tempfile::tempdir().unwrap();
        let clock = ManualClock::new();
        let path = home.path().join("a/events.jsonl");
        std::fs::create_dir(home.path().join("a")).unwrap();
        let mut writer = lab_core::jsonl::Writer::open(&path).unwrap();
        let mut write = |source, call: &str, body| {
            let mut event = Event::new(clock.now(), source, body);
            event.session_id = Some("s".into());
            event.tool_call_id = Some(call.into());
            writer.write(&event).unwrap();
        };
        let finished = |tool: &str, ok, duration_ms, bytes: Option<u64>| Body::ToolFinished {
            tool: tool.into(),
            ok,
            duration_ms,
            output: bytes.map(Sealed::size_only),
            exit_code: None,
        };
        let started = |tool: &str| Body::ToolStarted { tool: tool.into(), mcp_server: None, input: None };
        // The stream has the message that Claude Code put in place of the answer, and the telemetry how large that was.
        for (source, bytes) in [(Source::Cli, 300), (Source::Otel, 80_000)] {
            write(source, "c1", finished("mcp__docs__dump", Some(false), None, Some(bytes)));
        }
        for number in 1..=20u32 {
            let call = format!("a{number}");
            write(Source::Cli, &call, started("mcp__docs__search"));
            clock.advance(std::time::Duration::from_millis(500));
            // The first who sees the end knows neither how long it took nor how large the answer was.
            write(Source::Hook, &call, finished("mcp__docs__search", None, None, None));
            let time = Some(f64::from(number));
            write(Source::Otel, &call, finished("mcp_tool", Some(number != 3), time, Some(u64::from(number) * 100)));
        }
        for call in ["b1", "b2"] {
            write(Source::Cli, call, started("mcp__docs__get"));
            clock.advance(std::time::Duration::from_millis(40));
            write(Source::Hook, call, finished("mcp__docs__get", None, None, None));
            clock.advance(std::time::Duration::from_millis(10));
            write(Source::Cli, call, finished("mcp__docs__get", None, None, None));
        }
        let usage = Usage::read(std::slice::from_ref(&path)).unwrap();
        let dump = usage.tool("docs", "dump");
        assert_eq!(
            (&dump.answer_bytes[..], &dump.error_bytes[..], dump.good_bytes().len()),
            (&[80_000][..], &[80_000][..], 0)
        );
        let tools = usage.tools("docs", &["search", "list", "get"]);
        let [search, get, _, list] = &tools.measured().unwrap()[..] else { panic!("{tools:?}") };
        assert_eq!((search.tool.as_str(), search.times, &search.failed), ("search", 20, &Observed::Known(1)));
        assert_eq!(search.answer_bytes_p50, Observed::Known(1000));
        assert_eq!(search.answer_bytes_max, Observed::Known(2000));
        let tokens = |count| Observed::estimated(count, "one for every 3.5 bytes");
        assert_eq!((&search.answer_tokens_p50, &search.answer_tokens_max), (&tokens(286), &tokens(572)));
        assert_eq!((&search.took_ms_p50, &search.took_ms_p95), (&Observed::Known(10.0), &Observed::Known(19.0)));

        // Of this one we only saw when it began and when it ended, and never how it went.
        assert_eq!((get.times, get.took_ms_p50.value(), get.took_ms_p50.is_known()), (2, Some(&50.0), false));
        assert_eq!(get.took_ms_p95, Observed::unknown("it needs 20 uses with a time, and there are 2"));
        assert_eq!(get.failed, Observed::unknown("no source says how its uses went"));
        assert!(matches!(get.answer_bytes_max, Observed::Unknown(_)));
        // What has no size has no tokens, and not zero of them.
        assert_eq!(get.answer_tokens_max, get.answer_bytes_max);
        let some = Uses { times: 2, answer_bytes: vec![7], ..Uses::default() }.summary("some");
        let how = "one for every 3.5 bytes; the size is known of 1 of its 2 uses";
        assert_eq!(some.answer_tokens_p50, Observed::estimated(2, how));
        // And this one is there and nobody used it.
        assert_eq!((list.tool.as_str(), list.times), ("list", 0));
        assert_eq!(list.took_ms_p50, Observed::unknown("nobody used it"));
        assert!(matches!(Usage::default().tools("docs", &["search"]), Observed::Unknown(_)));

        // What the real provider did does not go with what ours did.
        std::fs::create_dir(home.path().join("b")).unwrap();
        let other = home.path().join("b/events.jsonl");
        std::fs::copy(&path, &other).unwrap();
        let run = |name: &str, text: &str| std::fs::write(home.path().join(name).join("run.json"), text).unwrap();
        run("a", r#"{"dataset": "simulated", "more": 1}"#);
        assert_eq!(Usage::read(&[path.clone(), other.clone()]).unwrap().dataset, Some(Dataset::Simulated));
        run("b", r#"{"dataset": "real"}"#);
        assert!(Usage::read(&[path.clone(), other.clone()]).unwrap_err().to_string().contains("do not go together"));
        run("b", "{");
        assert!(Usage::read(&[other]).is_err());
    }
}
