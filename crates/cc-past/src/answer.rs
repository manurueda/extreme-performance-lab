//! What can be asked, and what is answered. The names of the fields are the ones of the JSON, that others read: a field
//! can be added, and none can go or change its name.

use crate::facts::{Moment, Span, Tokens};
use clap::ValueEnum;
use jiff::civil::Date;
use serde::{Serialize, Serializer};
use std::collections::BTreeMap;

/// What the money and the tokens are added up by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ValueEnum)]
#[serde(rename_all = "lowercase")]
pub enum By {
    /// The day of each request, by the clock of this computer.
    Day,
    /// The project of the session.
    Project,
    /// The model.
    Model,
    /// The type of agent.
    Agent,
}

/// The days that somebody asks for, both of them included.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Days {
    /// The first one. Nothing: from the beginning.
    pub since: Option<Date>,
    /// The last one. Nothing: until today.
    pub until: Option<Date>,
}

impl Days {
    /// Whether this day is one of them.
    pub fn has(self, day: Date) -> bool {
        self.since.is_none_or(|since| since <= day) && self.until.is_none_or(|until| day <= until)
    }
}

/// What some requests cost, by the table of prices. There is no default, because a cost that nobody knows is not zero.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Cost {
    /// Dollars. Nothing if one of the models has no price.
    pub cost_usd: Option<f64>,
    /// The dollars of the models that have a price.
    pub cost_known_usd: f64,
    /// The models that have none, by name.
    pub no_price: Vec<String>,
}

/// Every number of a session that one less another makes sense of. The difference of two sessions has the same ones.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Numbers {
    /// From the start of the first stretch until the end of the last one.
    pub elapsed_ms: i64,
    /// How long at least one agent was working.
    pub working_ms: i64,
    /// The rest of the time.
    pub waiting_ms: i64,
    /// How many messages of the person there were.
    pub rounds: i64,
    /// How many agents there were, without the main one.
    pub agents: i64,
    /// How often the model was asked.
    pub requests: i64,
    /// The tokens of those requests.
    pub tokens: Tokens,
    /// How many lines are broken.
    pub broken_lines: i64,
    /// How many of its files and folders could not be read. What they have is missing in all of these.
    pub unread_files: i64,
    /// How many of the requests are in no stretch, because nobody knows which message they come from. They cost, and
    /// they have no time.
    pub untimed_requests: i64,
}

/// One session: what `list` answers.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Row {
    /// Its id.
    pub session: String,
    /// The last folder of the place where it began.
    pub project: Option<String>,
    /// When its first stretch starts.
    pub started: Option<Moment>,
    /// When its last stretch ends.
    pub ended: Option<Moment>,
    /// How long, and how much.
    #[serde(flatten)]
    pub numbers: Numbers,
    /// The money.
    #[serde(flatten)]
    pub cost: Cost,
}

/// From a message of the person until the next one.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Round {
    /// Which one it is, from 1.
    pub n: usize,
    /// When the message was written.
    pub started: Moment,
    /// When the next one was. For the last round, when the session ends.
    pub ended: Moment,
    /// How long at least one agent was working in between.
    pub working_ms: i64,
    /// How often the model was asked in between, by all the agents.
    pub requests: i64,
    /// What that cost.
    #[serde(flatten)]
    pub cost: Cost,
}

/// One agent of a session.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AgentRow {
    /// `main`, or its id.
    pub agent: String,
    /// What whoever launched it called it.
    pub name: Option<String>,
    /// Which type of agent it is. `main` for the main one.
    #[serde(rename = "type")]
    pub kind: Option<String>,
    /// Who launched it: `main` or an id. Nothing if nobody did, or nobody knows.
    pub parent: Option<String>,
    /// How hard the model was asked to think.
    pub effort: Option<String>,
    /// The models that it asked, in the order in which it first did.
    pub models: Vec<String>,
    /// When its first stretch starts.
    pub started: Option<Moment>,
    /// When its last stretch ends.
    pub ended: Option<Moment>,
    /// When it worked, by the clock. In JSON, how many there are.
    #[serde(rename = "stretches", serialize_with = "how_many")]
    pub spans: Vec<Span>,
    /// How long it worked: its stretches added up. Two of them overlap only if the clock went back, and count both.
    pub working_ms: i64,
    /// How often it asked the model.
    pub requests: i64,
    /// The tokens of those requests.
    pub tokens: Tokens,
    /// What they cost.
    #[serde(flatten)]
    pub cost: Cost,
    /// How often it used a tool.
    pub tools: i64,
}

impl AgentRow {
    /// What a person calls it: its name, or its id if it has none.
    pub fn called(&self) -> &str {
        self.name.as_deref().unwrap_or(&self.agent)
    }
}

fn how_many<S: Serializer>(spans: &[Span], serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_u64(spans.len() as u64)
}

/// One tool, for all the agents of a session.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ToolRow {
    /// Its name.
    pub tool: String,
    /// How often it was used, also if it failed or did not end.
    pub calls: i64,
    /// How many of them failed.
    pub failed: i64,
    /// How many of them have no result. They have no time either.
    pub unfinished: i64,
    /// The time of each call, added up. Calls at the same time count each one.
    pub total_ms: i64,
    /// The longest one.
    pub longest_ms: i64,
    /// How long at least one of them was going on.
    pub busy_ms: i64,
}

/// How many agents worked at the same time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AtOnce {
    /// The most that there were.
    pub most: usize,
    /// For how long there were exactly so many, from none to the most. It adds up to `elapsed_ms`.
    pub ms: BTreeMap<usize, i64>,
}

/// A piece of the time that the session worked, and whose it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Step {
    /// `main`, or the id of an agent.
    pub agent: String,
    /// When it starts.
    pub started: Moment,
    /// How long it is.
    pub ms: i64,
}

/// One session from the inside: what `show` answers, and what the page shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Shown {
    /// What `list` says of it.
    #[serde(flatten)]
    pub row: Row,
    /// Round by round, by the clock.
    pub by_round: Vec<Round>,
    /// Agent by agent: the main one, and then by when they started.
    pub by_agent: Vec<AgentRow>,
    /// Tool by tool, the ones with more time first.
    pub by_tool: Vec<ToolRow>,
    /// How many agents worked at the same time.
    pub at_once: AtOnce,
    /// Who the end was waiting for, by the clock. It has no overlaps and adds up to `working_ms`.
    pub path: Vec<Step>,
}

/// The money and the tokens of what has something in common: what `cost` answers.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Group {
    /// What they are added up by.
    pub by: By,
    /// What they have in common. Nothing if nobody knows it.
    pub key: Option<String>,
    /// How many sessions have a request here.
    pub sessions: i64,
    /// How many requests, each one once.
    pub requests: i64,
    /// Their tokens.
    pub tokens: Tokens,
    /// What they cost.
    #[serde(flatten)]
    pub cost: Cost,
}

/// Two sessions next to each other: what `compare` answers.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Compared {
    /// The one that was said first.
    pub a: Row,
    /// The other one.
    pub b: Row,
    /// `b` less `a`.
    pub difference: Difference,
}

/// Each number of a session less the same one of another.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Difference {
    /// How long, and how much.
    #[serde(flatten)]
    pub numbers: Numbers,
    /// Dollars. Nothing if nobody knows what one of both cost.
    pub cost_usd: Option<f64>,
    /// The part that is known of one, less the part that is known of the other.
    pub cost_known_usd: f64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::example;
    use serde_json::{Value, json};

    #[test]
    fn the_fields_have_the_names_that_were_asked_for() {
        let has = |value: &Value, names: &str| {
            for name in names.split_whitespace() {
                assert!(value.get(name).is_some(), "`{name}` is missing in {value:#}");
            }
        };
        let row = "session project started ended elapsed_ms working_ms waiting_ms rounds agents requests tokens \
                   cost_usd cost_known_usd no_price broken_lines unread_files";
        let shown = serde_json::to_value(example::shown()).unwrap();
        has(&shown, row);
        has(&shown, "by_round by_agent by_tool at_once path");
        has(&shown["tokens"], "input output cache_read cache_write_5m cache_write_1h");
        has(&shown["by_round"][0], "n started ended working_ms requests cost_usd");
        has(
            &shown["by_agent"][0],
            "agent name type parent effort models started ended stretches working_ms requests tokens cost_usd tools",
        );
        has(&shown["by_tool"][0], "tool calls failed unfinished total_ms longest_ms");
        has(&shown["path"][0], "agent started ms");
        assert_eq!(shown["started"], "2026-12-01T10:00:00.000Z");
        assert_eq!(shown["by_agent"][0]["stretches"], 3);
        assert_eq!((&shown["by_agent"][0]["type"], &shown["by_agent"][0]["parent"]), (&json!("main"), &Value::Null));
        let at_once = json!({ "most": 4, "ms": { "0": 59000, "1": 43300, "2": 13000, "3": 14000, "4": 5700 } });
        assert_eq!(shown["at_once"], at_once);

        let list = serde_json::to_value(example::resumed_row()).unwrap();
        has(&list, row);
        assert_eq!((&list["cost_usd"], &list["no_price"]), (&Value::Null, &json!([example::NEXT])));

        let cost = serde_json::to_value(example::costs(By::Agent)).unwrap();
        has(&cost[0], "by key sessions requests tokens cost_usd cost_known_usd no_price");
        assert_eq!(cost[0]["by"], "agent");

        let compared = serde_json::to_value(example::compared()).unwrap();
        has(&compared["a"], row);
        has(&compared["b"], row);
        let numbers = "elapsed_ms working_ms waiting_ms rounds agents requests tokens cost_usd cost_known_usd \
                       broken_lines unread_files";
        has(&compared["difference"], numbers);
    }
}
