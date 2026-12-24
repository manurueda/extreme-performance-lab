//! The hooks: which make Claude wait, for how long at most, and which could work behind it.
//!
//! A hook that decides something, or that checks something, never can: its answer would come when it is too late. We
//! look for signs of that in its command and in its script, and when there is nothing to read we say that a person has
//! to look.

use crate::clean::{self, pattern};
use crate::places::{Origin, Places, Reader};
use crate::plugins::Active;
use crate::settings::Settings;
use crate::skills::Hooked;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// One thing that Claude Code runs when something happens.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Hook {
    /// When it runs, such as `PreToolUse`.
    pub event: String,
    /// For which tools, or for which kind of what happens. Nothing: for all.
    pub matcher: Option<String>,
    /// A rule that has to hold too, such as `Bash(git *)`.
    pub only_if: Option<String>,
    /// `command`, `http`, `mcp_tool`, `prompt` or `agent`.
    pub kind: String,
    /// What it runs, without what looks like a secret.
    pub runs: String,
    /// Whose it is.
    pub from: Origin,
    /// Its file.
    pub file: String,
    /// It is only there while this is in use: a skill or an agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub during: Option<String>,
    /// Why it does not run, if it does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub off: Option<String>,
    /// Whether Claude waits for it.
    pub waits: bool,
    /// How many seconds it has at most.
    pub limit_s: f64,
    /// Whether that limit is written, or it is the usual one.
    pub limit_written: bool,
    /// Whether it could work behind Claude.
    pub behind: Behind,
    /// Why.
    pub because: String,
    /// What else there is to say about it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// Whether a hook could run without Claude waiting for it (`async`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Behind {
    /// It already does.
    Already,
    /// It could: we have seen what it does, and nothing waits for its answer.
    Could,
    /// A person has to look at it.
    Perhaps,
    /// Never: it decides, checks or protects something.
    Never,
    /// Claude Code cannot do that with this kind of hook, or with this event.
    CanNot,
}

/// The events that Claude Code 2.1.358 has, and whether a hook can stop what is going to happen.
const EVENTS: [(&str, bool); 35] = [
    ("SessionStart", false),
    ("Setup", false),
    ("UserPromptSubmit", true),
    ("UserPromptExpansion", true),
    ("PreSkillShellCommand", true),
    ("PreToolUse", true),
    ("PermissionRequest", true),
    ("PermissionDenied", false),
    ("PostToolUse", false),
    ("PostToolUseFailure", false),
    ("PostToolBatch", true),
    ("Notification", false),
    ("MessageDisplay", false),
    ("SubagentStart", false),
    ("SubagentStop", true),
    ("TaskCreated", true),
    ("TaskCompleted", true),
    ("Stop", true),
    ("StopFailure", false),
    ("Interrupt", false),
    ("TeammateIdle", true),
    ("InstructionsLoaded", false),
    ("ConfigChange", true),
    ("CwdChanged", false),
    ("DirectoryAdded", false),
    ("FileChanged", false),
    ("WorktreeCreate", true),
    ("WorktreeRemove", true),
    ("PreCompact", true),
    ("PostCompact", false),
    ("PreModelSwitch", true),
    ("PostModelSwitch", false),
    ("Elicitation", true),
    ("ElicitationResult", true),
    ("SessionEnd", false),
];

/// Those that take no `matcher`: whatever is written there, they always run.
const WITHOUT_MATCHER: [&str; 10] = [
    "UserPromptSubmit",
    "PostToolBatch",
    "Stop",
    "TeammateIdle",
    "TaskCreated",
    "TaskCompleted",
    "WorktreeCreate",
    "WorktreeRemove",
    "MessageDisplay",
    "CwdChanged",
];

/// Whether an organisation only takes from plugins this kind of thing: `skills`, `agents`, `hooks` or `mcp`.
pub(crate) fn only_plugins(settings: &Settings, what: &str) -> bool {
    let key = "strictPluginOnlyCustomization";
    settings.flag(&[key]) == Some(true) || settings.flag(&[key, what]) == Some(true)
}

/// Each handler, with its event and its matcher.
pub(crate) fn handlers(hooks: &Value) -> Vec<(&str, Option<&str>, &Value)> {
    let mut all = Vec::new();
    for (event, groups) in hooks.as_object().into_iter().flatten() {
        for group in groups.as_array().into_iter().flatten() {
            let matcher = group.get("matcher").and_then(Value::as_str).filter(|text| !["", "*"].contains(text));
            for handler in group.get("hooks").and_then(Value::as_array).into_iter().flatten() {
                all.push((event.as_str(), matcher, handler));
            }
        }
    }
    all
}

pub(crate) fn count(hooks: &Value) -> usize {
    handlers(hooks).len()
}

/// All of them, from the settings, from plugins and from headings.
pub(crate) fn read(
    reader: &mut Reader<'_>,
    settings: &Settings,
    plugins: &[Active],
    headings: Vec<Hooked>,
) -> Vec<Hook> {
    let places = reader.places;
    let all_off = settings.flag(&["disableAllHooks"]) == Some(true);
    let managed_only = settings.flag(&["allowManagedHooksOnly"]) == Some(true);
    let plugins_only = only_plugins(settings, "hooks");
    let off = |from: &Origin| match from {
        Origin::Managed => None,
        _ if all_off => Some("`disableAllHooks` turns it off"),
        _ if managed_only => Some("an organisation only allows its own"),
        Origin::Plugin(_) => None,
        _ if plugins_only => Some("an organisation only allows those of plugins"),
        _ => None,
    };
    let addresses = settings.answer(&["allowedHttpHookUrls"]).map(|_| settings.texts(&["allowedHttpHookUrls"]));

    let mut all = Vec::new();
    let mut seen: BTreeMap<String, Origin> = BTreeMap::new();
    for (from, file, hooks) in settings.hooks() {
        for (event, matcher, handler) in handlers(&hooks) {
            let mut hook = one(reader, event, matcher, handler, from.clone(), file.clone(), None);
            hook.off = off(&from).map(str::to_owned);
            // The same one in two files runs once.
            let same = format!("{event}\n{}\n{handler}", matcher.unwrap_or_default());
            match seen.get(&same) {
                Some(other) if hook.off.is_none() => {
                    hook.off = Some(format!("the same one is in {other}, and it runs once"))
                }
                Some(_) => {}
                None => drop(seen.insert(same, from.clone())),
            }
            refuse_address(&mut hook, handler, addresses.as_deref());
            all.push(hook);
        }
    }
    for plugin in plugins {
        let from = Origin::Plugin(plugin.name.clone());
        for (path, hooks) in &plugin.hooks {
            for (event, matcher, handler) in handlers(hooks) {
                let file = places.show(path);
                let mut hook = one(reader, event, matcher, handler, from.clone(), file, Some(&plugin.root));
                hook.off = off(&from).map(str::to_owned);
                refuse_address(&mut hook, handler, addresses.as_deref());
                all.push(hook);
            }
        }
    }
    for heading in headings {
        for (event, matcher, handler) in handlers(&heading.hooks) {
            let file = places.show(&heading.path);
            let folder = heading.path.parent().map(Path::to_owned);
            let mut hook = one(reader, event, matcher, handler, heading.from.clone(), file, folder.as_deref());
            hook.off = off(&heading.from).map(str::to_owned);
            hook.during = Some(clean::text(&heading.what));
            all.push(hook);
        }
    }
    all
}

/// A hook that talks to an address needs that address to be allowed, if there is a list.
fn refuse_address(hook: &mut Hook, handler: &Value, allowed: Option<&[String]>) {
    let (Some(allowed), Some(url)) = (allowed, handler.get("url").and_then(Value::as_str)) else { return };
    let fits = |one: &String| {
        let expression = regex::escape(one).replace(r"\*", ".*");
        Regex::new(&format!("^{expression}$")).is_ok_and(|one| one.is_match(url))
    };
    if hook.off.is_none() && !allowed.iter().any(fits) {
        hook.off = Some("`allowedHttpHookUrls` does not have its address".to_owned());
    }
}

fn one(
    reader: &mut Reader<'_>,
    event: &str,
    matcher: Option<&str>,
    handler: &Value,
    from: Origin,
    file: String,
    root: Option<&Path>,
) -> Hook {
    let word = |name: &str| handler.get(name).and_then(Value::as_str);
    let yes = |name: &str| handler.get(name).and_then(Value::as_bool) == Some(true);
    let kind = word("type").unwrap_or("command");
    let arguments: Vec<String> = handler
        .get("args")
        .and_then(Value::as_array)
        .map(|all| all.iter().filter_map(|one| one.as_str().map(str::to_owned)).collect())
        .unwrap_or_default();
    let command = word("command").unwrap_or_default();
    let runs = match kind {
        "http" => clean::address(word("url").unwrap_or_default()),
        "mcp_tool" => {
            let part = |name| clean::text(word(name).unwrap_or("?"));
            format!("the tool {} of {}", part("tool"), part("server"))
        }
        "prompt" | "agent" => format!("a prompt of {} bytes", word("prompt").unwrap_or_default().len()),
        _ => [vec![clean::text(command)], clean::words(&arguments)].concat().join(" "),
    };
    let known = EVENTS.iter().find(|(name, _)| *name == event);
    let written = handler.get("timeout").and_then(Value::as_f64).filter(|limit| limit.is_finite() && *limit >= 0.0);
    let behind = kind == "command" && event != "Interrupt" && (yes("async") || yes("asyncRewake"));
    let script = if kind == "command" { script(reader, command, &arguments, root) } else { None };
    let what = Judged {
        event,
        kind,
        behind,
        blocks: word("onFailure") == Some("block"),
        words: [vec![command.to_owned()], arguments.clone()].concat().join(" "),
        script,
    };
    let (verdict, because) = what.judge(known.is_some_and(|(_, blocks)| *blocks));

    let mut notes = Vec::new();
    if known.is_none() {
        notes.push("the documentation of 2.1.358 that we have does not name this event".to_owned());
    }
    if matcher.is_some() && WITHOUT_MATCHER.contains(&event) {
        notes.push("this event takes no matcher, so it always runs".to_owned());
    }
    if behind && known.is_some_and(|(_, blocks)| *blocks) && what.checks() {
        notes.push("it looks like a check, and from behind it cannot stop anything".to_owned());
    }
    if event == "SessionEnd" {
        notes.push("all the hooks of this event have 1.5 s together".to_owned());
    }
    Hook {
        event: clean::text(event),
        matcher: matcher.map(clean::text),
        only_if: word("if").map(clean::text),
        kind: clean::text(kind),
        runs,
        from,
        file,
        during: None,
        off: None,
        waits: !behind,
        limit_s: written.unwrap_or_else(|| usual_limit(event, kind)),
        limit_written: written.is_some(),
        behind: verdict,
        because,
        notes,
    }
}

/// How many seconds a hook has if nobody says it.
fn usual_limit(event: &str, kind: &str) -> f64 {
    match (event, kind) {
        ("SessionEnd", _) => 1.5,
        ("MessageDisplay", _) => 10.0,
        ("UserPromptSubmit" | "Interrupt" | "PreModelSwitch" | "PostModelSwitch", _) | (_, "prompt") => 30.0,
        (_, "agent") => 60.0,
        _ => 600.0,
    }
}

/// What we know of a hook when we say whether it could work behind Claude.
struct Judged<'a> {
    event: &'a str,
    kind: &'a str,
    behind: bool,
    blocks: bool,
    /// Its command, as it is.
    words: String,
    /// What its script says, if there is one that we could read.
    script: Option<String>,
}

impl Judged<'_> {
    /// Whether its name or its command says that it checks or protects something.
    fn checks(&self) -> bool {
        static CHECKS: LazyLock<Regex> = LazyLock::new(|| {
            pattern(
                r"(?i)(guard|protect|secur|polic|approv|permission|deny|block|forbid|prevent|valid|verif|check|lint|audit|sandbox|secret|scan|clippy|\btests?\b|[_\-/]tests?\b|\btsc\b|pytest|jest|vitest)",
            )
        });
        CHECKS.is_match(&self.words)
    }

    fn judge(&self, can_block: bool) -> (Behind, String) {
        static DECIDES: LazyLock<Regex> = LazyLock::new(|| {
            pattern(
                r#"permissionDecision|updatedInput|["']decision["']|["']continue["']|["']behavior["']|\bexit[ (]+2\b"#,
            )
        });
        static TELLS: LazyLock<Regex> =
            LazyLock::new(|| pattern("additionalContext|hookSpecificOutput|systemMessage|updatedToolOutput"));
        static WRITES: LazyLock<Regex> =
            LazyLock::new(|| pattern(r"(?i)(\bfmt\b|format|prettier|rustfmt|gofmt|\bblack\b|--fix\b|--write\b)"));
        static WATCHES: LazyLock<Regex> = LazyLock::new(|| {
            pattern(r"(?i)(\blog(ger)?\b|[_\-/]log\b|notif|\bsay\b|afplay|osascript|telemetry|metrics|\brecord|>>)")
        });
        let say = |verdict, because: &str| (verdict, because.to_owned());
        if self.behind {
            return say(Behind::Already, "it has `async`");
        }
        if self.event == "PermissionRequest" {
            return say(Behind::Never, "it answers whether something may be done");
        }
        if self.event == "WorktreeCreate" {
            return say(Behind::Never, "Claude Code needs what it makes");
        }
        if self.blocks {
            return say(Behind::Never, "if it fails, it has to stop what was going to happen");
        }
        let everything = [self.words.as_str(), self.script.as_deref().unwrap_or_default()];
        if let Some(sign) = everything.iter().find_map(|text| DECIDES.find(text)) {
            let sign = sign.as_str().replace(['"', '\''], "");
            return (Behind::Never, format!("it can decide what happens: there is `{sign}` in it"));
        }
        if self.checks() {
            return say(Behind::Never, "it looks like a check, and its answer would come too late");
        }
        if can_block && ["prompt", "agent"].contains(&self.kind) {
            return say(Behind::Never, "a model decides there whether to go on");
        }
        if self.kind != "command" {
            return say(Behind::CanNot, "only hooks that run a program can have `async`");
        }
        if self.event == "Interrupt" {
            return say(Behind::CanNot, "`async` does nothing for this event");
        }
        let watches = WATCHES.is_match(&self.words);
        let read = self.script.is_some() || watches;
        if everything.iter().any(|text| TELLS.is_match(text)) {
            return say(Behind::Perhaps, "it tells something to Claude, that would come later");
        }
        if ["SessionStart", "UserPromptSubmit"].contains(&self.event) && !watches {
            return say(Behind::Perhaps, "what it prints goes to Claude, and it would come later");
        }
        if everything.iter().any(|text| WRITES.is_match(text)) {
            return say(Behind::Perhaps, "it changes files that Claude may be about to read");
        }
        match (read, can_block) {
            (true, _) => say(Behind::Could, "nothing in it decides, checks or answers"),
            (false, true) => say(Behind::Perhaps, "it could stop what Claude does, and we could not read what it does"),
            (false, false) => say(Behind::Perhaps, "we could not read what it does"),
        }
    }
}

/// The script that a command starts, if it is one. Nothing else that the command names is opened: it could be a key.
fn script(reader: &mut Reader<'_>, command: &str, arguments: &[String], root: Option<&Path>) -> Option<String> {
    const LARGEST: u64 = 256 << 10;
    let words = command.split_whitespace().chain(arguments.iter().map(String::as_str)).take(64);
    let paths: Vec<PathBuf> = words.filter_map(|word| script_path(reader.places, word, root)).collect();
    for path in paths {
        let Ok(about) = std::fs::metadata(&path) else { continue };
        let ending = path.extension().unwrap_or_default().to_string_lossy().into_owned();
        let named = ["sh", "bash", "zsh", "py", "js", "mjs", "cjs", "ts", "rb", "pl"].contains(&ending.as_str());
        let program = ending.is_empty() && about.permissions().mode() & 0o111 != 0;
        if !about.is_file() || about.len() > LARGEST || !(named || program) {
            continue;
        }
        let Some(bytes) = reader.bytes(&path, LARGEST) else { continue };
        if named || bytes.starts_with(b"#!") {
            return String::from_utf8(bytes).ok();
        }
    }
    None
}

fn script_path(places: &Places, word: &str, root: Option<&Path>) -> Option<PathBuf> {
    let word = word.trim_matches(['"', '\'', ';', '(', ')']).replace('"', "");
    if !word.contains('/') {
        return None;
    }
    let project = places.project.to_string_lossy();
    let home = places.home.to_string_lossy();
    let mut path = word;
    for (name, value) in [("CLAUDE_PROJECT_DIR", &project), ("HOME", &home)] {
        path = path.replace(&format!("${{{name}}}"), value).replace(&format!("${name}"), value);
    }
    if let Some(root) = root {
        path = path.replace("${CLAUDE_PLUGIN_ROOT}", &root.to_string_lossy());
        path = path.replace("$CLAUDE_PLUGIN_ROOT", &root.to_string_lossy());
    }
    (!path.contains('$')).then(|| places.resolve(&path, &places.project))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn judge(event: &str, words: &str, script: Option<&str>) -> Behind {
        let blocks = EVENTS.iter().find(|(name, _)| *name == event).unwrap().1;
        let what = Judged {
            event,
            kind: "command",
            behind: false,
            blocks: false,
            words: words.to_owned(),
            script: script.map(str::to_owned),
        };
        what.judge(blocks).0
    }

    #[test]
    fn what_protects_or_checks_never_goes_behind() {
        assert_eq!(judge("PreToolUse", "hooks/x.sh", Some("echo no >&2\nexit 2")), Behind::Never);
        assert_eq!(judge("PreToolUse", "hooks/x.py", Some("print({'permissionDecision': 'deny'})")), Behind::Never);
        assert_eq!(judge("PostToolUse", "cargo clippy", None), Behind::Never);
        assert_eq!(judge("Stop", "npm test", None), Behind::Never);
        assert_eq!(judge("PreToolUse", ".claude/block-rm.sh", None), Behind::Never);
        assert_eq!(judge("PermissionRequest", "log >> x", None), Behind::Never);
    }

    #[test]
    fn what_only_watches_could() {
        assert_eq!(judge("PostToolUse", "cat >> /tmp/uses", None), Behind::Could);
        assert_eq!(judge("PreToolUse", "hooks/x.sh", Some("cat > /dev/null")), Behind::Could);
        assert_eq!(judge("Notification", "osascript -e beep", None), Behind::Could);
    }

    #[test]
    fn a_person_looks_at_what_is_not_clear() {
        assert_eq!(judge("PreToolUse", "bin/thing", None), Behind::Perhaps);
        assert_eq!(judge("PostToolUse", "prettier --write x", None), Behind::Perhaps);
        assert_eq!(judge("SessionStart", "bin/hello", Some("echo hi")), Behind::Perhaps);
        assert_eq!(judge("Interrupt", "log x", None), Behind::CanNot);
    }

    #[test]
    fn each_event_has_its_limit() {
        assert_eq!(usual_limit("PreToolUse", "command"), 600.0);
        assert_eq!(usual_limit("UserPromptSubmit", "command"), 30.0);
        assert_eq!(usual_limit("Stop", "agent"), 60.0);
        assert_eq!(usual_limit("SessionEnd", "command"), 1.5);
    }
}
