//! Programs of an experiment that start Claude Code by themselves, and so spend money that nobody sees from outside.
//!
//! `workload.kind = "claude"` knows what it starts. A command such as `sh -c "claude -p …"` does not look different from
//! any other one, and yet somebody pays for it. So we look for the name in the words. It can be wrong in one direction
//! only: it may ask for `--spend` where nobody would pay.

use crate::experiments::Loaded;
use lab_core::event::Usage;
use lab_core::experiment::{Arm, Workload, fill};
use lab_core::{Observed, jsonl};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

/// Programs whose arguments are programs.
const SHELLS: [&str; 6] = ["sh", "bash", "zsh", "dash", "fish", "nu"];
/// With one of these after its name, Claude Code asks nobody.
const FREE: [&str; 4] = ["--version", "-v", "--help", "-h"];

fn is_claude(word: &str) -> bool {
    word.rsplit('/').next() == Some("claude")
}

/// The words of a command, also those inside of a script for a shell.
fn tokens(words: &[String]) -> Vec<&str> {
    let shell = words.iter().any(|word| word.rsplit('/').next().is_some_and(|name| SHELLS.contains(&name)));
    let apart = |one: char| shell && (one.is_whitespace() || ";&|()<>'\"`$\\".contains(one));
    words.iter().flat_map(|word| word.split(apart)).filter(|word| !word.is_empty()).collect()
}

/// Whether these words start Claude Code to ask it something.
pub fn starts_claude(words: &[String]) -> bool {
    let all = tokens(words);
    all.iter().enumerate().any(|(at, word)| is_claude(word) && all.get(at + 1).is_none_or(|next| !FREE.contains(next)))
}

/// Everything that an experiment starts for this arm, if it is not of kind `claude`.
pub(crate) fn commands_of(loaded: &Loaded, arm: &Arm) -> Vec<Vec<String>> {
    let (command, prepare) = match &loaded.experiment.workload {
        Workload::Command { command, prepare, .. } | Workload::Probe { command, prepare, .. } => {
            (command, prepare.as_slice())
        }
        Workload::Load { command, .. } => (command, [].as_slice()),
        Workload::Claude { .. } | Workload::Long { .. } => return Vec::new(),
    };
    [command, prepare].map(|words| fill(words, &arm.vars)).into()
}

/// The same for each arm, with its name.
fn commands(loaded: &Loaded) -> Vec<(&str, Vec<String>)> {
    let arms = loaded.arms.iter().map(|one| &one.arm);
    arms.flat_map(|arm| commands_of(loaded, arm).into_iter().map(|words| (arm.name.as_str(), words))).collect()
}

/// Whether some arm of an experiment that is not of kind `claude` starts it all the same.
pub fn hidden(loaded: &Loaded) -> bool {
    commands(loaded).iter().any(|(_, words)| starts_claude(words))
}

/// Why nobody could hold a limit of money, if somebody could not: what Claude Code costs is only in its JSON.
pub fn silent(loaded: &Loaded) -> Option<String> {
    if matches!(loaded.experiment.workload, Workload::Load { .. }) && hidden(loaded) {
        return Some(
            "it starts Claude Code under load, where nobody can count what it costs: use a workload of kind `claude` \
             with `copies`"
                .to_owned(),
        );
    }
    let says = |words: &[String]| {
        let formats = ["json", "stream-json", "--output-format=json", "--output-format=stream-json"];
        tokens(words).iter().any(|word| formats.contains(word))
    };
    let (arm, _) = commands(loaded).into_iter().find(|(_, words)| starts_claude(words) && !says(words))?;
    Some(format!(
        "the arm `{arm}` starts Claude Code without `--output-format json`, so nobody would know what it cost and no \
         limit would hold"
    ))
}

/// What whoever reads the plan should know of the arms that start it.
pub fn warnings(loaded: &Loaded) -> Vec<String> {
    let mut all: Vec<String> = silent(loaded).into_iter().collect();
    for name in ["--model", "--effort"] {
        let says = |words: &[String]| {
            tokens(words)
                .iter()
                .any(|word| *word == name || word.strip_prefix(name).is_some_and(|rest| rest.starts_with('=')))
        };
        if let Some((arm, _)) = commands(loaded).iter().find(|(_, words)| starts_claude(words) && !says(words)) {
            all.push(format!("the arm `{arm}` starts Claude Code without {name}, and it can be another one tomorrow"));
        }
    }
    all
}

/// What Claude Code says of itself, for a program that starts it.
#[derive(Debug, Clone, PartialEq)]
pub struct Said {
    /// What it cost.
    pub cost_usd: Observed<f64>,
    /// The tokens of all its agents.
    pub usage: Observed<Usage>,
    /// What comes from both, and from its times if it asked the model only once.
    pub metrics: BTreeMap<String, Observed<f64>>,
}

/// The last word of each session of Claude Code in what the program printed.
pub fn said(printed: &Path) -> Said {
    let nothing =
        |why: &str| Said { cost_usd: Observed::unknown(why), usage: Observed::unknown(why), metrics: BTreeMap::new() };
    let Ok((lines, _)) = jsonl::read_all::<Value>(printed) else {
        return nothing("what the program printed cannot be read");
    };
    let mut sessions = BTreeMap::new();
    for line in lines {
        let all = match line {
            Value::Array(all) => all,
            one => vec![one],
        };
        for one in all.into_iter().filter(|one| one["type"] == "result") {
            if let Some(cost) = one["total_cost_usd"].as_f64().filter(|cost| cost.is_finite() && *cost >= 0.0) {
                sessions.insert(one["session_id"].as_str().unwrap_or_default().to_owned(), (cost, one));
            }
        }
    }
    if sessions.is_empty() {
        return nothing("Claude Code did not say what it cost");
    }
    let cost_usd = Observed::Known(sessions.values().map(|(cost, _)| cost).sum());
    let Some(usage) = sessions.values().map(|(_, one)| tokens_in(one)).sum::<Option<Usage>>() else {
        return Said { cost_usd, ..nothing("Claude Code did not say how many tokens there were") };
    };
    let known = |value: u64| Observed::Known(value as f64);
    let mut metrics = BTreeMap::from([
        ("input_tokens".to_owned(), known(usage.input)),
        ("output_tokens".to_owned(), known(usage.output)),
        ("cache_read_tokens".to_owned(), known(usage.cache_read)),
        ("cache_write_tokens".to_owned(), known(usage.cache_write)),
        ("cache_share".to_owned(), Observed::from_option(usage.cache_share(), "the model had nothing in front of it")),
    ]);
    if let [(_, one)] = sessions.values().collect::<Vec<_>>()[..]
        && one["num_turns"] == 1
    {
        metrics.extend(of_one_request(one, usage.output));
    }
    Said { cost_usd, usage: Observed::Known(usage), metrics }
}

/// The tokens of all models, that has those of the subagents in it. Older versions only say those of the main agent.
fn tokens_in(result: &Value) -> Option<Usage> {
    // What was written is always there. The others are left out when there is nothing to say.
    let read = |from: &Value, names: [&str; 4]| {
        let [input, output, cache_read, cache_write] = names.map(|name| from[name].as_u64());
        let or_none = Option::unwrap_or_default;
        Some(Usage {
            input: or_none(input),
            output: output?,
            cache_read: or_none(cache_read),
            cache_write: or_none(cache_write),
        })
    };
    match result["modelUsage"].as_object().filter(|models| !models.is_empty()) {
        Some(models) => models
            .values()
            .map(|one| read(one, ["inputTokens", "outputTokens", "cacheReadInputTokens", "cacheCreationInputTokens"]))
            .sum(),
        None => read(
            &result["usage"],
            ["input_tokens", "output_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"],
        ),
    }
}

/// How soon the answer to a single request began, and how fast it came: from the times that Claude Code has since it
/// began, until it sends the request and until the first event of the answer.
fn of_one_request(result: &Value, output: u64) -> BTreeMap<String, Observed<f64>> {
    let time = |name: &str| result[name].as_f64().filter(|ms| ms.is_finite() && *ms >= 0.0);
    let first = time("ttft_stream_ms").zip(time("time_to_request_ms")).map(|(first, sent)| first - sent);
    let Some(first) = first.filter(|ms| *ms >= 0.0) else { return BTreeMap::new() };
    let how = "from the last line of Claude Code, for its only request";
    let mut found = BTreeMap::from([("ttft_ms_p50".to_owned(), Observed::estimated(first, how))]);
    if let Some(writing) = time("duration_api_ms").map(|all| all - first).filter(|ms| *ms > 0.0) {
        found.insert("tps_active".to_owned(), Observed::estimated(output as f64 / (writing / 1000.0), how));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(all: &[&str]) -> Vec<String> {
        all.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn whoever_starts_it_is_found_also_behind_others() {
        for one in [
            &["claude", "-p", "Hello."][..],
            &["/opt/bin/claude", "-p", "Hello."],
            &["cc-profiler", "run", "--", "claude", "-p", "Hello."],
            &["sh", "-c", "cd x && exec claude -p \"$(cat a)\""],
            &["bash", "-c", "out=$(claude -p hi)"],
            &["env", "A=1", "claude"],
        ] {
            assert!(starts_claude(&words(one)), "{one:?}");
        }
        for one in [
            &["claude", "--version"][..],
            &["sh", "-c", "claude --version > /dev/null"],
            &["cc-audit", "claude-files"],
            &["rg", "who starts claude here"],
            &["true"],
        ] {
            assert!(!starts_claude(&words(one)), "{one:?}");
        }
    }

    #[test]
    fn the_last_word_of_each_session_says_what_it_cost() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("stdout.txt");
        let result = |session: &str, cost: f64| {
            serde_json::json!({ "type": "result", "session_id": session, "total_cost_usd": cost }).to_string()
        };
        std::fs::write(&file, "Hello.\n").unwrap();
        assert_eq!(said(&file).cost_usd.value(), None);
        let lines = ["not json".to_owned(), result("a", 0.25), result("a", 0.5), format!("[{}]", result("b", 1.0))];
        std::fs::write(&file, lines.join("\n") + "\n").unwrap();
        let all = said(&file);
        assert_eq!((all.cost_usd, all.usage.value()), (Observed::Known(1.5), None));
        assert_eq!(said(&folder.path().join("nothing")).cost_usd.value(), None);
    }

    #[test]
    fn tokens_and_times_come_from_the_last_word_too() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("stdout.txt");
        // As 2.1.358 says it: `usage` is of the main agent, and `modelUsage` has the subagents in it.
        let mut result = serde_json::json!({
            "type": "result", "session_id": "a", "total_cost_usd": 0.07, "num_turns": 1,
            "duration_ms": 2100, "duration_api_ms": 2044, "ttft_ms": 135, "ttft_stream_ms": 86, "time_to_request_ms": 42,
            "usage": { "input_tokens": 3, "output_tokens": 100, "cache_read_input_tokens": 600 },
            "modelUsage": { "claude-opus-5-6": {
                "inputTokens": 100, "outputTokens": 400, "cacheReadInputTokens": 700, "cacheCreationInputTokens": 200,
            } },
        });
        let ask = |result: &Value| {
            std::fs::write(&file, result.to_string()).unwrap();
            said(&file)
        };
        let all = ask(&result);
        let usage = Usage { input: 100, output: 400, cache_read: 700, cache_write: 200 };
        assert_eq!(all.usage, Observed::Known(usage));
        assert_eq!(all.metrics["cache_share"], Observed::Known(0.7));
        assert_eq!(all.metrics["ttft_ms_p50"].value(), Some(&44.0));
        assert_eq!(all.metrics["tps_active"].value(), Some(&200.0));
        assert!(matches!(all.metrics["tps_active"], Observed::Estimated { .. }));
        // With several requests nobody can tell which time is of which.
        result["num_turns"] = 6.into();
        let several = ask(&result);
        assert_eq!(several.metrics["output_tokens"], Observed::Known(400.0));
        assert!(!several.metrics.contains_key("tps_active") && !several.metrics.contains_key("ttft_ms_p50"));
        // Versions before `modelUsage`.
        result.as_object_mut().unwrap().remove("modelUsage");
        assert_eq!(ask(&result).usage.value().map(|usage| usage.all_input()), Some(603));
    }
}
