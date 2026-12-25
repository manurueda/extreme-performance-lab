//! What an arm puts within reach of Claude Code, and whether anybody took it.
//!
//! A tool that nobody used explains nothing, whatever the times say. So it has to be installed before anything is spent,
//! and each run says how often it was used. A run where nobody used it counts like the others: not to use it is a choice of
//! Claude Code, and part of what the offer is worth.

use super::servers::{self, plain};
use crate::stop::Stop;
use crate::{copy, program};
use anyhow::{Context, Result, bail};
use lab_core::event::{Body, Event, Source};
use lab_core::experiment::{Arm, Claude, TOOL};
use lab_core::{Observed, jsonl};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::MetadataExt as _;
use std::path::Path;
use std::time::Duration;

/// The metric that says how often.
pub(super) const USES: &str = "offered_uses";

/// How the tools of a server begin.
const SERVER: &str = "mcp__";

/// Programs that run another one, whose name comes after them.
const RUNNERS: [&str; 8] = ["env", "time", "nice", "nohup", "exec", "command", "timeout", "xargs"];

/// The servers that are offered, by their names in the configuration.
fn server(offer: &str) -> Option<&str> {
    offer.strip_prefix(SERVER)
}

/// Says before anything runs what is not installed. An arm without what it offers would measure nothing, and cost the same.
pub(super) fn installed(arm: &Arm, claude: &Claude) -> Result<()> {
    let there = |program: &str| cc_profiler::setup::find(program.as_ref()).is_some();
    let name = &arm.name;
    for offer in &arm.offers {
        if let Some(tool) = offer.strip_prefix(TOOL) {
            if claude.tools.as_ref().is_some_and(|tools| !tools.iter().any(|one| one == tool)) {
                bail!("the arm `{name}` offers the tool `{tool}`, and its `tools` leave it out");
            }
            continue;
        }
        let Some(server) = server(offer) else {
            if !there(offer) {
                bail!("the arm `{name}` offers `{offer}`, and there is no such program in the PATH");
            }
            continue;
        };
        let Some(file) = &claude.mcp_config else {
            bail!("the arm `{name}` offers the server `{server}`, and has no `mcp_config` with it");
        };
        let all = servers::read(file)?;
        let Some(one) = all.iter().find(|(name, _)| plain(name) == server).map(|(_, one)| one) else {
            bail!("the arm `{name}` offers the server `{server}`, and it is not in {}", file.display());
        };
        if let Some(program) = one["command"].as_str()
            && !there(program)
        {
            bail!("the server `{server}` of the arm `{name}` needs `{program}`, and there is no such program here");
        }
    }
    Ok(())
}

/// How long a program has to say its version.
const PATIENCE: Duration = Duration::from_secs(20);

/// Why something that the arm offers does not start in this folder, where Claude Code is going to work. rustup puts a
/// door in the `PATH` for each of its tools, also for those that it has not got, and the folder says which toolchain is
/// behind it. So only here somebody can know it.
pub(super) fn does_not_start(
    offers: &[String],
    folder: &Path,
    env: &BTreeMap<String, String>,
    stop: &Stop,
) -> Option<String> {
    let doors = offers.iter().filter(|offer| server(offer).is_none() && !offer.starts_with(TOOL) && is_a_door(offer));
    doors.into_iter().find_map(|offer| {
        let words = [offer.clone(), "--version".to_owned()];
        let problem = program::answer(copy::command(&words, folder, Path::new(""), env), PATIENCE, stop).err()?;
        Some(format!("the arm offers `{offer}`, and it does not start where the task is: {problem:#}"))
    })
}

/// Whether this program is rustup by another name: a link to it, or the same file.
fn is_a_door(program: &str) -> bool {
    let Some(file) = cc_profiler::setup::find(program.as_ref()) else { return false };
    let which = |path: &Path| path.metadata().ok().map(|about| (about.dev(), about.ino()));
    which(&file).is_some_and(|this| which(&file.with_file_name("rustup")) == Some(this))
}

/// The servers and the tools that were offered and were not there.
pub(super) fn missing(offers: &[String], events: &[Event]) -> Vec<String> {
    let names: Vec<String> = offers.iter().filter_map(|offer| server(offer)).map(str::to_owned).collect();
    let mut all = servers::missing("the arm offers", &names, events);
    let said: BTreeSet<&str> = events
        .iter()
        .filter_map(|event| match &event.body {
            Body::SessionStarted(session) => Some(session.tool_names.iter().map(String::as_str)),
            _ => None,
        })
        .flatten()
        .collect();
    // A session that does not name its tools, such as one in a terminal, says nothing of those that it has not.
    let gone = |tool: &&str| !said.is_empty() && !said.contains(tool);
    all.extend(
        offers
            .iter()
            .filter_map(|offer| offer.strip_prefix(TOOL))
            .filter(gone)
            .map(|tool| format!("the arm offers the tool `{tool}`, and the session did not have it")),
    );
    all
}

/// What Claude Code asked its tools to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Seen {
    /// Each use of a tool once, by its number: the tool, and the command if it was one.
    Uses(BTreeMap<String, (String, Option<String>)>),
    /// Nobody can know, for this reason.
    Unknown(&'static str),
}

impl Seen {
    /// Those of the task, from what Claude Code wrote while it worked. What was said before and after is not in it.
    pub(super) fn in_streams(folder: &Path) -> Result<Self> {
        let (mut uses, mut files) = (BTreeMap::new(), 0);
        for file in std::fs::read_dir(folder).with_context(|| format!("reading {}", folder.display()))? {
            let file = file?;
            let name = file.file_name().to_string_lossy().into_owned();
            if name.starts_with("claude") && name.ends_with(".stream.jsonl") {
                files += 1;
                for line in jsonl::Reader::<Value>::open(file.path())? {
                    take(&line?, &mut uses);
                }
            }
        }
        Ok(if files == 0 { Self::Unknown("there is no stream of the task") } else { Self::Uses(uses) })
    }
}

fn take(line: &Value, uses: &mut BTreeMap<String, (String, Option<String>)>) {
    if line["type"] != "assistant" {
        return;
    }
    for block in line["message"]["content"].as_array().into_iter().flatten() {
        if let ("tool_use", Some(id), Some(tool)) =
            (block["type"].as_str().unwrap_or_default(), block["id"].as_str(), block["name"].as_str())
        {
            let command = block["input"]["command"].as_str().map(str::to_owned);
            uses.insert(id.to_owned(), (tool.to_owned(), command));
        }
    }
}

/// How many times something of it was used: a command that starts one of the programs, a call to one of the tools or to
/// one of a server, or a hook that is one of the programs and did its work.
pub(super) fn uses(offers: &[String], seen: &Seen, events: &[Event]) -> Observed<f64> {
    let offers: BTreeSet<&str> = offers.iter().map(String::as_str).collect();
    let is_hook = |event: &&Event| {
        event.source == Source::Hook
            && matches!(&event.body, Body::HookFinished { name: Some(name), ok: Some(true), .. } if offers.contains(name.as_str()))
    };
    let hooks = events.iter().filter(is_hook).count();
    match seen {
        Seen::Uses(all) => {
            let is_one = |(tool, command): &&(String, Option<String>)| {
                let is_it = |offer: &&str| match offer.strip_prefix(TOOL) {
                    Some(one) => tool == one,
                    None => server(offer).is_some() && tool.starts_with(&format!("{offer}__")),
                };
                offers.iter().any(is_it)
                    || command.as_deref().is_some_and(|command| offers.iter().any(|offer| starts(command, offer)))
            };
            Observed::Known((all.values().filter(is_one).count() + hooks) as f64)
        }
        Seen::Unknown(why) => Observed::unknown(*why),
    }
}

/// Whether a command of a shell starts this program: at its beginning or after `;`, `|`, `&&` or a parenthesis, after what
/// runs others (`env`, `timeout 60`, `--`, `-c`), or as the value of a variable, such as `RUSTC_WRAPPER=sccache`. To read a
/// file with its name in it, or to look for the word, is not to start it.
fn starts(command: &str, program: &str) -> bool {
    let is_it = |word: &str| word.rsplit('/').next() == Some(program);
    // What is between quotes counts too: `bash -c 'cc-cache run'` starts it.
    // In `NAME="value"` they only hold the value.
    let command = command.replace("=\"", "=").replace("='", "=");
    let plain: String = command.chars().map(|c| if matches!(c, '\'' | '"') { ' ' } else { c }).collect();
    plain.replace("\\\n", " ").split([';', '|', '&', '\n', '(', ')', '`', '{', '}']).any(|part| {
        // Whether the next word is the name of a program.
        let mut begins = true;
        for word in part.split_whitespace() {
            if let Some((name, value)) = word.split_once('=').filter(|(name, _)| is_variable(name)) {
                if is_it(value) && !name.is_empty() {
                    return true;
                }
                continue;
            }
            if begins && is_it(word) {
                return true;
            }
            let is_number = word.trim_end_matches(['s', 'm', 'h']).parse::<f64>().is_ok();
            let goes_on =
                RUNNERS.contains(&word) || ["if", "then", "else", "do", "while", "until", "!"].contains(&word);
            begins = goes_on || word == "--" || word == "-c" || begins && (word.starts_with('-') || is_number);
        }
        false
    })
}

fn is_variable(name: &str) -> bool {
    !name.starts_with(|c: char| c.is_ascii_digit()) && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::clock::{Clock, ManualClock};
    use lab_core::event::SessionStarted;
    use serde_json::json;

    #[test]
    fn a_command_starts_a_program_or_only_names_it() {
        for command in [
            "cc-cache run -- cargo test",
            "cd crates && cc-cache run -- cargo test 2>&1 | tail -20",
            "/usr/local/bin/cc-cache stats",
            "FOO=1 timeout 60 cc-cache run",
            "timeout -k 5 60s cc-cache run",
            "cc-resources run -- cc-cache run -- cargo test",
            "bash -c 'cc-cache run -- true'",
            "RUSTC_WRAPPER=cc-cache cargo build",
            "export RUSTC_WRAPPER=\"cc-cache\"",
            "for i in 1 2; do cc-cache run; done",
            "x=$(cc-cache stats)",
            "cargo build \\\n && cc-cache stats",
        ] {
            assert!(starts(command, "cc-cache"), "{command}");
        }
        for command in [
            "cat docs/cc-cache.md",
            "grep -rn cc-cache .",
            "which cc-cache",
            "echo cc-cache",
            "cc-cachefoo run",
            "cargo test -p cc-cache",
            "",
        ] {
            assert!(!starts(command, "cc-cache"), "{command}");
        }
    }

    #[test]
    fn each_use_counts_once_and_only_of_the_task() {
        let folder = tempfile::tempdir().unwrap();
        let used = |id: &str, tool: &str, input: Value| {
            let block = json!({"type": "tool_use", "id": id, "name": tool, "input": input});
            json!({"type": "assistant", "message": {"content": [{"type": "text", "text": "cc-cache"}, block]}})
        };
        let write = |name: &str, lines: &[Value]| {
            let lines: Vec<String> = lines.iter().map(Value::to_string).collect();
            std::fs::write(folder.path().join(name), lines.join("\n") + "\n").unwrap();
        };
        let cached = || used("1", "Bash", json!({"command": "cc-cache run -- cargo test"}));
        write("claude.stream.jsonl", &[cached(), cached(), used("2", "Bash", json!({"command": "cargo test"}))]);
        let grep = used("5", "Grep", json!({"pattern": "a"}));
        write("claude-01.stream.jsonl", &[used("3", "mcp__code__search", json!({"text": "a"})), grep]);
        write("before-01.stream.jsonl", &[used("4", "Bash", json!({"command": "cc-cache stats"}))]);
        let empty = tempfile::tempdir().unwrap();
        assert!(matches!(Seen::in_streams(empty.path()).unwrap(), Seen::Unknown(_)));
        let seen = Seen::in_streams(folder.path()).unwrap();
        let of = |offers: &[&str], seen: &Seen, events: &[Event]| {
            let offers: Vec<String> = offers.iter().map(|&one| one.to_owned()).collect();
            uses(&offers, seen, events)
        };
        assert_eq!(of(&["cc-cache"], &seen, &[]), Observed::Known(1.0));
        assert_eq!(of(&["cc-cache", "mcp__code"], &seen, &[]), Observed::Known(2.0));
        assert_eq!(of(&["mcp__cod", "cc-disk"], &seen, &[]), Observed::Known(0.0));
        // The program `Grep` would be another one.
        assert_eq!(of(&["tool:Grep", "tool:Glob"], &seen, &[]), Observed::Known(1.0));
        assert_eq!(of(&["Grep"], &seen, &[]), Observed::Known(0.0));
        assert!(of(&["cc-cache"], &Seen::Unknown("why"), &[]).value().is_none());

        let hook = |source, name: &str, ok| {
            let hook_event = "WorktreeCreate".to_owned();
            let body =
                Body::HookFinished { hook_event, name: Some(name.to_owned()), duration_ms: None, ok, blocked: None };
            Event::new(ManualClock::new().now(), source, body)
        };
        let events = [
            hook(Source::Hook, "cc-disk", Some(true)),
            hook(Source::Hook, "cc-disk", Some(false)),
            hook(Source::Hook, "cc-disk, cold", Some(true)),
            hook(Source::Cli, "cc-disk", Some(true)),
        ];
        assert_eq!(of(&["cc-disk"], &seen, &events), Observed::Known(1.0));
    }

    #[test]
    fn a_tool_that_the_session_did_not_have_is_a_problem() {
        let said = |names: &[&str]| {
            let tool_names = names.iter().map(|&one| one.to_owned()).collect();
            let session = SessionStarted { tool_names, ..SessionStarted::default() };
            let events = [Event::new(ManualClock::new().now(), Source::Cli, Body::SessionStarted(session))];
            missing(&["tool:LSP".to_owned(), "rust-analyzer".to_owned()], &events)
        };
        assert_eq!(said(&["Bash", "LSP"]), Vec::<String>::new());
        assert_eq!(said(&["Bash"]), ["the arm offers the tool `LSP`, and the session did not have it"]);
        assert_eq!(said(&[]), Vec::<String>::new(), "nobody said which ones there were");
    }

    #[test]
    fn a_door_of_rustup_with_nothing_behind_is_said_before_anything_is_spent() {
        use std::os::unix::fs::{PermissionsExt as _, symlink};
        let folder = tempfile::tempdir().unwrap();
        let path = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
        let put = |name: &str, text: &str| {
            std::fs::write(path(name), text).unwrap();
            std::fs::set_permissions(path(name), std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        // It has the component only where somebody wrote it down, as with a file that says the toolchain.
        put("rustup", "#!/bin/sh\ntest -e has-it && exit\necho \"$(basename \"$0\") is not installed\" >&2\nexit 1\n");
        put("another", "#!/bin/sh\nexit 1\n");
        symlink("rustup", path("rust-analyzer")).unwrap();
        std::fs::hard_link(path("rustup"), path("rustfmt")).unwrap();
        let (with, without) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        std::fs::write(with.path().join("has-it"), "").unwrap();
        let look = |name: &str, at: &Path| does_not_start(&[path(name)], at, &BTreeMap::new(), &Stop::default());
        for name in ["rust-analyzer", "rustfmt"] {
            assert_eq!(look(name, with.path()), None);
            let said = look(name, without.path()).unwrap();
            assert!(said.contains("does not start where the task is") && said.contains("not installed"), "{said}");
        }
        // Nobody asks a program that is not of rustup: who knows what it does with this argument.
        assert_eq!(look("another", without.path()), None);
    }

    #[test]
    fn what_is_not_installed_is_said_before_anything_runs() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("servers.json");
        std::fs::write(&file, r#"{"mcpServers": {"code": {"command": "sh"}, "lost": {"command": "no-such-program"}}}"#)
            .unwrap();
        let look = |offer: &str, claude: &Claude| {
            let arm = Arm { name: "C".to_owned(), offers: vec![offer.to_owned()], ..Arm::default() };
            installed(&arm, claude).map_err(|problem| problem.to_string())
        };
        let (none, with) = (Claude::default(), Claude { mcp_config: Some(file), ..Claude::default() });
        let few = Claude { tools: Some(vec!["Bash".to_owned(), "Grep".to_owned()]), ..Claude::default() };
        assert_eq!(look("sh", &none), Ok(()));
        assert_eq!(look("mcp__code", &with), Ok(()));
        assert_eq!((look("tool:LSP", &none), look("tool:Grep", &few)), (Ok(()), Ok(())));
        for (offer, claude, why) in [
            ("no-such-program", &none, "no such program in the PATH"),
            ("mcp__code", &none, "no `mcp_config`"),
            ("mcp__other", &with, "it is not in"),
            ("mcp__lost", &with, "needs `no-such-program`"),
            ("tool:LSP", &few, "its `tools` leave it out"),
        ] {
            let said = look(offer, claude).unwrap_err();
            assert!(said.contains(why), "{said}");
        }
    }
}
