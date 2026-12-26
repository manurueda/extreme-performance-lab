//! The few words that may get out: projects, agents, tools, models. What does not look like one of them is not said.

use super::{json, small};
use crate::facts::{Parent, STRANGE};
use cc_report::doc::plain;
use icu_normalizer::ComposingNormalizerBorrowed;
use lab_core::private::{scrub, sha256};
use std::borrow::Cow;
use std::collections::HashSet;
use std::fs::File;
use std::io::{self, ErrorKind};
use std::sync::Arc;

/// How many letters a project or the description of an agent has at most.
const LONGEST: usize = 200;
/// The same for the name of a tool or of a model, and for an id.
const LONGEST_NAME: usize = 128;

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
    // Who has a model on their own disk can call it by where it is, and nobody else has to know that.
    let path = text.starts_with(['/', '.']) || text.contains(":/") || text.contains("/.");
    let fine = named(&text, b"-_.:/@[]") && !path;
    Some(if fine { text.into_owned() } else { STRANGE.to_owned() })
}

/// The id that a value of JSON says, of a request or of a call. It is only to know it again, and nobody sees it. So one
/// that does not look like an id is not lost: this is a print of it. Nothing if it says none.
pub fn id(value: &str) -> Option<String> {
    let text = json::text(value).filter(|text| !text.is_empty())?;
    Some(if named(&text, b"-_.:") { text.into_owned() } else { sha256(text.as_bytes()) })
}

/// The same text with each accent in its letter, as all the names here have it. A disk can keep them apart.
pub fn composed(text: &str) -> Cow<'_, str> {
    ComposingNormalizerBorrowed::new_nfc().normalize(text)
}

/// The project of somebody who works in this folder. Nothing if it is the root of a disk.
pub fn project(folder: &str) -> Option<String> {
    // The whole path is cleaned, because the last folder alone does not say that it is the one of a person.
    let clean = scrub(&folder.replace('\\', "/"));
    clean.split('/').rfind(|name| !name.is_empty()).and_then(short)
}

/// A text that is not longer than anybody reads. Nothing if there is nothing to see in it.
fn short(text: &str) -> Option<String> {
    let text: String = composed(text.trim()).chars().take(LONGEST).collect();
    (!plain(&text).trim().is_empty()).then_some(text)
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
#[derive(Debug, Default)]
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
    pub fn read(file: File) -> io::Result<Self> {
        let text = small(file)?;
        let text = Some(text.as_str()).filter(|text| text.trim_start().starts_with('{'));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_is_not_a_name() {
        let say = |text: &str| name(&serde_json::to_string(text).unwrap()).unwrap();
        let longest = "x".repeat(128);
        let fine = ["Bash", "mcp__shop__find", "us.anthropic.claude-opus-5-6-v1:0", "shop/model-1.5", "ana@shop[1m]"];
        for text in fine.into_iter().chain([longest.as_str()]) {
            assert_eq!(say(text), text);
        }
        for text in ["/home/x", "C:/Users/x", "file:///home/x", "./x", "../x", "x/../y", "x y", &"x".repeat(129)] {
            assert_eq!(say(text), STRANGE, "{text}");
        }
        assert_eq!([name("\"\""), name("7"), name("")], [None, None, None]);
    }
}
