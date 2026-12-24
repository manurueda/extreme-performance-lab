//! Skills and commands: which there are, which one wins when two have one name, and what each one costs before anybody
//! uses it.

use crate::clean;
use crate::heading::Heading;
use crate::memory::{Text, When};
use crate::needs::{self, Around, Need};
use crate::places::{Origin, Reader};
use crate::plugins::{Active, skills_in};
use crate::settings::Settings;
use lab_core::Observed;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// How much of a description goes in the list, if nobody says otherwise.
const LISTED: u64 = 1536;

/// A skill, or a command of the old kind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Skill {
    /// How it is called: `/name`, or `/plugin:name`.
    pub name: String,
    /// Whether it is one of the old kind, in `commands/`.
    pub command: bool,
    /// Whose it is.
    pub from: Origin,
    /// Its file.
    pub file: String,
    /// How it is in the list that Claude has from the start.
    pub listed: Listed,
    /// How many characters it takes there, before Claude Code cuts the list to its budget.
    pub listed_chars: u64,
    /// How large it is once somebody uses it.
    pub body_bytes: u64,
    /// How many lines it has.
    pub lines: usize,
    /// Whether it works in an agent of its own.
    pub forks: bool,
    /// Which one counts in its place, if this one does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden_by: Option<Origin>,
    /// How many times it was used, as `~/.claude.json` counts it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used: Option<u64>,
    /// What it needs, as far as its heading says it for a program to read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<Need>,
    /// What else there is to say about it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// How a skill is in the list that Claude has from the start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Listed {
    /// With its description.
    Whole,
    /// Only its name.
    Name,
    /// It comes to the list later, and this is when.
    Later(String),
    /// It is not there, for this reason.
    No(String),
}

/// How many characters the list of skills may have.
pub(crate) fn budget(settings: &Settings, model: Option<&str>) -> Observed<u64> {
    let written = settings.variable("SLASH_COMMAND_TOOL_CHAR_BUDGET").and_then(|(value, _)| value.parse().ok());
    if let Some(written) = written {
        return Observed::Known(written);
    }
    let part = settings.value(&["skillListingBudgetFraction"]).and_then(|part| part.as_f64()).unwrap_or(0.01);
    match model.and_then(crate::model::window) {
        Some(window) if (0.0..=1.0).contains(&part) => {
            let method = "a part of the window of the model, with 4 characters for each token";
            Observed::estimated((window as f64 * part * 4.0) as u64, method)
        }
        _ => Observed::estimated(8000, "what the documentation says for when the window is not known"),
    }
}

/// Something with hooks in its heading.
pub(crate) struct Hooked {
    pub from: Origin,
    pub path: PathBuf,
    pub what: String,
    pub hooks: Value,
}

/// All of them, with their words and the hooks in their headings.
pub(crate) fn read(
    reader: &mut Reader<'_>,
    settings: &Settings,
    plugins: &[Active],
    usage: Option<&Value>,
) -> (Vec<Skill>, Vec<Text>, Vec<Hooked>) {
    let places = reader.places;
    // From the one that wins to the one that loses: those of an organisation, of the user, of the project.
    let mut files: Vec<(Origin, PathBuf, bool, Option<String>)> = Vec::new();
    let mut folders = vec![(Origin::Managed, places.managed.join(".claude")), (Origin::User, places.config.clone())];
    let mine = places.project.join(".claude");
    if mine != places.config {
        folders.push((Origin::Project, mine));
    }
    if let Some(root) = places.root.as_ref().filter(|root| **root != places.project)
        && root.join(".claude") != places.config
    {
        folders.push((Origin::Project, root.join(".claude")));
    }
    for (from, folder) in folders {
        for path in skills_in(reader, &folder.join("skills")) {
            files.push((from.clone(), path, false, None));
        }
        for path in reader.tree(&folder.join("commands"), "md") {
            files.push((from.clone(), path, true, None));
        }
    }
    for folder in reader.nested() {
        let later = format!("when Claude touches a file in {}", places.show(&folder));
        for path in skills_in(reader, &folder.join(".claude/skills")) {
            files.push((Origin::Project, path, false, Some(later.clone())));
        }
    }
    for plugin in plugins {
        let from = Origin::Plugin(plugin.name.clone());
        files.extend(plugin.skills.iter().map(|path| (from.clone(), path.clone(), false, None)));
        files.extend(plugin.commands.iter().map(|path| (from.clone(), path.clone(), true, None)));
    }

    let bins: Vec<PathBuf> = plugins.iter().map(|plugin| plugin.root.join("bin")).collect();
    let only_plugins = crate::hooks::only_plugins(settings, "skills");
    let longest = settings.value(&["skillListingMaxDescChars"]).and_then(|value| value.as_u64()).unwrap_or(LISTED);
    let (mut all, mut texts, mut hooked): (Vec<Skill>, _, _) = (Vec::new(), Vec::new(), Vec::new());
    for (from, path, command, later) in files {
        let Some(text) = reader.text(&path) else { continue };
        let heading = Heading::of(&text);
        let own = name_of(&path, command, &heading);
        let name = match &from {
            Origin::Plugin(plugin) => format!("{plugin}:{own}"),
            _ => own.clone(),
        };
        let body = &text[heading.body..];
        let described = heading.text("description").unwrap_or_else(|| first_line(body));
        let described =
            [Some(described), heading.text("when_to_use")].into_iter().flatten().collect::<Vec<_>>().join(" ");
        let mut notes: Vec<String> = heading.problem.map(str::to_owned).into_iter().collect();
        let long = described.chars().count() as u64;
        if long > longest {
            notes.push(format!("its description has {long} characters, and only {longest} go in the list"));
        }
        if text.lines().count() > 500 && !command {
            notes.push("the documentation advises less than 500 lines".to_owned());
        }
        if from != Origin::Managed && !matches!(from, Origin::Plugin(_)) && own.eq_ignore_ascii_case("synced") {
            notes.push("its name is reserved, so it does not load".to_owned());
        }
        let hidden_by = all.iter().find(|other| other.name == clean::text(&name) && other.hidden_by.is_none());
        let hidden_by = hidden_by.map(|other| other.from.clone());
        let refused = only_plugins && matches!(from, Origin::User | Origin::Project | Origin::Local);
        let listed = if refused {
            Listed::No("an organisation only allows those of plugins".to_owned())
        } else if let Some(who) = &hidden_by {
            Listed::No(format!("the one of {who} has the same name"))
        } else if heading.flag("disable-model-invocation") == Some(true) {
            Listed::No("only a person can call it".to_owned())
        } else {
            match settings.text(&["skillOverrides", &name]).as_deref() {
                Some("off") => Listed::No("`skillOverrides` turns it off".to_owned()),
                Some("user-invocable-only") => Listed::No("`skillOverrides` leaves it only for people".to_owned()),
                Some("name-only") => Listed::Name,
                _ if !heading.list("paths").is_empty() => {
                    Listed::Later("when Claude touches a file that its `paths` name".to_owned())
                }
                _ => later.map_or(Listed::Whole, Listed::Later),
            }
        };
        let listed_chars = match &listed {
            Listed::Whole | Listed::Later(_) => name.chars().count() as u64 + long.min(longest),
            Listed::Name => name.chars().count() as u64,
            Listed::No(_) => 0,
        };
        if let Some(hooks) = heading.get("hooks") {
            hooked.push(Hooked {
                from: from.clone(),
                path: path.clone(),
                what: format!("the skill {name}"),
                hooks: hooks.clone(),
            });
        }
        let plugin = plugins.iter().find(|plugin| from == Origin::Plugin(plugin.name.clone()));
        let around = Around { places, plugin: plugin.map(|one| one.root.as_path()), skill: path.parent(), bins: &bins };
        let used = usage.and_then(|usage| usage.get(&name)?.get("usageCount")?.as_u64());
        all.push(Skill {
            name: clean::text(&name),
            command,
            from: from.clone(),
            file: places.show(&path),
            listed,
            listed_chars,
            body_bytes: body.len() as u64,
            lines: text.lines().count(),
            forks: heading.text("context").as_deref() == Some("fork"),
            hidden_by,
            used,
            needs: needs::of_skill(&heading, &around),
            notes,
        });
        let when = When::Needed("somebody uses it".to_owned());
        texts.push(Text { path, from, when, what: if command { "command" } else { "skill" }, content: text });
    }
    (all, texts, hooked)
}

/// A skill can say its name, and if not it is the one of its folder. A command has that of its file.
fn name_of(path: &Path, command: bool, heading: &Heading) -> String {
    let of = |name: Option<&std::ffi::OsStr>| name.unwrap_or_default().to_string_lossy().into_owned();
    if command {
        return of(path.file_stem());
    }
    heading.text("name").filter(|name| !name.is_empty()).unwrap_or_else(|| of(path.parent().and_then(Path::file_name)))
}

fn first_line(body: &str) -> String {
    body.lines().map(str::trim).find(|line| !line.is_empty()).unwrap_or_default().to_owned()
}
