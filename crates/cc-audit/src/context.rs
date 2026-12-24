//! What a session has in front of it before anybody writes a word, and what waits until it is needed.

use crate::inventory::Inventory;
use crate::mcp::ServerState;
use crate::memory::{Kind, When};
use crate::skills::Listed;
use lab_core::Observed;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How we go from bytes to tokens.
pub const METHOD: &str = "4 bytes for each token, which is usual for English. Other languages and code take more. The \
                          tokenizer is not public: `/context` in a session has the real numbers";

/// How many tokens that many bytes are, more or less.
pub fn tokens(bytes: u64) -> u64 {
    bytes.div_ceil(4)
}

/// What takes room in the context.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Context {
    /// How the tokens are estimated.
    pub method: String,
    /// What we can count of the start, in bytes.
    pub start_bytes: u64,
    /// The same, in tokens, more or less.
    pub start_tokens: u64,
    /// Each surface at the start, the largest first: its bytes and its tokens.
    pub surfaces: Vec<Surface>,
    /// Each thing, the largest first.
    pub items: Vec<Item>,
}

/// All of one kind that is there from the start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Surface {
    /// Which kind.
    pub surface: String,
    /// How many things.
    pub items: usize,
    /// How large, all of them.
    pub bytes: u64,
    /// The same in tokens, more or less.
    pub tokens: u64,
}

/// One thing.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    /// Of which kind.
    pub surface: String,
    /// Which one.
    pub what: String,
    /// When it comes.
    pub moment: Moment,
    /// How large it is.
    pub bytes: Observed<u64>,
    /// When exactly, or why we do not know.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

/// When something comes to the context.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Moment {
    /// Before the first word.
    Start,
    /// The documentation that we have does not say.
    Unknown,
    /// When it is needed.
    Later,
}

impl Context {
    /// That of an inventory.
    pub fn of(inventory: &Inventory) -> Self {
        let mut items = Vec::new();
        let mut add = |surface: &str, what: String, moment, bytes, note: Option<String>| {
            items.push(Item { surface: surface.to_owned(), what, moment, bytes, note });
        };
        for one in &inventory.instructions {
            let surface = match one.kind {
                Kind::ClaudeMd | Kind::AgentsMd => "instructions",
                Kind::Rule => "rules",
                Kind::Import => "imports",
                Kind::Memory => "memory",
            };
            let (moment, note) = match &one.when {
                When::Start => (Moment::Start, None),
                When::Needed(when) => (Moment::Later, Some(when.clone())),
                When::Unknown(why) => (Moment::Unknown, Some(why.clone())),
                When::Never(_) => continue,
            };
            add(surface, one.file.clone(), moment, Observed::Known(one.sent_bytes), note);
        }

        let listed: Vec<_> =
            inventory.skills.iter().filter(|one| matches!(one.listed, Listed::Whole | Listed::Name)).collect();
        if !listed.is_empty() {
            let all: u64 = listed.iter().map(|one| one.listed_chars).sum();
            let budget = inventory.skills_budget.value().copied().unwrap_or(u64::MAX);
            let note = if all > budget {
                format!("they have {all} characters, and the list may have {budget}: descriptions are left out")
            } else {
                "their names and descriptions. Those that Claude Code brings are not counted".to_owned()
            };
            let bytes = Observed::estimated(all.min(budget), "the characters of the names and descriptions");
            add("list of skills", format!("{} skills", listed.len()), Moment::Start, bytes, Some(note));
        }
        for one in inventory.skills.iter().filter(|one| one.hidden_by.is_none()) {
            let bytes = Observed::Known(one.body_bytes);
            add("skills", format!("/{}", one.name), Moment::Later, bytes, Some("when it is used".to_owned()));
        }
        let agents: Vec<_> = inventory.agents.iter().filter(|one| one.hidden_by.is_none()).collect();
        if !agents.is_empty() {
            let bytes = agents.iter().map(|one| one.description_bytes + one.name.len() as u64).sum();
            let note = "Claude has to know when to use them, and the documentation does not say where that goes";
            let what = format!("{} descriptions", agents.len());
            add("list of agents", what, Moment::Unknown, Observed::Known(bytes), Some(note.to_owned()));
        }
        for one in agents {
            let note = "in the context of that agent, not in this one";
            add("agents", one.name.clone(), Moment::Later, Observed::Known(one.body_bytes), Some(note.to_owned()));
        }
        for one in inventory.styles.iter().filter(|one| one.chosen) {
            add("output style", one.name.clone(), Moment::Start, Observed::Known(one.bytes), None);
        }

        add(
            "Claude Code itself",
            "its prompt and its tools".to_owned(),
            Moment::Start,
            Observed::unknown("nobody publishes them"),
            None,
        );
        for one in inventory.servers.iter().filter(|one| one.state == ServerState::On) {
            let (why, note) = if one.always_loaded {
                ("its tools are only known once it starts", "it has `alwaysLoad`: all its tools, whole")
            } else {
                ("its tools are only known once it starts", "the names of its tools and its instructions")
            };
            add("MCP servers", one.name.clone(), Moment::Start, Observed::unknown(why), Some(note.to_owned()));
        }
        let tells = |event: &str| event == "SessionStart";
        for one in inventory.hooks.iter().filter(|one| one.off.is_none() && one.during.is_none() && tells(&one.event)) {
            let why = Observed::unknown("it is only known once it runs");
            add("hooks", one.runs.clone(), Moment::Start, why, Some("what it prints goes to Claude".to_owned()));
        }

        let size = |item: &Item| item.bytes.value().copied();
        items.sort_by(|one, other| {
            one.moment.cmp(&other.moment).then(size(other).cmp(&size(one))).then_with(|| one.what.cmp(&other.what))
        });
        let mut surfaces: BTreeMap<String, Surface> = BTreeMap::new();
        for item in items.iter().filter(|item| item.moment == Moment::Start) {
            let Some(bytes) = size(item) else { continue };
            let sum = surfaces.entry(item.surface.clone()).or_insert_with(|| Surface {
                surface: item.surface.clone(),
                items: 0,
                bytes: 0,
                tokens: 0,
            });
            sum.items += 1;
            sum.bytes += bytes;
            sum.tokens = tokens(sum.bytes);
        }
        let mut surfaces: Vec<_> = surfaces.into_values().collect();
        surfaces.sort_by_key(|one| std::cmp::Reverse(one.bytes));
        let start_bytes = surfaces.iter().map(|one| one.bytes).sum();
        Self { method: METHOD.to_owned(), start_bytes, start_tokens: tokens(start_bytes), surfaces, items }
    }
}
