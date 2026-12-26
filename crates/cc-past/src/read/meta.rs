//! `agent-….meta.json`: what a subagent is called, what it is for and who launched it.

use super::clean::{clean, is_id};
use super::json::{fields, word};
use super::transcript::{Key, key};
use super::{Why, open, why};
use std::io::Read as _;
use std::path::Path;

/// It is a few words. Nobody reads more than this.
const LARGEST: u64 = 1 << 20;

/// What the file says.
#[derive(Debug, Default)]
pub struct Meta {
    /// `agentType`.
    pub kind: Option<String>,
    /// `description`.
    pub name: Option<String>,
    pub effort: Option<String>,
    /// The call that launched it.
    pub call: Option<Key>,
    pub parent: Parent,
}

/// Who launched an agent.
#[derive(Debug, Default, PartialEq, Eq)]
pub enum Parent {
    /// The file says nothing, and that is what it does with those of the main agent.
    #[default]
    Unsaid,
    /// The agent with this id.
    Agent(String),
    /// It says something, and that is not an id.
    Unknown,
}

/// Reads one. A field that is not there, or has another shape, is nothing.
pub fn read(path: &Path) -> Result<Meta, Why> {
    let mut bytes = Vec::new();
    let read = open(path).and_then(|file| file.take(LARGEST + 1).read_to_end(&mut bytes));
    read.map_err(|problem| why(&problem))?;
    let text = std::str::from_utf8(&bytes).ok().filter(|text| text.len() as u64 <= LARGEST);
    text.and_then(Meta::of).ok_or("it does not say what it should")
}

impl Meta {
    fn of(text: &str) -> Option<Self> {
        let mut meta = Self::default();
        let whole = fields(text, |name, value| match name {
            "agentType" => meta.kind = word(value).and_then(|kind| clean(&kind)),
            "description" => meta.name = word(value).and_then(|name| clean(&name)),
            "effort" => meta.effort = word(value).and_then(|effort| clean(&effort)),
            "toolUseId" => meta.call = word(value).map(|id| key(&*id)),
            "parentAgentId" => {
                meta.parent = match word(value) {
                    Some(id) if is_id(&id) => Parent::Agent(id.into_owned()),
                    Some(_) => Parent::Unknown,
                    None => Parent::Unsaid,
                }
            }
            _ => {}
        });
        whole.then_some(meta)
    }
}
