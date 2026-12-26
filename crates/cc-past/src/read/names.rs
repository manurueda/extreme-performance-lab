//! The few words that may get out: projects, agents, tools, models. What does not look like one of them is not said.

use super::json;
use crate::facts::{Parent, STRANGE};
use lab_core::private::scrub;
use std::collections::HashSet;
use std::fs::File;
use std::io::{ErrorKind, Read};
use std::sync::Arc;

/// How many letters a project or the description of an agent has at most.
const LONGEST: usize = 200;
/// The same for the name of a tool or of a model, and for an id.
const LONGEST_NAME: usize = 128;
/// How large a file with the name of an agent is at most.
const LARGEST: u64 = 1 << 20;

/// Whether this can be the id of a session or of an agent.
pub fn is_id(text: &str) -> bool {
    named(text, b"-_")
}

fn named(text: &str, marks: &[u8]) -> bool {
    let fine = |byte: u8| byte.is_ascii_alphanumeric() || marks.contains(&byte);
    (1..=LONGEST_NAME).contains(&text.len()) && text.bytes().all(fine)
}

/// The name that a value of JSON says, or [`STRANGE`] if what it says does not look like one. Nothing if it says none.
pub fn name(value: &str) -> Option<String> {
    let text = json::text(value).filter(|text| !text.is_empty())?;
    let fine = named(&text, b"-_.:/@[]") && !text.starts_with('/');
    Some(if fine { text.into_owned() } else { STRANGE.to_owned() })
}

/// The id that a value of JSON says. Nothing if it does not look like one.
pub fn id(value: &str) -> Option<String> {
    json::text(value).filter(|text| named(text, b"-_.:")).map(String::from)
}

/// The project of somebody who works in this folder. Nothing if it is the root of a disk.
pub fn project(folder: &str) -> Option<String> {
    // The whole path is cleaned, because the last folder alone does not say that it is the one of a person.
    let clean = scrub(&folder.replace('\\', "/"));
    clean.split('/').rfind(|name| !name.is_empty()).and_then(short)
}

/// A text without what looks like a secret, and not longer than anybody reads.
fn short(text: &str) -> Option<String> {
    Some(text.trim()).filter(|text| !text.is_empty()).map(|text| text.chars().take(LONGEST).collect())
}

/// Names that are there again and again, each one once in memory.
#[derive(Debug, Default)]
pub struct Shared(HashSet<Arc<str>>);

impl Shared {
    /// The only copy of this one.
    pub fn one(&mut self, name: &str) -> Arc<str> {
        if let Some(known) = self.0.get(name) {
            return known.clone();
        }
        let new: Arc<str> = name.into();
        self.0.insert(new.clone());
        new
    }
}

/// What `agent-….meta.json` says of an agent.
#[derive(Debug)]
pub struct About {
    /// What whoever launched it called it.
    pub name: Option<String>,
    /// Its type.
    pub kind: Option<String>,
    /// Who launched it.
    pub parent: Parent,
    /// The id of the call that launched it.
    pub launched_by: Option<String>,
    /// How hard the model was asked to think.
    pub effort: Option<String>,
}

impl About {
    /// What this file says. What it has inside is in no error.
    pub fn read(file: File) -> Result<Self, ErrorKind> {
        let mut bytes = Vec::new();
        file.take(LARGEST + 1).read_to_end(&mut bytes).map_err(|problem| problem.kind())?;
        let text = std::str::from_utf8(&bytes).ok().filter(|text| text.len() as u64 <= LARGEST);
        let text = text.filter(|text| text.trim_start().starts_with('{'));
        let names = ["description", "agentType", "toolUseId", "effort", "parentAgentId"];
        let found = text.and_then(|text| json::fields(text, names)).ok_or(ErrorKind::InvalidData)?;
        let [description, kind, call, effort, parent] = found;
        Ok(Self {
            name: json::text(description).and_then(|text| short(&scrub(&text))),
            kind: name(kind),
            parent: match (parent, json::text(parent)) {
                ("" | "null", _) => Parent::Main,
                (_, Some(id)) if is_id(&id) => Parent::Agent(id.into_owned()),
                // It says somebody, and nobody can know who.
                _ => Parent::Nobody,
            },
            launched_by: id(call),
            effort: name(effort),
        })
    }
}
