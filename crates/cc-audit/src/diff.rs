//! What changed between two inventories, and whether what was measured before still says something.

use crate::inventory::Inventory;
use crate::machine;
use crate::mcp::ServerState;
use crate::memory::When;
use crate::tools::NativeTools;
use lab_core::Observed;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// What changed between two inventories.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diff {
    /// Each thing that is not the same.
    pub changes: Vec<Change>,
    /// Whether the baselines have to be measured again.
    pub repeat_baselines: bool,
    /// What has to be known to believe this.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// Something that is not the same.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    /// What it is, such as `settings: model`.
    pub what: String,
    /// What it was. Nothing if it was not there.
    pub before: Option<String>,
    /// What it is. Nothing if it is not there any more.
    pub after: Option<String>,
    /// Whether it can change how long a task takes, or how well it is done.
    pub matters: bool,
}

/// A thing as we compare it, and whether it matters.
type Things = BTreeMap<String, (String, bool)>;

/// What changed from one to the other.
pub fn diff(before: &Inventory, after: &Inventory) -> Diff {
    let mut notes = Vec::new();
    if before.project != after.project {
        notes.push(format!("they are of two projects: {} and {}", before.project, after.project));
    }
    // Without the same key a fingerprint says nothing, and sizes have to do.
    let prints = before.key.is_some() && before.key == after.key;
    if !prints {
        notes.push("without the fingerprints of one lab in both, a file that kept its size looks the same".to_owned());
    }
    let (one, other) = (things(before, prints), things(after, prints));
    let names: BTreeSet<_> = one.keys().chain(other.keys()).collect();
    let mut changes: Vec<Change> = names
        .into_iter()
        .filter(|name| one.get(*name) != other.get(*name))
        .map(|name| {
            let (before, after) = (one.get(name), other.get(name));
            Change {
                what: name.clone(),
                before: before.map(|(text, _)| text.clone()),
                after: after.map(|(text, _)| text.clone()),
                matters: [before, after].into_iter().flatten().any(|(_, matters)| *matters),
            }
        })
        .collect();
    if prints {
        changes.extend(silent(before, after, &changes));
    }
    changes.extend(options(before, after));
    changes.extend(machines(before, after));
    match native_tools(before, after) {
        Ok(tools) => changes.extend(tools),
        Err(why) => notes.push(why),
    }
    changes.sort_by_key(|change| (!change.matters, change.what.clone()));
    Diff { repeat_baselines: changes.iter().any(|change| change.matters), changes, notes }
}

/// The options and commands of Claude Code that came or went, if both say theirs. That the version is another one is what
/// matters, and it is a change of its own.
fn options(before: &Inventory, after: &Inventory) -> Vec<Change> {
    let (Some(one), Some(other)) = (before.options.value(), after.options.value()) else { return Vec::new() };
    let names: BTreeSet<_> = one.names.iter().chain(&other.names).collect();
    let there = |names: &[String], name: &String| names.contains(name).then(|| "there".to_owned());
    let changed = names.into_iter().map(|name| Change {
        what: format!("option of Claude Code: {name}"),
        before: there(&one.names, name),
        after: there(&other.names, name),
        matters: false,
    });
    changed.filter(|change| change.before != change.after).collect()
}

/// The tools of Claude Code itself that came or went, with the versions that say it.
fn native_tools(before: &Inventory, after: &Inventory) -> Result<Vec<Change>, String> {
    let (one, other) = match (&before.native_tools, &after.native_tools) {
        (Observed::Unknown(_), Observed::Unknown(_)) => return Ok(Vec::new()),
        (Observed::Unknown(why), _) => {
            return Err(format!("no tools of Claude Code to compare in the first one: {why}"));
        }
        (_, Observed::Unknown(why)) => {
            return Err(format!("no tools of Claude Code to compare in the second one: {why}"));
        }
        (one, other) => match (one.value(), other.value()) {
            (Some(one), Some(other)) => (one, other),
            _ => return Ok(Vec::new()),
        },
    };
    let has = |tools: &NativeTools, name: &String| {
        let version = tools.claude_version.as_deref().unwrap_or("a version that nobody knows");
        tools.names.contains(name).then(|| format!("in {version}"))
    };
    let names: BTreeSet<_> = one.names.iter().chain(&other.names).collect();
    let changed = names.into_iter().map(|name| Change {
        what: format!("tool of Claude Code: {name}"),
        before: has(one, name),
        after: has(other, name),
        matters: true,
    });
    Ok(changed.filter(|change| change.before.is_none() || change.after.is_none()).collect())
}

/// What is not the same in the machine, apart from what changes by itself.
fn machines(before: &Inventory, after: &Inventory) -> Vec<Change> {
    let (Some(one), Some(other)) = (&before.machine, &after.machine) else { return Vec::new() };
    let mut changes = Vec::new();
    if let (Some(one), Some(other)) = (machine::environment(one), machine::environment(other)) {
        let all = one.differences(&other, &["lab", "site"]).into_iter();
        changes.extend(all.map(|difference| Change {
            what: format!("machine: {}", difference.what),
            before: Some(difference.one),
            after: Some(difference.other),
            matters: true,
        }));
    }
    // What a shell reads when it starts is read again for each command.
    let files = |machine: &serde_json::Value| machine.pointer("/shell/startup_files").map(ToString::to_string);
    if files(one) != files(other) {
        changes.push(Change {
            what: "machine: start-up files of the shell, by size".to_owned(),
            before: files(one),
            after: files(other),
            matters: true,
        });
    }
    changes
}

/// Files with settings that changed although nothing that we show did: it was a value that we do not show.
fn silent(before: &Inventory, after: &Inventory, seen: &[Change]) -> Vec<Change> {
    if seen.iter().any(|change| change.what.starts_with("settings") || change.what.starts_with("hook")) {
        return Vec::new();
    }
    let print = |inventory: &Inventory, file: &str| {
        inventory.files.iter().find(|one| one.file == file).and_then(|one| one.fingerprint.clone())
    };
    let shared = before.sources.iter().filter(|source| after.sources.iter().any(|other| other.file == source.file));
    shared
        .filter(|source| {
            let (one, other) = (print(before, &source.file), print(after, &source.file));
            one.is_some() && other.is_some() && one != other
        })
        .map(|source| Change {
            what: format!("file: {}", source.file),
            before: Some("something".to_owned()),
            after: Some("something else, in a value that is not shown".to_owned()),
            matters: true,
        })
        .collect()
}

fn things(inventory: &Inventory, prints: bool) -> Things {
    let mut all = Things::new();
    let mut add = |name: String, text: String, matters: bool| {
        // Two with one name, such as two hooks that run the same: both count.
        let mut key = name.clone();
        let mut number = 2;
        while all.contains_key(&key) {
            key = format!("{name} ({number})");
            number += 1;
        }
        all.insert(key, (text, matters));
    };
    let print = |file: &str| {
        let seen = inventory.files.iter().find(|one| one.file == file).filter(|_| prints);
        seen.and_then(|one| one.fingerprint.as_ref())
            .map_or(String::new(), |print| format!(", {}", &print[..print.len().min(12)]))
    };

    if let Some(first) = inventory.installations.first() {
        add("Claude Code".to_owned(), format!("{}, {:?}", first.version, first.method).to_lowercase(), true);
    }
    let mind = &inventory.mind;
    add("model".to_owned(), mind.model.to_string(), true);
    add("effort".to_owned(), mind.effort.to_string(), true);
    add("fast mode".to_owned(), if mind.fast.on { "on" } else { "off" }.to_owned(), true);
    add("permissions: mode".to_owned(), inventory.permissions.mode.clone(), true);
    for rule in &inventory.permissions.rules {
        add(format!("permissions: {} {}", rule.what, rule.rule), "there".to_owned(), true);
    }
    let elsewhere = [
        "model",
        "effortLevel",
        "fastMode",
        "permissions.allow",
        "permissions.ask",
        "permissions.deny",
        "permissions.defaultMode",
    ];
    for one in inventory.settings.iter().filter(|one| !elsewhere.contains(&one.key.as_str())) {
        let value = one.value.as_ref().map_or_else(|| "does not count".to_owned(), ToString::to_string);
        // Of what nobody knows, nobody knows that it does not matter.
        add(format!("settings: {}", one.key), value, one.performance || !one.known);
    }
    for one in &inventory.instructions {
        let when = match &one.when {
            When::Start => "at the start",
            When::Needed(_) => "when it is needed",
            When::Never(_) => "never",
            When::Unknown(_) => "nobody knows when",
        };
        let text = format!("{} bytes, {when}{}", one.bytes, print(&one.file));
        add(format!("instructions: {}", one.file), text, !matches!(one.when, When::Never(_)));
    }
    for one in &inventory.skills {
        let text = format!("{} bytes, {} in the list{}", one.body_bytes, one.listed_chars, print(&one.file));
        add(format!("skill: {} ({})", one.name, one.from), text, one.hidden_by.is_none());
    }
    for one in &inventory.agents {
        let model = one.model.as_deref().unwrap_or("the same model");
        let text = format!("{} bytes, {model}{}", one.body_bytes, print(&one.file));
        add(format!("agent: {} ({})", one.name, one.from), text, one.hidden_by.is_none());
    }
    for one in &inventory.hooks {
        let matcher = one.matcher.as_deref().unwrap_or("all");
        let state = match (&one.off, one.waits) {
            (Some(_), _) => "off",
            (None, true) => "Claude waits",
            (None, false) => "behind",
        };
        let text = format!("{state}, {} s", one.limit_s);
        add(format!("hook: {} {matcher}: {} ({})", one.event, one.runs, one.from), text, true);
    }
    for one in &inventory.plugins {
        let text = format!("{}, {}", if one.on { "on" } else { "off" }, one.version.as_deref().unwrap_or("no version"));
        add(format!("plugin: {}", one.id), text, true);
    }
    for one in &inventory.servers {
        let state = match one.state {
            ServerState::On => "on",
            ServerState::Waiting(_) => "waiting",
            ServerState::Off(_) => "off",
        };
        let text = format!("{state}, {}, {}", one.transport, one.runs);
        add(format!("MCP server: {} ({})", one.name, one.from), text, true);
    }
    for one in inventory.styles.iter().filter(|one| one.chosen) {
        add("output style".to_owned(), format!("{}, {} bytes", one.name, one.bytes), true);
    }
    all
}
