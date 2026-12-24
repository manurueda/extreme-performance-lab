//! The instructions: `CLAUDE.md` with what it imports, the rules, `AGENTS.md` and the memory that Claude keeps.

use crate::heading::Heading;
use crate::places::{MOST, Origin, Reader};
use crate::settings::Settings;
use crate::{glob, markdown};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// How many files an import can go through.
const HOPS: usize = 4;
/// What is loaded of the index of the memory: this many lines, or this many bytes, whichever comes first.
const INDEX: (usize, usize) = (200, 25 << 10);
/// From here on Claude Code warns of a file, with a window of 200,000 tokens.
const LARGE: usize = 40_000;

/// A file with instructions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Instructions {
    /// Where it is.
    pub file: String,
    /// Whose it is.
    pub from: Origin,
    /// What it is.
    pub kind: Kind,
    /// When Claude gets it.
    pub when: When,
    /// How large it is.
    pub bytes: u64,
    /// How much of it Claude gets, without its heading and its comments.
    pub sent_bytes: u64,
    /// How many lines it has.
    pub lines: usize,
    /// For which files a rule is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<String>,
    /// Which file imports it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub imported_by: Option<String>,
    /// What else there is to say about it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// What a file with instructions is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// A `CLAUDE.md` or `CLAUDE.local.md`.
    ClaudeMd,
    /// An `AGENTS.md`.
    AgentsMd,
    /// A rule.
    Rule,
    /// Something that another one imports.
    Import,
    /// What Claude writes down for itself.
    Memory,
}

/// When Claude gets something.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum When {
    /// At the start of every session.
    Start,
    /// When it is needed, and this is when.
    Needed(String),
    /// Never, for this reason.
    Never(String),
    /// The documentation that we have does not say.
    Unknown(String),
}

/// The words of a file, for whoever compares them. They stay inside of this program.
pub(crate) struct Text {
    pub path: PathBuf,
    pub from: Origin,
    pub when: When,
    /// What it is: one of the instructions, or a skill, a command, an agent.
    pub what: &'static str,
    pub content: String,
}

struct Loader<'a, 'b> {
    reader: &'a mut Reader<'b>,
    excluded: Vec<String>,
    seen: BTreeSet<PathBuf>,
    all: Vec<Instructions>,
    texts: Vec<Text>,
    /// Whether the user has accepted imports from outside of the project. It is in `~/.claude.json`, and no page of the
    /// documentation says so.
    outside: Option<bool>,
}

/// All of them, in the order in which Claude gets them.
pub(crate) fn read(
    reader: &mut Reader<'_>,
    settings: &Settings,
    project: Option<&Value>,
) -> (Vec<Instructions>, Vec<Text>) {
    let places = reader.places;
    let outside = project.and_then(|project| project.get("hasClaudeMdExternalIncludesApproved")?.as_bool());
    let excluded = settings.texts(&["claudeMdExcludes"]);
    let mut loader = Loader { reader, excluded, seen: BTreeSet::new(), all: Vec::new(), texts: Vec::new(), outside };

    loader.file(&places.managed.join("CLAUDE.md"), Origin::Managed, Kind::ClaudeMd, When::Start);
    if let Some(text) = settings.text(&["claudeMd"]) {
        loader.all.push(Instructions {
            file: "the key `claudeMd` of the managed settings".to_owned(),
            from: Origin::Managed,
            kind: Kind::ClaudeMd,
            when: When::Start,
            bytes: text.len() as u64,
            sent_bytes: text.len() as u64,
            lines: text.lines().count(),
            paths: Vec::new(),
            imported_by: None,
            notes: Vec::new(),
        });
    }

    // Which of the files of a project count is one more setting, that belongs to a plugin of Claude Code itself.
    let option = |plugin: &str| settings.value(&["pluginConfigs", plugin, "options", "instructionFiles"]);
    let which = option("cc-plugin-agents-md@builtin").or_else(|| option("agents-md@builtin"));
    let which = which.and_then(|which| which.as_str().map(str::to_owned));
    let which = which.as_deref().unwrap_or("claude-md-or-agents-md");
    if which == "managed-only" {
        let project = places.project.clone();
        loader.reader.problem(&project, "a setting says that only the instructions of an organisation count");
        return (loader.all, loader.texts);
    }

    let user = places.config.join("CLAUDE.md");
    loader.file(&user, Origin::User, Kind::ClaudeMd, When::Start);
    loader.rules(&places.config.join("rules"), Origin::User, None);

    let above = places.above();
    let ours = ["CLAUDE.md", ".claude/CLAUDE.md", "CLAUDE.local.md"];
    let any =
        above.iter().flat_map(|folder| ours.map(|name| folder.join(name))).any(|path| path != user && path.is_file());
    let agents = match which {
        "claude-md" => false,
        "claude-md-and-agents-md" => true,
        _ => !any,
    };
    for folder in &above {
        loader.file(&folder.join("CLAUDE.md"), Origin::Project, Kind::ClaudeMd, When::Start);
        loader.file(&folder.join(".claude/CLAUDE.md"), Origin::Project, Kind::ClaudeMd, When::Start);
        let when =
            if agents { When::Start } else { When::Never("there is a CLAUDE.md, and that one counts".to_owned()) };
        loader.file(&folder.join("AGENTS.md"), Origin::Project, Kind::AgentsMd, when);
        loader.file(&folder.join("CLAUDE.local.md"), Origin::Local, Kind::ClaudeMd, When::Start);
        if *folder != places.project {
            let when = When::Unknown("the rules of a folder above the project".to_owned());
            loader.rules(&folder.join(".claude/rules"), Origin::Project, Some(when));
        }
    }
    loader.rules(&places.project.join(".claude/rules"), Origin::Project, None);
    loader.memory(settings);

    for folder in loader.reader.nested() {
        let when = When::Needed(format!("Claude touches a file in {}", places.show(&folder)));
        let has = folder.join("CLAUDE.md").is_file();
        loader.file(&folder.join("CLAUDE.md"), Origin::Project, Kind::ClaudeMd, when.clone());
        loader.file(&folder.join("CLAUDE.local.md"), Origin::Local, Kind::ClaudeMd, when.clone());
        if !has && which != "claude-md" {
            loader.file(&folder.join("AGENTS.md"), Origin::Project, Kind::AgentsMd, when.clone());
        }
        loader.rules(&folder.join(".claude/rules"), Origin::Project, Some(when));
    }
    (loader.all, loader.texts)
}

impl Loader<'_, '_> {
    fn file(&mut self, path: &Path, from: Origin, kind: Kind, when: When) {
        self.load(path, from, kind, when, None, 0);
    }

    fn rules(&mut self, folder: &Path, from: Origin, when: Option<When>) {
        for path in self.reader.tree(folder, "md") {
            self.file(&path, from.clone(), Kind::Rule, when.clone().unwrap_or(When::Start));
        }
    }

    fn load(&mut self, path: &Path, from: Origin, kind: Kind, when: When, parent: Option<&Path>, hop: usize) {
        let Ok(real) = std::fs::canonicalize(path) else { return };
        // A file that is there twice, by two names, is loaded once.
        if !real.is_file() || !self.seen.insert(real.clone()) {
            return;
        }
        let places = self.reader.places;
        let mut one = Instructions {
            file: places.show(path),
            from: from.clone(),
            kind,
            when,
            bytes: 0,
            sent_bytes: 0,
            lines: 0,
            paths: Vec::new(),
            imported_by: parent.map(|parent| places.show(parent)),
            notes: Vec::new(),
        };
        let size = std::fs::metadata(&real).map_or(0, |about| about.len());
        let Some(text) = (size <= MOST).then(|| self.reader.text(path)).flatten() else {
            one.bytes = size;
            one.when = When::Never(if size > MOST { "it has more than 4 MiB" } else { "it cannot be read" }.to_owned());
            self.all.push(one);
            return;
        };
        let heading = Heading::of(&text);
        one.bytes = size;
        one.sent_bytes = markdown::sent_bytes(&text);
        one.lines = text.lines().count();
        if kind == Kind::Rule {
            one.paths = heading.list("paths");
            one.notes.extend(heading.problem.map(str::to_owned));
            if !one.paths.is_empty() && matches!(one.when, When::Start | When::Needed(_)) {
                one.when = When::Needed("Claude touches a file that its `paths` name".to_owned());
            }
        }
        if from != Origin::Managed {
            let names = [path, &real].map(|path| path.to_string_lossy().into_owned());
            if names.iter().any(|name| glob::any(&self.excluded, name)) {
                one.when = When::Never("`claudeMdExcludes` leaves it out".to_owned());
            }
        }
        if text.chars().count() > LARGE {
            one.notes.push(format!("it has more than {LARGE} characters, and Claude Code warns of that"));
        } else if kind == Kind::ClaudeMd && one.lines > 200 {
            one.notes.push("the documentation advises less than 200 lines".to_owned());
        }
        // What is outside of the project needs a yes, unless the user or an organisation is who imports it.
        let inside =
            real.starts_with(&places.project) || places.root.as_ref().is_some_and(|root| real.starts_with(root));
        if parent.is_some() && matches!(from, Origin::Project | Origin::Local) && !inside {
            match self.outside {
                Some(true) => one.notes.push("it is outside of the project, and was accepted".to_owned()),
                _ if one.when == When::Start => {
                    one.when = When::Unknown("it is outside of the project, and somebody has to accept it".to_owned());
                }
                _ => {}
            }
        }
        let when = one.when.clone();
        self.all.push(one);
        self.texts.push(Text {
            path: path.to_owned(),
            from: from.clone(),
            when: when.clone(),
            what: "instructions",
            content: text.clone(),
        });
        if hop == HOPS || matches!(when, When::Never(_)) {
            return;
        }
        let folder = path.parent().unwrap_or(path);
        for (_, written) in markdown::imports(&text) {
            let target = existing(&places.resolve(&written, folder));
            if let Some(target) = target {
                self.load(&target, from.clone(), Kind::Import, when.clone(), Some(path), hop + 1);
            }
        }
    }

    /// What Claude wrote down itself: an index that is loaded, and files that wait.
    fn memory(&mut self, settings: &Settings) {
        let places = self.reader.places;
        let folder = match settings.text(&["autoMemoryDirectory"]) {
            Some(said) => places.resolve(&said, &places.project),
            None => places.config.join("projects").join(places.project_key()).join("memory"),
        };
        let off = settings.flag(&["autoMemoryEnabled"]) == Some(false);
        for path in self.reader.tree(&folder, "md") {
            let index = path == folder.join("MEMORY.md");
            let when = if off {
                When::Never("`autoMemoryEnabled` is off".to_owned())
            } else if index {
                When::Start
            } else {
                When::Needed("Claude reads it".to_owned())
            };
            let Some(text) = self.reader.text(&path) else { continue };
            let loaded = if index { head(&text) } else { text.len() };
            let mut notes = Vec::new();
            if loaded < text.len() {
                notes.push(format!("only its first {} lines or {} bytes are loaded", INDEX.0, INDEX.1));
            }
            self.all.push(Instructions {
                file: places.show(&path),
                from: Origin::User,
                kind: Kind::Memory,
                when: when.clone(),
                bytes: text.len() as u64,
                sent_bytes: loaded as u64,
                lines: text.lines().count(),
                paths: Vec::new(),
                imported_by: None,
                notes,
            });
            if index {
                self.texts.push(Text { path, from: Origin::User, when, what: "memory", content: text });
            }
        }
    }
}

/// How many bytes of the index are loaded.
fn head(text: &str) -> usize {
    let lines: usize = text.split_inclusive('\n').take(INDEX.0).map(str::len).sum();
    lines.min(INDEX.1)
}

/// The file that somebody means. A point or a comma after its name is of the sentence.
fn existing(path: &Path) -> Option<PathBuf> {
    let text = path.to_str()?;
    let shorter = Path::new(text.trim_end_matches(['.', ',', ';', ':', ')', '!', '?']));
    let found = [path, shorter].into_iter().find(|path| path.is_file())?;
    // `a/../b.md` is `b.md`, and that is how it is shown.
    let turns = found.components().any(|part| part == std::path::Component::ParentDir);
    if turns { std::fs::canonicalize(found).ok() } else { Some(found.to_owned()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_index_of_the_memory_is_cut_by_lines_or_by_bytes() {
        assert_eq!(head(&"ab\n".repeat(300)), 600);
        assert_eq!(head(&format!("{}\n", "x".repeat(100)).repeat(300)), 200 * 101);
        assert_eq!(head(&format!("{}\n", "x".repeat(1000)).repeat(100)), 25 << 10);
        assert_eq!(head("short"), 5);
    }
}
