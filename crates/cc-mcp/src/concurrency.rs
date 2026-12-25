//! From how many calls at once a server gets no faster or begins to fail, from what `cc-mcp load` printed.

use crate::audit::{Finding, Level};
use crate::cases::Cases;
use crate::catalog::Entry;
use crate::load;
use anyhow::{Result, bail};
use lab_core::Observed;
use lab_core::measure::Measure;
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// So many times the calls of each second count as faster. Less than that can be the noise of the machine.
const FASTER: f64 = 1.1;

/// What was measured, by server.
#[derive(Debug, Clone, Default)]
pub struct Loads {
    /// Lines that nobody understood.
    pub broken: u64,
    servers: BTreeMap<String, Vec<ToolLoad>>,
}

/// One tool with several calls at once.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ToolLoad {
    /// The tool.
    pub tool: String,
    /// The age of the protocol in which it was asked.
    pub era: String,
    /// Each number of calls at once that was tried, the smallest first.
    pub tried: Vec<Tried>,
    /// With more at once than this, it does not do more in each second.
    pub no_faster_from: Observed<u64>,
    /// With so many at once it begins to fail. `null` if it never did.
    pub fails_from: Observed<Option<u64>>,
}

/// What happened with so many calls at once.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Tried {
    /// How many.
    pub at_once: u64,
    /// How many calls there were in all.
    pub calls: u64,
    /// What went wrong, and how many times.
    pub failures: BTreeMap<String, u64>,
    /// Good calls in each second. The one in the middle, if it was measured several times.
    pub calls_per_s: Option<f64>,
}

impl Tried {
    fn failed(&self) -> u64 {
        self.failures.values().sum()
    }
}

impl Loads {
    /// Reads files with what `cc-mcp load` printed. Other measures in them are not looked at.
    pub fn read(files: &[PathBuf]) -> Result<Self> {
        let mut broken = 0;
        let mut measures = Vec::new();
        for file in files {
            let before = measures.len();
            let mut reader = lab_core::jsonl::Reader::<Measure>::open(file)?;
            for measure in reader.by_ref() {
                measures.extend(Some(measure?).filter(|one| one.probe == "mcp.load"));
            }
            broken += reader.broken();
            if measures.len() == before {
                bail!("{}: there is nothing in it that `cc-mcp load` printed", file.display());
            }
        }
        Ok(Self { broken, ..Self::of(&measures) })
    }

    fn of(measures: &[Measure]) -> Self {
        let mut all: BTreeMap<[&str; 3], BTreeMap<u64, Vec<&Measure>>> = BTreeMap::new();
        for one in measures {
            let label = |name: &str| one.labels.get(name).map(String::as_str).unwrap_or_default();
            let Ok(at_once) = label("at_once").parse() else { continue };
            let which = [label("server"), label("tool"), label("era")];
            all.entry(which).or_default().entry(at_once).or_default().push(one);
        }
        let mut loads = Self::default();
        for ([server, tool, era], by_number) in all {
            let tried: Vec<Tried> = by_number.iter().map(|(at_once, some)| tried(*at_once, some)).collect();
            loads.servers.entry(server.to_owned()).or_default().push(ToolLoad {
                tool: tool.to_owned(),
                era: era.to_owned(),
                no_faster_from: no_faster_from(&tried),
                fails_from: fails_from(&tried),
                tried,
            });
        }
        loads
    }

    /// The servers that were measured, by their name in the settings.
    pub fn servers(&self) -> impl Iterator<Item = &str> {
        self.servers.keys().map(String::as_str)
    }
}

/// What is known of a server, or why nothing is and which command would change that.
pub fn of(entry: &Entry, loads: Option<&Loads>) -> Observed<Vec<ToolLoad>> {
    let known = loads.and_then(|loads| loads.servers.get(&entry.name)).cloned();
    Observed::from_option(known, not_measured(entry))
}

fn not_measured(entry: &Entry) -> String {
    let load = format!("`cc-mcp load {}", quoted(&entry.name));
    let Some(looked) = &entry.looked else {
        return format!(
            "not measured. {load} > load.jsonl` does it if its tools say that they only read, and `--load` reads it"
        );
    };
    let tools: Vec<_> = looked.tools.iter().map(|tool| tool.tool.clone()).collect();
    if tools.is_empty() {
        "it has no tools".to_owned()
    } else if !load::choose(&tools, &Cases::default()).0.is_empty() {
        format!("not measured. {load} > load.jsonl` does it, and `--load` reads it")
    } else if !tools.iter().any(|tool| tool.effects().read_only) {
        format!(
            "not measured, and `cc-mcp load` cannot do it by itself, because no tool says that it only reads. Write some \
             that do no harm in a file: {load} --cases cases.toml > load.jsonl`"
        )
    } else {
        format!(
            "not measured. Those of its tools that only read need arguments, can go outside or are only for tasks, so \
             write some in a file: {load} --cases cases.toml > load.jsonl`"
        )
    }
}

/// A name as somebody can type it. It can come from the file of somebody else.
fn quoted(name: &str) -> String {
    let plain = |c: char| c.is_ascii_alphanumeric() || "_-.:@/".contains(c);
    if !name.is_empty() && name.chars().all(plain) {
        name.to_owned()
    } else {
        format!("'{}'", name.replace('\'', r"'\''"))
    }
}

/// What is worth saying about it.
pub fn findings(tools: &[ToolLoad]) -> Vec<Finding> {
    let mut found = Vec::new();
    for tool in tools {
        let mut find = |level, what| {
            found.push(Finding { level, check: "concurrency", tool: Some(tool.tool.clone()), what });
        };
        if let Some(Some(from)) = tool.fails_from.value()
            && let Some(tried) = tool.tried.iter().find(|tried| tried.at_once == *from)
        {
            let kinds: Vec<&str> = tried.failures.keys().map(String::as_str).collect();
            let what = format!(
                "with {from} at once {} of {} calls failed ({}), and none with fewer at once",
                tried.failed(),
                tried.calls,
                kinds.join(", ")
            );
            find(Level::Warning, what);
        }
        if tool.no_faster_from.value() == Some(&1) {
            let what = "it does no more in each second with several at once than with one: whoever asks waits in a row";
            find(Level::Note, what.to_owned());
        }
    }
    found
}

fn tried(at_once: u64, measures: &[&Measure]) -> Tried {
    let samples = |name: &str| -> Vec<f64> {
        measures.iter().filter_map(|one| one.metrics.get(name)).flat_map(|series| series.samples.clone()).collect()
    };
    let mut failures = BTreeMap::new();
    for (what, times) in measures.iter().flat_map(|one| &one.failures) {
        *failures.entry(what.clone()).or_default() += times;
    }
    let calls = samples("call_ms").len() as u64 + failures.values().sum::<u64>();
    // Each measure has one, so there is no percentile to ask for: with a single one it is that one.
    let mut speeds = samples("calls_per_s");
    speeds.sort_by(f64::total_cmp);
    let calls_per_s = speeds.get(speeds.len().saturating_sub(1) / 2).copied();
    Tried { at_once, calls, failures, calls_per_s }
}

fn no_faster_from(tried: &[Tried]) -> Observed<u64> {
    // Where some failed, the others say nothing of how fast it is.
    let good: Vec<(u64, f64)> =
        tried.iter().filter(|one| one.failed() == 0).filter_map(|one| Some((one.at_once, one.calls_per_s?))).collect();
    let Some(((most, _), before)) = good.split_last().filter(|(_, before)| !before.is_empty()) else {
        return Observed::unknown("it needs two numbers of calls at once without failures");
    };
    let from = before
        .iter()
        .enumerate()
        .find(|(at, (_, speed))| good[at + 1..].iter().all(|(_, more)| *more < speed * FASTER));
    match from {
        Some((_, (at_once, _))) => {
            Observed::estimated(*at_once, format!("{FASTER} times the calls of each second count as faster"))
        }
        None => Observed::unknown(format!("it was still faster with {most}, the most that was tried without failures")),
    }
}

fn fails_from(tried: &[Tried]) -> Observed<Option<u64>> {
    match tried.iter().position(|one| one.failed() > 0) {
        None => Observed::Known(None),
        Some(0) => Observed::unknown(format!("it already fails with {}, the fewest that was tried", tried[0].at_once)),
        Some(at) => Observed::Known(Some(tried[at].at_once)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::measure::Unit;

    fn measures(speeds: &[(u64, f64, u64)]) -> Vec<Measure> {
        let one = |(at_once, speed, failed): &(u64, f64, u64)| {
            let mut one = Measure::new("mcp.load").label("server", "docs").label("tool", "search");
            one = one.label("era", "modern").label("at_once", at_once.to_string());
            one.sample("calls_per_s", Unit::PerSecond, *speed);
            one.sample("call_ms", Unit::Ms, 1.0);
            (0..*failed).for_each(|_| one.failed("timed out"));
            one
        };
        speeds.iter().map(one).collect()
    }

    fn load(speeds: &[(u64, f64, u64)]) -> ToolLoad {
        Loads::of(&measures(speeds)).servers["docs"][0].clone()
    }

    #[test]
    fn where_more_at_once_does_not_help() {
        let from = |speeds: &[(u64, f64, u64)]| load(speeds).no_faster_from.value().copied();
        assert_eq!(from(&[(4, 205.0, 0), (1, 100.0, 0), (8, 210.0, 0), (2, 200.0, 0)]), Some(2));
        assert_eq!(from(&[(1, 100.0, 0), (2, 101.0, 0), (4, 90.0, 0)]), Some(1));
        // It stops for a while and then it goes on.
        assert_eq!(from(&[(1, 100.0, 0), (2, 101.0, 0), (4, 200.0, 0)]), None);
        assert_eq!(from(&[(1, 100.0, 0)]), None);
        // What fails is quick.
        assert_eq!(from(&[(1, 100.0, 0), (2, 101.0, 0), (4, 900.0, 5)]), Some(1));
        // The same measured three times: the one in the middle.
        assert_eq!(from(&[(1, 100.0, 0), (2, 101.0, 0), (2, 102.0, 0), (2, 500.0, 0)]), Some(1));
        let waits = findings(&[load(&[(1, 100.0, 0), (2, 101.0, 0)])]);
        assert_eq!((waits.len(), waits[0].level), (1, Level::Note));
    }

    #[test]
    fn where_it_begins_to_fail() {
        let from = |speeds: &[(u64, f64, u64)]| load(speeds).fails_from;
        assert_eq!(from(&[(1, 1.0, 0), (8, 9.0, 0)]), Observed::Known(None));
        assert_eq!(from(&[(1, 1.0, 0), (4, 9.0, 3), (8, 9.0, 1)]), Observed::Known(Some(4)));
        // With one alone too, so it is not because they are several.
        assert!(matches!(from(&[(1, 1.0, 2), (4, 9.0, 3)]), Observed::Unknown(_)));
        let failing = findings(&[load(&[(1, 1.0, 0), (4, 9.0, 3)])]);
        assert_eq!(failing[0].level, Level::Warning);
        assert_eq!(failing[0].what, "with 4 at once 3 of 4 calls failed (timed out), and none with fewer at once");
        assert_eq!(findings(&[load(&[(1, 1.0, 2), (4, 9.0, 3)])]), []);
    }

    #[test]
    fn a_name_that_somebody_else_wrote_is_no_command() {
        assert_eq!(quoted("plugin:docs"), "plugin:docs");
        assert_eq!(quoted("a; echo 'b'"), r"'a; echo '\''b'\'''");
    }
}
