//! The plugins that are installed, whether they are on, and what each one brings.

use crate::clean;
use crate::needs::{self, Around, Need};
use crate::places::{Origin, Places, Reader};
use crate::settings::Settings;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// A plugin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Plugin {
    /// Its name and its marketplace: `name@marketplace`.
    pub id: String,
    /// Whether it is on.
    pub on: bool,
    /// Who says so. Nothing if it is what the plugin says of itself.
    pub from: Option<Origin>,
    /// Its version.
    pub version: Option<String>,
    /// Where it was installed for: `user`, `project`, …
    pub scope: Option<String>,
    /// Its folder.
    pub folder: Option<String>,
    /// How many of each thing it has: skills, commands, agents, hooks, MCP servers, …
    pub brings: BTreeMap<String, usize>,
    /// What it needs: what its hooks and its servers start, and the plugins that its manifest names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub needs: Vec<Need>,
    /// What else there is to say about it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// A plugin that is on, with its files, for whoever reads what it brings.
pub(crate) struct Active {
    /// Its name, which goes before the names of its skills.
    pub name: String,
    pub root: PathBuf,
    pub skills: Vec<PathBuf>,
    pub commands: Vec<PathBuf>,
    pub agents: Vec<PathBuf>,
    pub styles: Vec<PathBuf>,
    /// The file and what it says.
    pub hooks: Vec<(PathBuf, Value)>,
    pub servers: Vec<(PathBuf, Map<String, Value>)>,
}

struct Installed {
    root: PathBuf,
    version: Option<String>,
    scope: Option<String>,
}

pub(crate) fn read(reader: &mut Reader<'_>, settings: &Settings) -> (Vec<Plugin>, Vec<Active>) {
    let places = reader.places;
    let record = places.config.join("plugins/installed_plugins.json");
    let installed = reader.json(&record).ok().flatten().map(|record| installed(&record, places)).unwrap_or_default();
    let said: BTreeSet<String> = settings
        .each(&["enabledPlugins"])
        .iter()
        .filter_map(|(_, value)| value.as_object())
        .flat_map(|all| all.keys().cloned())
        .collect();

    let mut all = Vec::new();
    let mut active = Vec::new();
    for id in said.iter().chain(installed.keys()).collect::<BTreeSet<_>>() {
        let answer = settings.answer(&["enabledPlugins", id]);
        let mut plugin = Plugin {
            id: clean::text(id),
            on: false,
            from: None,
            version: None,
            scope: None,
            folder: None,
            brings: BTreeMap::new(),
            needs: Vec::new(),
            notes: Vec::new(),
        };
        let Some(home) = installed.get(id) else {
            plugin.from = answer.and_then(|answer| answer.from.into_iter().next());
            plugin.notes.push("the settings name it, and it is not installed for this project".to_owned());
            all.push(plugin);
            continue;
        };
        let file = home.root.join(".claude-plugin/plugin.json");
        let manifest = reader.json(&file).ok().flatten().unwrap_or(Value::Null);
        plugin.on = match &answer {
            // Something that is not a no, such as a range of versions, is a yes.
            Some(answer) => answer.value != false,
            None => manifest.get("defaultEnabled") != Some(&Value::Bool(false)),
        };
        plugin.from = answer.and_then(|answer| answer.from.into_iter().next());
        let version = manifest.get("version").and_then(Value::as_str).map(str::to_owned);
        plugin.version = version.or_else(|| home.version.clone()).map(|version| clean::text(&version));
        plugin.scope = home.scope.as_deref().map(clean::text);
        plugin.folder = Some(places.show(&home.root));
        if !home.root.is_dir() {
            plugin.on = false;
            plugin.notes.push("its folder is not there".to_owned());
        }
        if home.root.join("CLAUDE.md").is_file() {
            plugin.notes.push("it has a CLAUDE.md, and nobody loads that one".to_owned());
        }
        let name = manifest.get("name").and_then(Value::as_str);
        let name = name.unwrap_or_else(|| id.split('@').next().unwrap_or(id)).to_owned();
        let found = brings(reader, &home.root, name, &manifest, &mut plugin);
        if plugin.on {
            active.push(found);
        }
        all.push(plugin);
    }
    let synced = reader.list(&places.config.join("plugins/synced")).iter().filter(|path| path.is_dir()).count();
    if synced > 0 {
        let folder = places.config.join("plugins/synced");
        reader
            .problem(&folder, format!("{synced} folders of plugins of the account, which we do not know how to read"));
    }
    (all, active)
}

/// What the record says, for this project. How it is written is what we have seen, and no page of the documentation says
/// it: `plugins`, then the name, and then one entry or several with `installPath`.
fn installed(record: &Value, places: &Places) -> BTreeMap<String, Installed> {
    let Some(plugins) = record.get("plugins").and_then(Value::as_object) else { return BTreeMap::new() };
    let mut all = BTreeMap::new();
    for (id, entries) in plugins {
        let entries: Vec<&Value> = entries.as_array().map_or_else(|| vec![entries], |all| all.iter().collect());
        let mine = |entry: &&Value| match entry.get("projectPath").and_then(Value::as_str) {
            Some(path) => {
                let path = Path::new(path);
                path == places.project || Some(path) == places.root.as_deref() || Some(path) == places.main.as_deref()
            }
            None => true,
        };
        // The one of this project counts before the one of the user.
        let mut entries: Vec<_> = entries.into_iter().filter(mine).collect();
        entries.sort_by_key(|entry| entry.get("projectPath").is_none());
        let word = |entry: &Value, name: &str| entry.get(name).and_then(Value::as_str).map(str::to_owned);
        if let Some(entry) = entries.first()
            && let Some(root) = word(entry, "installPath")
        {
            let one = Installed { root: root.into(), version: word(entry, "version"), scope: word(entry, "scope") };
            all.insert(id.clone(), one);
        }
    }
    all
}

/// What the manifest names in this field: paths, that have to stay inside of the plugin, and what is written there itself.
fn named(manifest: &Value, field: &str, root: &Path, plugin: &mut Plugin) -> (Vec<PathBuf>, Vec<Value>) {
    let (mut paths, mut inline) = (Vec::new(), Vec::new());
    let field_value = manifest.get(field).unwrap_or(&Value::Null);
    for one in field_value.as_array().map_or_else(|| std::slice::from_ref(field_value), Vec::as_slice) {
        match one {
            Value::String(path) => {
                let whole = root.join(path);
                let real = std::fs::canonicalize(&whole).ok().zip(std::fs::canonicalize(root).ok());
                match real {
                    Some((real, root)) if real.starts_with(&root) => paths.push(whole),
                    Some(_) => plugin.notes.push(format!("`{field}` leads out of the plugin")),
                    None => plugin.notes.push(format!("`{field}` names something that is not there")),
                }
            }
            Value::Object(_) => inline.push(one.clone()),
            _ => {}
        }
    }
    (paths, inline)
}

/// The files with Markdown in these places.
fn pages(reader: &Reader<'_>, paths: &[PathBuf]) -> Vec<PathBuf> {
    let of = |path: &PathBuf| if path.is_file() { vec![path.clone()] } else { reader.tree(path, "md") };
    paths.iter().flat_map(of).collect()
}

/// The `SKILL.md` in these places: a skill itself, or a folder with skills.
pub(crate) fn skills_in(reader: &Reader<'_>, folder: &Path) -> Vec<PathBuf> {
    let own = folder.join("SKILL.md");
    if own.is_file() {
        return vec![own];
    }
    reader.list(folder).iter().map(|one| one.join("SKILL.md")).filter(|file| file.is_file()).collect()
}

fn brings(reader: &mut Reader<'_>, root: &Path, name: String, manifest: &Value, plugin: &mut Plugin) -> Active {
    let mut skills = skills_in(reader, &root.join("skills"));
    for folder in named(manifest, "skills", root, plugin).0 {
        skills.extend(skills_in(reader, &folder));
    }
    skills.sort();
    skills.dedup();
    // These take the place of the usual folder, and the others are added to it.
    let instead = |field: &str, usual: &str, plugin: &mut Plugin| {
        let said = named(manifest, field, root, plugin).0;
        pages(reader, &if manifest.get(field).is_some() { said } else { vec![root.join(usual)] })
    };
    let commands = instead("commands", "commands", plugin);
    let agents = instead("agents", "agents", plugin);
    let styles = instead("outputStyles", "output-styles", plugin);

    let own = root.join(".claude-plugin/plugin.json");
    let mut documents = |field: &str, usual: &str, plugin: &mut Plugin| {
        let (paths, inline) = named(manifest, field, root, plugin);
        let mut paths: BTreeSet<PathBuf> = paths.into_iter().collect();
        paths.insert(root.join(usual));
        let mut all: Vec<(PathBuf, Value)> = Vec::new();
        for path in paths {
            all.extend(reader.json(&path).ok().flatten().map(|value| (path, value)));
        }
        all.extend(inline.into_iter().map(|value| (own.clone(), value)));
        all
    };
    // With what is around them, or without.
    let inside = |value: Value, wrapper: &str| value.get(wrapper).cloned().unwrap_or(value);
    let hooks: Vec<_> = documents("hooks", "hooks/hooks.json", plugin)
        .into_iter()
        .map(|(path, value)| (path, inside(value, "hooks")))
        .collect();
    let servers: Vec<_> = documents("mcpServers", ".mcp.json", plugin)
        .into_iter()
        .filter_map(|(path, value)| match inside(value, "mcpServers") {
            Value::Object(servers) => Some((path, servers)),
            _ => None,
        })
        .collect();
    let languages: Vec<Value> = documents("lspServers", ".lsp.json", plugin)
        .into_iter()
        .map(|(_, value)| inside(value, "lspServers"))
        .collect();

    let around = Around { places: reader.places, plugin: Some(root), skill: None, bins: &[] };
    plugin.needs = needs::of_plugin(
        manifest,
        hooks.iter().map(|(_, value)| value),
        servers.iter().map(|(_, all)| all),
        languages.iter().filter_map(Value::as_object),
        &around,
    );

    let mut count = |what: &str, many: usize| {
        if many > 0 {
            plugin.brings.insert(what.to_owned(), many);
        }
    };
    count("skills", skills.len());
    count("commands", commands.len());
    count("agents", agents.len());
    count("output styles", styles.len());
    count("hooks", hooks.iter().map(|(_, value)| crate::hooks::count(value)).sum());
    count("MCP servers", servers.iter().map(|(_, all)| all.len()).sum());
    count("LSP servers", languages.iter().filter_map(Value::as_object).map(Map::len).sum());
    count("programs", reader.list(&root.join("bin")).len());
    Active { name, root: root.to_owned(), skills, commands, agents, styles, hooks, servers }
}
