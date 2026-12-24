//! What Claude Code has to be told so that it tells us what it does. Nothing here changes any file.

use crate::hook;
use anyhow::Context as _;
use regex::bytes::RegexSet;
use serde_json::{Value, json};
use std::ffi::OsStr;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Where a hook writes its events.
pub const EVENTS: &str = "CC_LAB_EVENTS";
/// Of which run they are.
pub const RUN: &str = "CC_LAB_RUN_ID";
/// On which computer. A hook has no time to find it out.
pub const HOST: &str = "CC_LAB_HOST_ID";
/// The file with the key for fingerprints. The path, and never the key.
pub const KEY: &str = "CC_LAB_SEAL_KEY";

/// Variables with any value, also `0`, that make Claude Code send no telemetry at all.
pub const SILENCERS: [&str; 2] = ["DISABLE_TELEMETRY", "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC"];

/// The variables that make Claude Code send its telemetry to this receiver. None of them lets it say what anybody asked
/// or answered.
pub fn telemetry(endpoint: &str) -> Vec<(&'static str, String)> {
    let mut all: Vec<(&'static str, String)> = [
        ("CLAUDE_CODE_ENABLE_TELEMETRY", "1"),
        // Without this one there are no spans.
        ("CLAUDE_CODE_ENHANCED_TELEMETRY_BETA", "1"),
        ("OTEL_METRICS_EXPORTER", "otlp"),
        ("OTEL_LOGS_EXPORTER", "otlp"),
        ("OTEL_TRACES_EXPORTER", "otlp"),
        ("OTEL_EXPORTER_OTLP_PROTOCOL", "http/protobuf"),
        // Often, because what is waiting when somebody ends the program is lost.
        ("OTEL_TRACES_EXPORT_INTERVAL", "1000"),
        ("OTEL_LOGS_EXPORT_INTERVAL", "1000"),
        ("OTEL_METRIC_EXPORT_INTERVAL", "10000"),
        // What was said, what tools were asked, and what they answered. They are off by default, and here they are off
        // even if somebody has them on.
        ("OTEL_LOG_USER_PROMPTS", "0"),
        ("OTEL_LOG_ASSISTANT_RESPONSES", "0"),
        ("OTEL_LOG_TOOL_DETAILS", "0"),
        ("OTEL_LOG_TOOL_CONTENT", "0"),
        ("OTEL_LOG_RAW_API_BODIES", "0"),
        ("OTEL_METRICS_INCLUDE_ACCOUNT_UUID", "false"),
    ]
    .map(|(name, value)| (name, value.to_owned()))
    .into();
    all.push(("OTEL_EXPORTER_OTLP_ENDPOINT", endpoint.trim_end_matches('/').to_owned()));
    all
}

/// The settings that make Claude Code start our hook, for `--settings` or for a file of settings. `program` is this
/// program, and `events` where to write: without it, the hook looks at [`EVENTS`].
pub fn hooks(program: &Path, events: Option<&Path>) -> Value {
    let mut arguments = vec![json!("hook")];
    if let Some(events) = events {
        arguments.extend([json!("--events"), json!(events)]);
    }
    let all: serde_json::Map<String, Value> = hook::EVENTS
        .iter()
        .map(|(event, may_go_on)| {
            // With `args` it is started as it is, without a shell in between.
            let mut handler = json!({ "type": "command", "command": program, "args": arguments, "timeout": 5 });
            if *may_go_on {
                handler["async"] = json!(true);
            }
            ((*event).to_owned(), json!([{ "hooks": [handler] }]))
        })
        .collect();
    json!({ "hooks": all })
}

/// What an installed Claude Code knows of what we use.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Check {
    /// Which program it is.
    pub program: PathBuf,
    /// What it says that its version is.
    pub version: String,
    /// Variables and hooks whose names are not in the program, so it cannot know them.
    pub missing: Vec<String>,
    /// Variables that are set now and stop the telemetry.
    pub silenced_by: Vec<String>,
}

impl Check {
    /// Whether everything that we ask for works there.
    pub fn good(&self) -> bool {
        self.missing.is_empty() && self.silenced_by.is_empty()
    }
}

/// Looks for the names of our variables and hooks in an installed Claude Code. The program has its own code inside, so a
/// name that it uses is there, and a new version that forgets one is found out before anything is measured.
pub fn check(program: &OsStr) -> anyhow::Result<Check> {
    let path = find(program).with_context(|| format!("{} is not installed", program.to_string_lossy()))?;
    let output = std::process::Command::new(&path)
        .arg("--version")
        .stdin(std::process::Stdio::null())
        .output()
        .with_context(|| path.display().to_string())?;
    anyhow::ensure!(output.status.success(), "{} --version ends with {}", path.display(), output.status);
    let version = String::from_utf8_lossy(&output.stdout).trim().to_owned();
    let variables = telemetry("").into_iter().map(|(name, _)| name);
    let names: Vec<&str> = variables.chain(hook::EVENTS.iter().map(|(name, _)| *name)).collect();
    let file = std::fs::File::open(&path).with_context(|| path.display().to_string())?;
    let missing = absent(file, &names).with_context(|| path.display().to_string())?;
    let silenced = SILENCERS.iter().filter(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()));
    Ok(Check {
        program: path,
        version,
        missing: missing.into_iter().map(str::to_owned).collect(),
        silenced_by: silenced.map(|name| (*name).to_owned()).collect(),
    })
}

/// Which of these names are nowhere in this.
fn absent<'a>(mut from: impl Read, names: &[&'a str]) -> anyhow::Result<Vec<&'a str>> {
    let patterns = RegexSet::new(names.iter().map(|name| regex::escape(name)))?;
    let longest = names.iter().map(|name| name.len()).max().unwrap_or(0);
    let mut found = vec![false; names.len()];
    let mut window = vec![0; 1 << 20];
    let mut kept = 0;
    loop {
        let read = from.read(&mut window[kept..])?;
        if read == 0 {
            break;
        }
        let end = kept + read;
        patterns.matches(&window[..end]).iter().for_each(|at| found[at] = true);
        // The end stays, because a name can be cut by it.
        let keep = end.min(longest);
        window.copy_within(end - keep..end, 0);
        kept = keep;
    }
    Ok(names.iter().zip(found).filter(|(_, found)| !found).map(|(name, _)| *name).collect())
}

/// The program that a shell would start with this name, at the end of its links.
pub fn find(program: &OsStr) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt as _;
    let path = Path::new(program);
    let good = |path: &Path| {
        let metadata = path.metadata().ok()?;
        (metadata.is_file() && metadata.permissions().mode() & 0o111 != 0).then(|| path.canonicalize().ok())?
    };
    if path.components().count() > 1 {
        return good(path);
    }
    std::env::split_paths(&std::env::var_os("PATH")?).find_map(|folder| good(&folder.join(path)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_settings_only_look() {
        let settings = hooks(Path::new("/bin/cc-profiler"), Some(Path::new("/tmp/a b.jsonl")));
        let all = settings["hooks"].as_object().unwrap();
        assert_eq!(all.len(), hook::EVENTS.len());
        for (event, may_go_on) in hook::EVENTS {
            let handler = &all[event][0]["hooks"][0];
            assert_eq!(handler["command"], "/bin/cc-profiler");
            assert_eq!(handler["args"], json!(["hook", "--events", "/tmp/a b.jsonl"]));
            assert_eq!(handler["async"].as_bool().unwrap_or(false), may_go_on, "{event}");
            assert!(all[event][0].get("matcher").is_none());
        }
    }

    #[test]
    fn no_variable_lets_it_say_what_was_said() {
        let all = telemetry("http://127.0.0.1:4318/");
        assert!(all.contains(&("OTEL_EXPORTER_OTLP_ENDPOINT", "http://127.0.0.1:4318".to_owned())));
        assert!(all.iter().filter(|(name, _)| name.starts_with("OTEL_LOG_")).all(|(_, value)| value == "0"));
    }

    #[test]
    fn a_name_is_found_wherever_it_is_cut() {
        /// Gives a few bytes each time.
        struct Slow<'a>(&'a [u8]);
        impl Read for Slow<'_> {
            fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
                let some = self.0.len().min(7).min(buffer.len());
                buffer[..some].copy_from_slice(&self.0[..some]);
                self.0 = &self.0[some..];
                Ok(some)
            }
        }
        let program = [&b"\0\xff".repeat(1 << 18)[..], b"xOTEL_LOGS_EXPORTERx", &[0; 40]].concat();
        let names = ["OTEL_LOGS_EXPORTER", "PreToolUse"];
        assert_eq!(absent(Slow(&program), &names).unwrap(), ["PreToolUse"]);
        assert_eq!(absent(&program[..], &names).unwrap(), ["PreToolUse"]);
    }
}
