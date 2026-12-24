//! The servers that plugins bring and those that an organisation puts, as far as the settings say it.
//!
//! `cc-audit` looks at plugins whole. This only wants to know which ones are on and which servers they
//! have. How the record of the installed ones is written is not documented: it is what we have seen.

use crate::config::{Places, file};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Servers that are written in a file.
pub struct Written {
    /// In which one.
    pub file: PathBuf,
    /// The plugin that brings them, as `name@marketplace`. Nothing if it is an organisation.
    pub plugin: Option<String>,
    /// What `${…}` is for them, besides the variables of whoever runs this.
    pub variables: BTreeMap<String, String>,
    /// Each one by its name.
    pub servers: Map<String, Value>,
}

/// Those of an organisation: a file only for them, and one of the settings.
pub fn managed(places: &Places, problems: &mut Vec<String>) -> Vec<Written> {
    let written = |file: PathBuf, servers: &Value| {
        servers.as_object().map(|servers| Written {
            file,
            plugin: None,
            variables: BTreeMap::new(),
            servers: servers.clone(),
        })
    };
    let Some(folder) = &places.managed else { return Vec::new() };
    let own = folder.join("managed-mcp.json");
    let all = read(&own, problems);
    let mut found: Vec<Written> = written(own, &all["mcpServers"]).into_iter().collect();
    for path in managed_settings(folder).into_iter().rev() {
        let settings = read(&path, problems);
        found.extend(written(path, &settings["managedMcpServers"]));
    }
    found
}

/// Those of the plugins that are on.
pub fn servers(places: &Places, problems: &mut Vec<String>) -> Vec<Written> {
    let Some(claude) = &places.claude else { return Vec::new() };
    let record = read(&claude.join("plugins/installed_plugins.json"), problems);
    let on = switches(places, problems);
    let mut found = Vec::new();
    for (id, entries) in record["plugins"].as_object().into_iter().flatten() {
        // One entry or several, one for each place that it was installed for. The one of this project comes first.
        let entries = entries.as_array().map_or_else(|| vec![entries], |all| all.iter().collect());
        let project = |entry: &&Value| entry["projectPath"].as_str().map(PathBuf::from);
        let here = entries.iter().copied().find(|entry| project(entry).is_some_and(|path| path == places.project));
        let Some(entry) = here.or_else(|| entries.iter().copied().find(|entry| project(entry).is_none())) else {
            continue;
        };
        let Some(root) = entry["installPath"].as_str().map(PathBuf::from) else { continue };
        let manifest = read(&root.join(".claude-plugin/plugin.json"), problems);
        let is_on = on.get(id).copied().unwrap_or(manifest["defaultEnabled"] != false);
        if !is_on || !root.is_dir() {
            continue;
        }
        let variables = BTreeMap::from([
            ("CLAUDE_PLUGIN_ROOT".to_owned(), root.to_string_lossy().into_owned()),
            (
                "CLAUDE_PLUGIN_DATA".to_owned(),
                claude.join("plugins/data").join(folder_name(id)).to_string_lossy().into(),
            ),
            ("CLAUDE_PROJECT_DIR".to_owned(), places.project.to_string_lossy().into_owned()),
        ]);
        for (file, servers) in brought(id, &root, &manifest, problems) {
            found.push(Written { file, plugin: Some(id.clone()), variables: variables.clone(), servers });
        }
    }
    found
}

/// Where a plugin has its servers: in its `.mcp.json`, and in what its manifest says, that is a path, the servers
/// themselves, or several of both.
fn brought(id: &str, root: &Path, manifest: &Value, problems: &mut Vec<String>) -> Vec<(PathBuf, Map<String, Value>)> {
    let own = root.join(".claude-plugin/plugin.json");
    let mut files = BTreeSet::from([root.join(".mcp.json")]);
    let mut found = Vec::new();
    // With `mcpServers` around them, or without.
    let inside = |value: Value| match value.get("mcpServers").cloned().unwrap_or(value) {
        Value::Object(servers) => Some(servers),
        _ => None,
    };
    let said = &manifest["mcpServers"];
    for one in said.as_array().map_or_else(|| std::slice::from_ref(said), Vec::as_slice) {
        match one {
            Value::String(path) if path.ends_with(".mcpb") || path.ends_with(".dxt") => {
                problems.push(format!("the plugin {id} has a server in a bundle, {path}, that we do not open"));
            }
            Value::String(path) => {
                let real = std::fs::canonicalize(root.join(path)).ok().zip(std::fs::canonicalize(root).ok());
                match real {
                    Some((real, root)) if real.starts_with(&root) => drop(files.insert(real)),
                    _ => problems.push(format!("the plugin {id} names {path}, that is not inside of it")),
                }
            }
            Value::Object(_) => found.extend(inside(one.clone()).map(|servers| (own.clone(), servers))),
            _ => {}
        }
    }
    for path in files {
        let value = read(&path, problems);
        found.extend(inside(value).map(|servers| (path, servers)));
    }
    found
}

/// Which plugins somebody has turned on or off. Whoever wins comes last.
fn switches(places: &Places, problems: &mut Vec<String>) -> BTreeMap<String, bool> {
    let mut files: Vec<PathBuf> = places.claude.iter().map(|folder| folder.join("settings.json")).collect();
    files.push(places.project.join(".claude/settings.json"));
    files.push(places.project.join(".claude/settings.local.json"));
    files.extend(places.managed.iter().flat_map(|folder| managed_settings(folder)));
    let mut on = BTreeMap::new();
    for path in files {
        let settings = read(&path, problems);
        for (id, value) in settings["enabledPlugins"].as_object().into_iter().flatten() {
            // What is not a no, such as a range of versions, is a yes.
            on.insert(id.clone(), *value != false);
        }
    }
    on
}

/// The settings of an organisation: one file, and then those of a folder in the order of their names.
fn managed_settings(folder: &Path) -> Vec<PathBuf> {
    let more = std::fs::read_dir(folder.join("managed-settings.d")).into_iter().flatten().flatten();
    let mut more: Vec<PathBuf> =
        more.map(|entry| entry.path()).filter(|path| path.extension().is_some_and(|end| end == "json")).collect();
    more.sort();
    std::iter::once(folder.join("managed-settings.json")).chain(more).collect()
}

/// A plugin as the name of a folder.
fn folder_name(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '-' }).collect()
}

/// What a file says. Nothing if it is not there, and if it cannot be read that is a problem that somebody hears.
fn read(path: &Path, problems: &mut Vec<String>) -> Value {
    file(path)
        .unwrap_or_else(|problem| {
            let problem = format!("{problem:#}");
            // Some files are read twice, and it is said once.
            if !problems.contains(&problem) {
                problems.push(problem);
            }
            None
        })
        .unwrap_or_default()
}
