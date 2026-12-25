//! Everything together: what Claude Code would find if a session started in this project now.

use crate::agents::{self, Agent, Style};
use crate::hooks::{self, Hook};
use crate::install::{self, Installation, Options};
use crate::mcp::{self, Server};
use crate::memory::{self, Instructions, Text};
use crate::model::Mind;
use crate::permissions::{self, Permissions};
use crate::places::{FileSeen, Origin, Places, Problem, Reader};
use crate::plugins::{self, Plugin};
use crate::settings::{Setting, Settings, Source};
use crate::skills::{self, Skill};
use crate::tools::{self, NativeTools};
use crate::{clean, known, needs};
use jiff::Timestamp;
use lab_core::Observed;
use lab_core::private::Sealer;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The version of what we write.
pub const VERSION: u32 = 1;
/// The version of Claude Code whose documentation we know.
pub const DOCUMENTED: &str = "2.1.358";

/// What Claude Code has installed and configured, for sessions that start in one folder. There is no secret in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Inventory {
    /// The version of this format: [`VERSION`].
    pub v: u32,
    /// When it was made.
    pub made: Timestamp,
    /// The version of Claude Code whose documentation this program knows.
    pub documented: String,
    /// The folder where the sessions start.
    pub project: String,
    /// Which Claude Code there is. The first one is the one that starts.
    pub installations: Vec<Installation>,
    /// What the one that starts can be asked for.
    #[serde(default = "install::nobody_asked")]
    pub options: Observed<Options>,
    /// The files with settings, from the one that wins to the one that loses.
    pub sources: Vec<Source>,
    /// Every key of the settings, with what counts.
    pub settings: Vec<Setting>,
    /// The model, the effort and fast mode.
    pub mind: Mind,
    /// What may be done.
    pub permissions: Permissions,
    /// `CLAUDE.md`, rules, imports and memory.
    pub instructions: Vec<Instructions>,
    /// Skills and commands.
    pub skills: Vec<Skill>,
    /// How many characters the list of skills may have. Claude Code takes out descriptions until it fits.
    pub skills_budget: Observed<u64>,
    /// Agents that somebody has written.
    pub agents: Vec<Agent>,
    /// Hooks.
    pub hooks: Vec<Hook>,
    /// Plugins.
    pub plugins: Vec<Plugin>,
    /// MCP servers.
    pub servers: Vec<Server>,
    /// The tools that Claude Code itself has, from the last record of a lab that says them.
    #[serde(default = "tools::nobody_looked")]
    pub native_tools: Observed<NativeTools>,
    /// Styles of the answers.
    pub styles: Vec<Style>,
    /// What is not as it should.
    pub problems: Vec<Problem>,
    /// Every file that was read for this.
    pub files: Vec<FileSeen>,
    /// The machine, as `cc-host` sees it. Only in an export.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine: Option<Value>,
    /// The fingerprint of a fixed text with the key of this lab. Fingerprints made with another key cannot be compared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

/// An inventory, and what only this program sees: the words of the files.
pub struct Audit {
    /// What can be shown.
    pub inventory: Inventory,
    pub(crate) texts: Vec<Text>,
    pub(crate) denied: Vec<String>,
}

/// Looks at everything, and changes nothing. With a key, each file gets its fingerprint.
pub fn audit(places: &Places, sealer: Option<&Sealer>) -> anyhow::Result<Audit> {
    let mut reader = Reader::new(places, sealer);
    let settings = Settings::read(&mut reader);
    let global = reader.json(&places.global).ok().flatten();
    let project = global.as_ref().and_then(|global| project(global, places)).cloned();

    let (mut plugins, active) = plugins::read(&mut reader, &settings);
    let (instructions, mut texts) = memory::read(&mut reader, &settings, project.as_ref());
    let usage = global.as_ref().and_then(|global| global.get("skillUsage"));
    let (mut skills, words, mut headings) = skills::read(&mut reader, &settings, &active, usage);
    texts.extend(words);
    let (agents, words, more) = agents::read(&mut reader, &settings, &active);
    texts.extend(words);
    headings.extend(more);
    let hooks = hooks::read(&mut reader, &settings, &active, headings);
    let servers = mcp::read(&mut reader, &settings, &active, global.as_ref(), project.as_ref());
    needs::settle(&mut skills, &mut plugins, &servers);
    let styles = agents::styles(&mut reader, &settings, &active);

    let mut shown = settings.shown();
    shown.extend(global.iter().flat_map(global_keys));
    let mind = Mind::of(&settings);
    let (installations, options) = install::read(places, &settings);
    let inventory = Inventory {
        v: VERSION,
        made: Timestamp::now(),
        documented: DOCUMENTED.to_owned(),
        project: whole(places),
        installations,
        options,
        sources: settings.sources.clone(),
        settings: shown,
        permissions: permissions::read(&settings),
        instructions,
        skills,
        skills_budget: skills::budget(&settings, mind.model.value().map(String::as_str)),
        mind,
        agents,
        hooks,
        plugins,
        servers,
        native_tools: tools::nobody_looked(),
        styles,
        problems: reader.problems.iter().cloned().collect(),
        files: reader.seen.values().cloned().collect(),
        machine: None,
        key: sealer.map(|sealer| sealer.fingerprint(crate::export::KEY_TEXT)),
    };
    let denied = settings.texts(&["permissions", "deny"]);
    Ok(Audit { inventory: clean::gate(&inventory)?, texts, denied })
}

impl Inventory {
    /// What to know if the Claude Code that starts is not the one that this program knows. If it is, nothing.
    pub fn another_one(&self) -> Vec<String> {
        let mut all = Vec::new();
        let version = self.installations.iter().find(|one| one.first).and_then(|one| one.version.value());
        if let Some(version) = version.filter(|version| **version != self.documented) {
            all.push(format!(
                "the one that starts is {version}: what is new in it is listed as unknown, and what works in another way \
                 nobody here knows. What changed is in https://code.claude.com/docs/en/changelog"
            ));
        }
        if let Some(options) = self.options.value() {
            let both =
                [("it tells options that we do not know", &options.new), ("it does not tell any more", &options.gone)];
            let some = both.into_iter().filter(|(_, names)| !names.is_empty());
            all.extend(some.map(|(what, names)| format!("{what}: {}", names.join(", "))));
        }
        all
    }
}

fn whole(places: &Places) -> String {
    match places.project.strip_prefix(&places.home) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => places.project.display().to_string(),
    }
}

/// What `~/.claude.json` keeps for this project: under its path, or that of its checkout.
fn project<'a>(global: &'a Value, places: &Places) -> Option<&'a Value> {
    let all = global.get("projects")?.as_object()?;
    let folders = [Some(&places.project), places.root.as_ref(), places.main.as_ref()];
    folders.into_iter().flatten().find_map(|folder| all.get(folder.to_str()?))
}

/// The keys that only count in `~/.claude.json`. The rest of that file is an account, and we leave it alone.
fn global_keys(global: &Value) -> Vec<Setting> {
    let ours = known::KEYS.iter().filter(|key| key.counts == known::Counts::Global);
    ours.filter_map(|key| {
        Some(Setting {
            key: key.name.to_owned(),
            value: Some(clean::value(key.name, global.get(key.name)?, true)),
            from: vec![Origin::Global],
            why: "it only counts there".to_owned(),
            known: true,
            performance: key.performance,
            notes: Vec::new(),
            others: Vec::new(),
        })
    })
    .collect()
}
