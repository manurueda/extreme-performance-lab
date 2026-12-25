//! Which Claude Code there is, how it got there and which version it is.

use crate::ask::ask;
use crate::places::Places;
use crate::settings::Settings;
use crate::{clean, known};
use lab_core::Observed;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};

/// One Claude Code of this computer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Installation {
    /// Where the command is.
    pub command: String,
    /// The file that runs in the end.
    pub program: String,
    /// Whether it is the one that starts when somebody writes `claude`.
    pub first: bool,
    /// How it got there.
    pub method: Method,
    /// Its version.
    pub version: Observed<String>,
    /// Whether it changes by itself. Then two runs can have two versions.
    pub updates_itself: bool,
}

/// What the Claude Code that starts tells in `claude --help`. Its documentation says that this is not every option.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Options {
    /// Its options and commands, such as `--model` and `mcp`.
    pub names: Vec<String>,
    /// Those that [the one that we know](crate::inventory::DOCUMENTED) did not tell.
    pub new: Vec<String>,
    /// Those that the one that we know told, and this one does not.
    pub gone: Vec<String>,
}

/// How Claude Code got there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Method {
    /// With its own installer.
    Native,
    /// With npm, or something like it.
    Npm,
    /// With Homebrew.
    Homebrew,
    /// With the packages of the system.
    System,
    /// Its place says nothing.
    Unknown,
}

/// Why nobody knows what it can be asked for, when nobody asked.
pub(crate) fn nobody_asked() -> Observed<Options> {
    Observed::unknown("nobody asked with --help")
}

/// All of them, in the order of the `PATH`, and what the first one can be asked for. One that cannot say its version by
/// its place is asked for it.
pub(crate) fn read(places: &Places, settings: &Settings) -> (Vec<Installation>, Observed<Options>) {
    let path = places.environment.get("PATH").map(String::as_str).unwrap_or_default();
    let folders = std::env::split_paths(path).filter(|folder| folder.is_absolute());
    let commands = folders.map(|folder| (folder.join("claude"), true));
    // The usual place of the installer, even if nobody has it in the PATH.
    let usual = (places.home.join(".local/bin/claude"), false);
    let still = settings.switched("DISABLE_AUTOUPDATER") || settings.switched("DISABLE_UPDATES");
    let mut seen = BTreeSet::new();
    let mut all = Vec::new();
    let mut options = Observed::unknown("there is no `claude` in the PATH");
    for (command, on_path) in commands.chain([usual]) {
        let Ok(program) = std::fs::canonicalize(&command) else { continue };
        if !program.is_file() || !seen.insert(command.clone()) || all.len() == 8 {
            continue;
        }
        let first = on_path && all.is_empty();
        if first {
            options = ask_options(&program, places);
        }
        let (method, version) = place(&program);
        all.push(Installation {
            command: places.show(&command),
            program: places.show(&program),
            first,
            method,
            version: version.map_or_else(|| ask_version(&program, places), Observed::Known),
            updates_itself: method == Method::Native && !still,
        });
    }
    (all, options)
}

/// What the place of a program says about it.
fn place(program: &Path) -> (Method, Option<String>) {
    let parts: Vec<_> = program.iter().map(|part| part.to_string_lossy()).collect();
    let after = |names: &[&str]| {
        let at =
            parts.windows(names.len()).position(|window| window.iter().zip(names).all(|(one, name)| one == name))?;
        parts.get(at + names.len()).map(|part| part.to_string())
    };
    if let Some(version) = after(&["claude", "versions"]) {
        return (Method::Native, number(&version));
    }
    if parts.iter().any(|part| part == "node_modules") {
        return (Method::Npm, package(program));
    }
    for name in ["claude-code", "claude-code@latest"] {
        if let Some(version) = after(&["Caskroom", name]) {
            return (Method::Homebrew, number(&version));
        }
    }
    let system = ["/usr/bin", "/usr/lib", "/usr/share", "/opt/claude-code"];
    if system.iter().any(|folder| program.starts_with(folder)) {
        return (Method::System, None);
    }
    (Method::Unknown, None)
}

/// The version in the `package.json` of the package that the program is in.
fn package(program: &Path) -> Option<String> {
    let own =
        |folder: &PathBuf| folder.file_name().is_some_and(|name| name.to_string_lossy().starts_with("claude-code"));
    let folder = program.ancestors().map(Path::to_owned).find(own)?;
    let mut text = String::new();
    std::fs::File::open(folder.join("package.json")).ok()?.take(1 << 20).read_to_string(&mut text).ok()?;
    number(serde_json::from_str::<Value>(&text).ok()?.get("version")?.as_str()?)
}

/// The text, if it is a version.
fn number(text: &str) -> Option<String> {
    let fine = text.len() < 40
        && text.starts_with(|one: char| one.is_ascii_digit())
        && text.contains('.')
        && text.chars().all(|one| one.is_ascii_alphanumeric() || ['.', '-', '+'].contains(&one));
    fine.then(|| clean::text(text))
}

/// `claude --version` prints `2.1.358 (Claude Code)`, and asks nobody anything.
fn ask_version(program: &Path, places: &Places) -> Observed<String> {
    match ask(program, &["--version"], places) {
        Ok(said) => {
            let said = String::from_utf8_lossy(&said);
            let version = said.split_whitespace().next().and_then(number);
            Observed::from_option(version, "what it answers to --version is not a version")
        }
        Err(problem) => Observed::unknown(format!("it was asked with --version, and {problem}")),
    }
}

/// `claude --help` asks nobody anything either, and leaves no file.
fn ask_options(program: &Path, places: &Places) -> Observed<Options> {
    let names = match ask(program, &["--help"], places) {
        Ok(said) => told(&String::from_utf8_lossy(&said)),
        Err(problem) => return Observed::unknown(format!("it was asked with --help, and {problem}")),
    };
    if names.is_empty() {
        return Observed::unknown("what it answers to --help has no options");
    }
    let new = names.iter().filter(|name| !known::OPTIONS.contains(&name.as_str())).cloned().collect();
    let gone = known::OPTIONS.iter().filter(|name| !names.iter().any(|one| one == *name));
    Observed::Known(Options { new, gone: gone.map(|name| (*name).to_owned()).collect(), names })
}

/// The options and the commands in a text of help. Each one begins a line with two spaces in front of it, and what
/// explains it has more.
fn told(help: &str) -> Vec<String> {
    let mut part = "";
    let mut names = BTreeSet::new();
    for line in help.lines() {
        if line.starts_with(|first: char| !first.is_whitespace()) {
            part = line;
        }
        let Some(line) = line.strip_prefix("  ").filter(|line| !line.starts_with(' ')) else { continue };
        let words = line.split_whitespace();
        match part {
            // `-c, --continue  What it does`
            "Options:" => names.extend(
                words
                    .take_while(|word| word.starts_with('-'))
                    .map(|word| word.trim_end_matches(','))
                    .filter(|word| word.starts_with("--")),
            ),
            // `stop|kill <id>  What it does`
            "Commands:" => names.extend(words.take(1).flat_map(|word| word.split('|'))),
            _ => {}
        }
    }
    let fine = |name: &&str| name.len() < 60 && name.chars().all(|one| one.is_ascii_alphanumeric() || one == '-');
    names.into_iter().filter(fine).map(clean::text).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_help_says_what_it_can_be_asked_for() {
        let help = "Usage: claude [options] [command] [prompt]\n\nClaude Code - use -p/--print for\nother output\n\n\
                    Arguments:\n  prompt            Your prompt\n\n\
                    Options:\n  --add-dir <directories...>  More directories\n\
                    \x20                             --not-this one\n\
                    \x20 --allowedTools, --allowed-tools <tools...>\n      Comma or space-separated --nor-this\n\
                    \x20 -c, --continue              Continue\n  -x                Without a long name\n\n\
                    Commands:\n  agents [options]  Manage them\n  stop|kill <id>    Stop it\n";
        assert_eq!(
            told(help),
            ["--add-dir", "--allowed-tools", "--allowedTools", "--continue", "agents", "kill", "stop"]
        );
        assert!(told("2.1.358 (Claude Code)\n").is_empty());
    }

    #[test]
    fn the_place_says_the_method_and_the_version() {
        let of = |path: &str| place(Path::new(path));
        let known = |method, version: &str| (method, Some(version.to_owned()));
        assert_eq!(of("/h/.local/share/claude/versions/2.1.358"), known(Method::Native, "2.1.358"));
        assert_eq!(of("/opt/homebrew/Caskroom/claude-code/2.1.300/claude"), known(Method::Homebrew, "2.1.300"));
        assert_eq!(of("/usr/bin/claude"), (Method::System, None));
        assert_eq!(of("/h/bin/claude"), (Method::Unknown, None));
        assert_eq!(number("sk-not-a-version"), None);
        assert_eq!(number("2.1"), Some("2.1".to_owned()));
    }
}
