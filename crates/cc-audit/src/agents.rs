//! The agents that somebody has written, and the styles of the answers.

use crate::clean;
use crate::heading::Heading;
use crate::memory::{Text, When};
use crate::places::{Origin, Reader};
use crate::plugins::Active;
use crate::settings::Settings;
use crate::skills::Hooked;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// An agent that somebody has written. How many work, and on what, is for Claude to decide.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Agent {
    /// Its name.
    pub name: String,
    /// Whose it is.
    pub from: Origin,
    /// Its file.
    pub file: String,
    /// How large what says when to use it is.
    pub description_bytes: u64,
    /// How large its own instructions are.
    pub body_bytes: u64,
    /// The model that it asks for.
    pub model: Option<String>,
    /// The effort that it asks for.
    pub effort: Option<String>,
    /// How many tools it names. Nothing if it has all of them.
    pub tools: Option<usize>,
    /// The skills that it has whole from its start.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<String>,
    /// Which one counts in its place, if this one does not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hidden_by: Option<Origin>,
    /// What else there is to say about it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// A style of the answers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Style {
    /// Its name.
    pub name: String,
    /// Whose it is.
    pub from: Origin,
    /// Its file.
    pub file: String,
    /// How large it is.
    pub bytes: u64,
    /// Whether the settings choose it.
    pub chosen: bool,
}

pub(crate) fn read(
    reader: &mut Reader<'_>,
    settings: &Settings,
    plugins: &[Active],
) -> (Vec<Agent>, Vec<Text>, Vec<Hooked>) {
    let places = reader.places;
    // From the one that wins to the one that loses. Those of a project win over those of the user, unlike skills.
    let mut files: Vec<(Origin, PathBuf)> = Vec::new();
    let mine = places.project.join(".claude/agents");
    let user = places.config.join("agents");
    let project = (mine != user).then_some((Origin::Project, mine));
    let folders = [Some((Origin::Managed, places.managed.join(".claude/agents"))), project, Some((Origin::User, user))];
    for (from, folder) in folders.into_iter().flatten() {
        files.extend(reader.tree(&folder, "md").into_iter().map(|path| (from.clone(), path)));
    }
    for plugin in plugins {
        let from = Origin::Plugin(plugin.name.clone());
        files.extend(plugin.agents.iter().map(|path| (from.clone(), path.clone())));
    }
    let only_plugins = crate::hooks::only_plugins(settings, "agents");
    let (mut all, mut texts, mut hooked): (Vec<Agent>, _, _) = (Vec::new(), Vec::new(), Vec::new());
    for (from, path) in files {
        let Some(text) = reader.text(&path) else { continue };
        let heading = Heading::of(&text);
        let mut notes: Vec<String> = heading.problem.map(str::to_owned).into_iter().collect();
        let (name, description) = (heading.text("name"), heading.text("description"));
        if name.is_none() || description.is_none() {
            // A README next to the agents is not a broken agent.
            if heading.lines == 0 && heading.problem.is_none() {
                continue;
            }
            notes.push("it needs a `name` and a `description`".to_owned());
        }
        let own = name.unwrap_or_else(|| path.file_stem().unwrap_or_default().to_string_lossy().into_owned());
        let plugin = matches!(from, Origin::Plugin(_));
        let name = if let Origin::Plugin(plugin) = &from { format!("{plugin}:{own}") } else { own };
        if plugin {
            for field in ["permissionMode", "hooks", "mcpServers"] {
                if heading.get(field).is_some() {
                    notes.push(format!("`{field}` does not count in an agent of a plugin"));
                }
            }
        } else if let Some(hooks) = heading.get("hooks") {
            let what = format!("the agent {name}");
            hooked.push(Hooked { from: from.clone(), path: path.clone(), what, hooks: hooks.clone() });
        }
        if only_plugins && matches!(from, Origin::User | Origin::Project) {
            notes.push("an organisation only allows those of plugins".to_owned());
        }
        if heading.flag("omitClaudeMd") == Some(true) {
            notes.push("it starts without CLAUDE.md".to_owned());
        }
        if let Some(mode) = heading.text("permissionMode").filter(|_| !plugin) {
            notes.push(format!("its permissions are in the mode {}", clean::text(&mode)));
        }
        let shown = clean::text(&name);
        let hidden_by = all.iter().find(|other| other.name == shown && other.hidden_by.is_none());
        let hidden_by = hidden_by.map(|other| other.from.clone());
        all.push(Agent {
            name: shown,
            from: from.clone(),
            file: places.show(&path),
            description_bytes: description.map_or(0, |text| text.len() as u64),
            body_bytes: (text.len() - heading.body) as u64,
            model: heading.text("model").map(|model| clean::text(&model)),
            effort: heading.text("effort").map(|effort| clean::text(&effort)),
            tools: heading.get("tools").map(|_| heading.list("tools").len()),
            skills: heading.list("skills").iter().map(|name| clean::text(name)).collect(),
            hidden_by,
            notes,
        });
        texts.push(Text { path, from, when: When::Needed("it starts".to_owned()), what: "agent", content: text });
    }
    (all, texts, hooked)
}

/// The styles, and which one is chosen. One that Claude Code brings has no file.
pub(crate) fn styles(reader: &mut Reader<'_>, settings: &Settings, plugins: &[Active]) -> Vec<Style> {
    let places = reader.places;
    let chosen = settings.text(&["outputStyle"]);
    let mut files = Vec::new();
    let user = places.config.join("output-styles");
    let mine = places.project.join(".claude/output-styles");
    let project = (mine != user).then_some((Origin::Project, mine));
    let managed = (Origin::Managed, places.managed.join(".claude/output-styles"));
    for (from, folder) in [Some(managed), project, Some((Origin::User, user))].into_iter().flatten() {
        files.extend(reader.tree(&folder, "md").into_iter().map(|path| (from.clone(), path)));
    }
    for plugin in plugins {
        let from = Origin::Plugin(plugin.name.clone());
        files.extend(plugin.styles.iter().map(|path| (from.clone(), path.clone())));
    }
    let mut all: Vec<Style> = Vec::new();
    for (from, path) in files {
        let Some(text) = reader.text(&path) else { continue };
        let heading = Heading::of(&text);
        let own =
            heading.text("name").unwrap_or_else(|| path.file_stem().unwrap_or_default().to_string_lossy().into_owned());
        let whole = if let Origin::Plugin(plugin) = &from { format!("{plugin}:{own}") } else { own.clone() };
        let named = chosen.as_ref().is_some_and(|chosen| *chosen == own || *chosen == whole);
        let bytes = (text.len() - heading.body) as u64;
        let chosen = named && !all.iter().any(|other| other.chosen);
        all.push(Style { name: clean::text(&whole), from, file: places.show(&path), bytes, chosen });
    }
    all
}
