//! What a skill or a plugin needs to work: programs, MCP servers and other plugins, and whether each one is there.
//!
//! Only what its files say in a place that is made for a program to read: `allowed-tools` and `hooks` in the heading of a
//! skill, and the hooks, the servers and the `dependencies` of a plugin. Nobody guesses from the words of a skill, and
//! they are never copied. Nothing is started to find out.

use crate::clean::{self, pattern};
use crate::heading::Heading;
use crate::hooks::handlers;
use crate::mcp::{Server, ServerState};
use crate::places::{Origin, Places};
use crate::plugins::Plugin;
use crate::skills::Skill;
use lab_core::Observed;
use regex::{Captures, Regex};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// How many needs of one thing are kept.
const MOST: usize = 100;
/// A command or a list that is longer than this is not read.
const LONGEST: usize = 16 << 10;
/// A name that is longer than this is none.
const LONGEST_NAME: usize = 160;

/// Something that has to be there for a skill or a plugin to work.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Need {
    /// What it is.
    pub kind: Kind,
    /// Its name, as the file writes it.
    pub name: String,
    /// Where the file names it, such as `allowed-tools`.
    pub named_in: String,
    /// Whether it is there.
    pub there: Observed<bool>,
    /// What else there is to say, such as why it does not count.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// What kind of thing is needed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// A program, in the `PATH` or in its own place.
    Program,
    /// An MCP server.
    Server,
    /// Another plugin.
    Plugin,
}

/// Where to look for the programs of one skill or of one plugin.
pub(crate) struct Around<'a> {
    pub places: &'a Places,
    /// The folder of the plugin.
    pub plugin: Option<&'a Path>,
    /// The folder of the skill.
    pub skill: Option<&'a Path>,
    /// The folders `bin` of the plugins that are on. Only the commands of Claude find what is there.
    pub bins: &'a [PathBuf],
}

/// What a skill needs.
pub(crate) fn of_skill(heading: &Heading, around: &Around<'_>) -> Vec<Need> {
    let mut all = Vec::new();
    for tool in allowed(heading.get("allowed-tools")) {
        if let Some(server) = tool.strip_prefix("mcp__") {
            let server = server.split_once("__").map_or(server, |(server, _)| server);
            add(&mut all, waits(Kind::Server, server, "allowed-tools"));
        } else if let Some(rule) = tool.strip_prefix("Bash(").and_then(|rule| rule.strip_suffix(')')) {
            // `git:*` is the old way to write `git *`.
            for name in programs(rule.strip_suffix(":*").unwrap_or(rule)) {
                add(&mut all, around.program(&name, "allowed-tools", around.bins));
            }
        }
    }
    if let Some(hooks) = heading.get("hooks") {
        of_hooks(&mut all, hooks, around);
    }
    all
}

/// What a plugin needs: its hooks, what starts its servers, and what its manifest says of other plugins.
pub(crate) fn of_plugin<'a>(
    manifest: &Value,
    hooks: impl Iterator<Item = &'a Value>,
    servers: impl Iterator<Item = &'a Map<String, Value>>,
    languages: impl Iterator<Item = &'a Map<String, Value>>,
    around: &Around<'_>,
) -> Vec<Need> {
    let mut all = Vec::new();
    hooks.for_each(|hooks| of_hooks(&mut all, hooks, around));
    let starts = servers.map(|all| ("MCP server", all)).chain(languages.map(|all| ("LSP server", all)));
    for (what, (name, entry)) in starts.flat_map(|(what, all)| all.iter().map(move |one| (what, one))) {
        // No shell reads this one: all of it is the program.
        if let Some(command) = entry.get("command").and_then(Value::as_str).filter(|command| is_name(command)) {
            add(&mut all, around.program(command, &format!("its {what} {}", clean::text(name)), &[]));
        }
    }
    for one in manifest.get("dependencies").and_then(Value::as_array).into_iter().flatten() {
        let word = |field: &str| one.get(field).and_then(Value::as_str);
        let Some(name) = one.as_str().or_else(|| word("name")).filter(|name| is_name(name)) else { continue };
        let name = word("marketplace").map_or_else(|| name.to_owned(), |market| format!("{name}@{market}"));
        let mut need = waits(Kind::Plugin, &name, "dependencies");
        need.note =
            word("version").map(|version| format!("it asks for {}, and nobody compared that", clean::text(version)));
        add(&mut all, need);
    }
    all
}

fn of_hooks(all: &mut Vec<Need>, hooks: &Value, around: &Around<'_>) {
    for (event, _, handler) in handlers(hooks) {
        let word = |field: &str| handler.get(field).and_then(Value::as_str);
        let named_in = format!("a hook of {}", clean::text(event));
        match word("type").unwrap_or("command") {
            "mcp_tool" => {
                if let Some(server) = word("server").filter(|server| is_name(server)) {
                    add(all, waits(Kind::Server, server, &named_in));
                }
            }
            "command" if word("shell").is_none_or(|shell| shell == "bash") => {
                let command = word("command").unwrap_or_default();
                // With arguments of its own there is no shell.
                let names = if handler.get("args").is_some_and(Value::is_array) {
                    Some(command).filter(|command| is_name(command)).map(str::to_owned).into_iter().collect()
                } else {
                    programs(command)
                };
                for name in names {
                    add(all, around.program(&name, &named_in, &[]));
                }
            }
            _ => {}
        }
    }
}

/// One that waits for [`settle`], because what it needs is not read yet.
fn waits(kind: Kind, name: &str, named_in: &str) -> Need {
    let there = Observed::unknown("nobody has looked");
    Need { kind, name: clean::text(name), named_in: named_in.to_owned(), there, note: None }
}

fn add(all: &mut Vec<Need>, need: Need) {
    let same = |one: &Need| (one.kind, &one.name, &one.named_in) == (need.kind, &need.name, &need.named_in);
    if all.len() < MOST && !all.iter().any(same) {
        all.push(need);
    }
}

fn is_name(text: &str) -> bool {
    let long = text.chars().count() > LONGEST_NAME;
    !text.trim().is_empty() && !long && !text.contains(['*', '?', '\\']) && !text.chars().any(char::is_control)
}

impl Around<'_> {
    fn program(&self, name: &str, named_in: &str, more: &[PathBuf]) -> Need {
        let (there, note) = self.look_for(name, more);
        Need {
            kind: Kind::Program,
            name: clean::text(name),
            named_in: named_in.to_owned(),
            there,
            note: note.map(str::to_owned),
        }
    }

    fn look_for(&self, name: &str, more: &[PathBuf]) -> (Observed<bool>, Option<&'static str>) {
        let whole = self.expand(name);
        if whole.contains('$') {
            return (Observed::unknown("its place depends on a variable that we do not know"), None);
        }
        if whole.contains('/') {
            let path = match whole.strip_prefix("~/") {
                Some(rest) => self.places.home.join(rest),
                None => self.places.project.join(&whole),
            };
            return match std::fs::metadata(&path) {
                Ok(about) if about.is_file() && about.permissions().mode() & 0o111 != 0 => {
                    (Observed::Known(true), None)
                }
                Ok(about) if about.is_file() => (Observed::Known(false), Some("nobody may execute it")),
                Ok(_) => (Observed::Known(false), Some("it is no file")),
                Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => (Observed::Known(false), None),
                Err(_) => (Observed::unknown("its place cannot be looked at"), None),
            };
        }
        let Some(path) = self.places.environment.get("PATH").filter(|path| !path.is_empty()) else {
            return (Observed::unknown("there is no PATH that says where to look"), None);
        };
        let runs = |folder: PathBuf| {
            let about = std::fs::metadata(folder.join(&whole));
            about.is_ok_and(|about| about.is_file() && about.permissions().mode() & 0o111 != 0)
        };
        let found = std::env::split_paths(path).chain(more.iter().cloned()).any(runs);
        (Observed::Known(found), (!found).then_some("it is not in the PATH"))
    }

    /// The variables that Claude Code gives, with what they are here. The others stay.
    fn expand(&self, name: &str) -> String {
        static VARIABLE: LazyLock<Regex> = LazyLock::new(|| pattern(r"\$\{(\w+)\}|\$(\w+)"));
        let instead = |found: &Captures<'_>| {
            let folder = match found.get(1).or_else(|| found.get(2)).map_or("", |name| name.as_str()) {
                "CLAUDE_PLUGIN_ROOT" => self.plugin,
                "CLAUDE_SKILL_DIR" => self.skill,
                "CLAUDE_PROJECT_DIR" => Some(self.places.root.as_deref().unwrap_or(&self.places.project)),
                "HOME" => Some(self.places.home.as_path()),
                _ => None,
            };
            folder.map_or_else(|| found[0].to_owned(), |folder| folder.display().to_string())
        };
        VARIABLE.replace_all(name, instead).into_owned()
    }
}

/// The tools in `allowed-tools`: a list, or a text with spaces or commas between them. Those inside of brackets or of
/// quotes do not cut.
fn allowed(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(all)) => all.iter().filter_map(Value::as_str).map(|one| one.trim().to_owned()).collect(),
        Some(Value::String(text)) if text.len() <= LONGEST => {
            let (mut depth, mut quote, mut escaped) = (0_u32, None, false);
            let cut = |one: char| {
                if std::mem::take(&mut escaped) {
                    return false;
                }
                match (quote, one) {
                    (_, '\\') if depth > 0 => escaped = true,
                    (Some(open), _) if open == one => quote = None,
                    (Some(_), _) => {}
                    (None, '"' | '\'') if depth > 0 => quote = Some(one),
                    (None, '(') => depth += 1,
                    (None, ')') => depth = depth.saturating_sub(1),
                    _ => return depth == 0 && (one == ',' || one.is_whitespace()),
                }
                false
            };
            text.split(cut).filter(|one| !one.is_empty()).map(str::to_owned).collect()
        }
        _ => Vec::new(),
    }
}

/// What a shell does by itself.
const BUILTINS: [&str; 42] = [
    ".", ":", "[", "alias", "bg", "break", "cd", "continue", "declare", "done", "echo", "esac", "eval", "exit",
    "export", "false", "fg", "fi", "getopts", "hash", "jobs", "kill", "let", "local", "popd", "printf", "pushd", "pwd",
    "read", "readonly", "return", "set", "shift", "source", "test", "trap", "true", "type", "ulimit", "unset", "wait",
    "}",
];
/// Words with a command after them.
const BEFORE: [&str; 13] =
    ["!", "builtin", "command", "do", "elif", "else", "exec", "if", "then", "time", "until", "while", "{"];

/// A word of a command, or what is between two commands.
enum Token {
    Word(String),
    End,
}

/// The programs that a command names: the first word of each of its parts. It is read until the first thing that only a
/// shell could work out, such as `$(…)`, and nothing is guessed after that.
fn programs(command: &str) -> Vec<String> {
    static ASSIGNED: LazyLock<Regex> = LazyLock::new(|| pattern(r"^[A-Za-z_]\w*\+?="));
    let mut all = Vec::new();
    // Whether the next word is a command.
    let mut first = true;
    let mut after = false;
    for token in tokens(command) {
        let Token::Word(word) = token else {
            (first, after) = (true, false);
            continue;
        };
        if !first || ASSIGNED.is_match(&word) {
            continue;
        }
        if BEFORE.contains(&word.as_str()) {
            after = true;
            continue;
        }
        if ["[[", "case", "function"].contains(&word.as_str()) {
            break;
        }
        first = false;
        // `command -v x` asks whether it is there, and does not need it.
        let option = after && word.starts_with('-');
        if !option && word != "for" && !BUILTINS.contains(&word.as_str()) && !word.starts_with('-') && is_name(&word) {
            all.push(word);
        }
    }
    all
}

/// Ends a word, if there is one. The name of a file after `>` is dropped.
fn close(all: &mut Vec<Token>, word: &mut Option<String>, file: &mut bool) {
    if let Some(word) = word.take()
        && !std::mem::take(file)
    {
        all.push(Token::Word(word));
    }
}

fn tokens(command: &str) -> Vec<Token> {
    let mut all = Vec::new();
    if command.len() > LONGEST {
        return all;
    }
    let mut chars = command.chars().peekable();
    // A word can be empty, if it is in quotes. The one after `>` is a file.
    let mut word: Option<String> = None;
    let mut file = false;
    while let Some(one) = chars.next() {
        let next = chars.peek().copied();
        match one {
            '`' => return all,
            '$' if next == Some('(') => return all,
            '\\' => match chars.next() {
                Some('\n') | None => {}
                Some(escaped) => word.get_or_insert_default().push(escaped),
            },
            '\'' => {
                let word = word.get_or_insert_default();
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(one) => word.push(one),
                        None => return all,
                    }
                }
            }
            '"' => {
                let word = word.get_or_insert_default();
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') => word.extend(chars.next()),
                        Some('$') if chars.peek() == Some(&'(') => return all,
                        Some('`') | None => return all,
                        Some(one) => word.push(one),
                    }
                }
            }
            '#' if word.is_none() => {
                while chars.peek().is_some_and(|one| *one != '\n') {
                    chars.next();
                }
            }
            '>' | '<' => {
                // The number before it is not a word: `2>&1`.
                if word.as_ref().is_some_and(|word| word.bytes().all(|one| one.is_ascii_digit())) {
                    word = None;
                }
                close(&mut all, &mut word, &mut file);
                if next == Some('(') || (one == '<' && next == Some('<')) {
                    return all;
                }
                if matches!(next, Some('>' | '&' | '|')) {
                    chars.next();
                }
                file = true;
            }
            '&' if next == Some('>') => close(&mut all, &mut word, &mut file),
            // With a word before it, a function begins.
            '(' if word.is_some() => return all,
            '|' | '&' | ';' | '\n' | '(' | ')' => {
                close(&mut all, &mut word, &mut file);
                file = false;
                all.push(Token::End);
            }
            one if one.is_whitespace() => close(&mut all, &mut word, &mut file),
            one => word.get_or_insert_default().push(one),
        }
    }
    close(&mut all, &mut word, &mut file);
    all
}

/// Says of each server and of each plugin that somebody needs whether it is there, now that all of them are read.
pub(crate) fn settle(skills: &mut [Skill], plugins: &mut [Plugin], servers: &[Server]) {
    let states: Vec<(String, bool)> = plugins.iter().map(|one| (one.id.clone(), one.on)).collect();
    for skill in skills {
        let owner = if let Origin::Plugin(name) = &skill.from { Some(name.clone()) } else { None };
        skill.needs.iter_mut().for_each(|need| settled(need, owner.as_deref(), None, &states, servers));
    }
    for plugin in plugins {
        let (name, market) = plugin
            .id
            .split_once('@')
            .map_or((plugin.id.clone(), None), |(name, market)| (name.to_owned(), Some(market.to_owned())));
        for need in &mut plugin.needs {
            settled(need, Some(&name), market.as_deref(), &states, servers);
        }
    }
}

fn settled(need: &mut Need, owner: Option<&str>, market: Option<&str>, plugins: &[(String, bool)], servers: &[Server]) {
    let mut say = |there: bool, why: Option<String>| {
        need.there = Observed::Known(there);
        need.note = why.or_else(|| need.note.take());
    };
    match need.kind {
        Kind::Program => {}
        Kind::Plugin => {
            // Without its marketplace, it is from the same one.
            let id = match market.filter(|_| !need.name.contains('@')) {
                Some(market) => format!("{}@{market}", need.name),
                None => need.name.clone(),
            };
            match plugins.iter().find(|(other, _)| *other == id) {
                Some((_, true)) => say(true, None),
                Some((_, false)) => say(false, Some("it is off, or its files are not there".to_owned())),
                None => say(false, Some("it is not installed for this project".to_owned())),
            }
        }
        Kind::Server => {
            let wanted = as_in_tools(&need.name);
            let named = |one: &&Server| tool_name(one) == wanted;
            // One that is on, before another of the same name that is not.
            let mut found: Vec<&Server> = servers.iter().filter(named).collect();
            found.sort_by_key(|one| one.state != ServerState::On);
            if let Some(server) = found.first() {
                match &server.state {
                    ServerState::On => say(true, None),
                    ServerState::Waiting(why) | ServerState::Off(why) => say(false, Some(why.clone())),
                }
            } else if let Some(own) = servers.iter().find(|one| {
                matches!(&one.from, Origin::Plugin(plugin) if Some(plugin.as_str()) == owner)
                    && as_in_tools(&one.name) == wanted
            }) {
                let why = format!("the plugin has one with that name, and its tools call it `{}`", tool_name(own));
                need.there = Observed::Unknown(why);
            } else if wanted.starts_with("claude_ai_") {
                need.there = Observed::unknown("it is a connector of the account, and no file says which there are");
            } else {
                say(false, Some("no file that we read configures it".to_owned()));
            }
        }
    }
}

/// The name of a server in the names of its tools.
fn tool_name(server: &Server) -> String {
    match &server.from {
        Origin::Plugin(plugin) => as_in_tools(&format!("plugin_{plugin}_{}", server.name)),
        _ => as_in_tools(&server.name),
    }
}

/// How Claude Code writes a name in that of a tool.
fn as_in_tools(name: &str) -> String {
    name.chars().map(|one| if one.is_ascii_alphanumeric() || one == '-' || one == '_' { one } else { '_' }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_command_names_its_programs() {
        for (command, expected) in [
            ("jq -r .x", &["jq"][..]),
            ("A=1 B='two words' node x.js && npx y | tee log; git status", &["node", "npx", "tee", "git"]),
            ("cat >> /tmp/log 2>&1", &["cat"]),
            ("2>/dev/null make &>out &", &["make"]),
            ("> out sort", &["sort"]),
            ("cat < in > out || rg x", &["cat", "rg"]),
            ("if [ -f a ]; then prettier a; else exit 1; fi", &["prettier"]),
            ("while read -r x; do wc \"$x\"; done", &["wc"]),
            ("for x in a b; do sed p; done", &["sed"]),
            ("(cd a && make) && exec cargo test", &["make", "cargo"]),
            ("command -v jq && jq .", &["jq"]),
            ("! grep -q x", &["grep"]),
            ("{ a; b; }", &["a", "b"]),
            ("# a comment\nls # another; no\nrm x", &["ls", "rm"]),
            ("\"${CLAUDE_PLUGIN_ROOT}\"/a.sh now", &["${CLAUDE_PLUGIN_ROOT}/a.sh"]),
            ("two\\\n words", &["two"]),
            ("echo 'a; b' \"c | d\" \\; e", &[]),
            // Only a shell knows what comes after these.
            ("one; X=$(two) three", &["one"]),
            ("one `two`; three", &["one"]),
            ("cat <<END\nwords of nobody\nEND", &["cat"]),
            ("f() { x; }; f", &[]),
            ("one; case $x in a) b;; esac", &["one"]),
            ("[[ -n a && b ]] && c", &[]),
            ("one 'never closed", &["one"]),
            ("*", &[]),
            ("", &[]),
        ] {
            assert_eq!(programs(command), expected, "{command}");
        }
        assert!(programs(&"a;".repeat(LONGEST)).is_empty());
    }

    #[test]
    fn the_tools_are_cut_where_they_end() {
        let text = "Read Grep, Bash(git add *) Bash(\"${CLAUDE_SKILL_DIR}/a (b).sh\" *),mcp__x__y";
        let expected = ["Read", "Grep", "Bash(git add *)", "Bash(\"${CLAUDE_SKILL_DIR}/a (b).sh\" *)", "mcp__x__y"];
        assert_eq!(allowed(Some(&json!(text))), expected);
        assert_eq!(allowed(Some(&json!(["Read", " Bash(a, b) ", 3]))), ["Read", "Bash(a, b)"]);
        assert!(
            allowed(Some(&json!("("))).len() == 1 && allowed(Some(&json!(3))).is_empty() && allowed(None).is_empty()
        );
    }
}
