//! The server of the task `fixtures/EP-06` written again with our library: the same tools, words and answers.
//!
//! It is here to measure one server in two languages, with a contract that `cc-mcp compare` can prove. It looks through
//! the records in the same way as the original, one after another. There is one difference: the original unpacks its
//! records when it starts, and this one reads them from a plain file.

use crate::protocol::Era;
use crate::rpc::{Failure, code};
use crate::server::{Call, Service, failed};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::path::Path;

/// How many records go in one page.
const MOST_IN_A_PAGE: u64 = 25;
const FILTERS: [&str; 3] = ["kind", "vessel", "component"];

/// One record, as it is in the file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Record {
    id: String,
    date: String,
    kind: Option<String>,
    vessel: Option<String>,
    component: Option<String>,
    title: String,
    author: String,
    body: String,
}

impl Record {
    fn filter(&self, name: &str) -> &str {
        let value = match name {
            "kind" => &self.kind,
            "vessel" => &self.vessel,
            _ => &self.component,
        };
        value.as_deref().unwrap_or_default()
    }
}

/// The archive.
pub struct Archive {
    records: Vec<Record>,
}

impl Archive {
    /// With the records of this file, one in each line.
    pub fn read(path: &Path) -> Result<Self> {
        let text = std::fs::read_to_string(path).with_context(|| path.display().to_string())?;
        let one = |(number, line): (usize, &str)| {
            serde_json::from_str(line).with_context(|| format!("{}, line {}", path.display(), number + 1))
        };
        let records = text.lines().enumerate().filter(|(_, line)| !line.trim().is_empty()).map(one);
        Ok(Self { records: records.collect::<Result<_>>()? })
    }

    fn search(&self, arguments: &Map<String, Value>) -> Result<Value, String> {
        let known = ["words", "kind", "vessel", "component", "from", "to", "page", "page_size"];
        if let Some(strange) = arguments.keys().filter(|name| !known.contains(&name.as_str())).min() {
            return Err(format!("there is no filter `{strange}`"));
        }
        for name in ["words", "from", "to"].iter().chain(&FILTERS) {
            if arguments.get(*name).is_some_and(|value| !value.is_string()) {
                return Err(format!("`{name}` is a text"));
            }
        }
        let text = |name: &str| arguments.get(name).and_then(Value::as_str);
        let words = text("words").unwrap_or_default().to_lowercase();
        let words: Vec<&str> = words.split_whitespace().collect();
        let size = number(arguments, "page_size", 10, MOST_IN_A_PAGE)?;
        let page = number(arguments, "page", 1, 1_000_000)?;
        let filters: Vec<(&str, String)> =
            FILTERS.iter().filter_map(|name| Some((*name, text(name)?.to_lowercase()))).collect();
        let (from, to) = (text("from").unwrap_or_default(), text("to").unwrap_or("9999"));
        let fits = |record: &&Record| {
            let text = format!("{} {}", record.title, record.body).to_lowercase();
            words.iter().all(|word| text.contains(word))
                && filters.iter().all(|(name, value)| record.filter(name).to_lowercase() == *value)
                && (from..=to).contains(&record.date.as_str())
        };
        let found: Vec<&Record> = self.records.iter().filter(fits).collect();
        let before = usize::try_from((page - 1) * size).unwrap_or(usize::MAX);
        let shown = found.iter().skip(before).take(usize::try_from(size).unwrap_or(usize::MAX));
        let shown: Vec<Value> = shown
            .map(|one| {
                json!({
                    "id": one.id, "date": one.date, "kind": one.kind, "vessel": one.vessel,
                    "component": one.component, "title": one.title,
                })
            })
            .collect();
        let pages = (found.len() as u64).div_ceil(size);
        Ok(json!({"total": found.len(), "page": page, "pages": pages, "records": shown}))
    }

    fn get(&self, arguments: &Map<String, Value>) -> Result<Value, String> {
        let id = arguments.get("id");
        let found = self.records.iter().find(|record| id.and_then(Value::as_str) == Some(&record.id));
        found.map(|record| json!(record)).ok_or_else(|| {
            let id = match id {
                Some(Value::String(id)) => id.clone(),
                // As the original says it.
                None | Some(Value::Null) => "None".to_owned(),
                Some(other) => other.to_string(),
            };
            format!("there is no record `{id}`")
        })
    }

    fn values(&self) -> Value {
        let mut all = json!({"records": self.records.len()});
        for name in FILTERS {
            let mut counts: BTreeMap<&str, u64> = BTreeMap::new();
            for record in &self.records {
                let value = Some(record.filter(name)).filter(|value| !value.is_empty());
                *counts.entry(value.unwrap_or("(none)")).or_default() += 1;
            }
            all[name] = json!(counts);
        }
        all
    }
}

fn number(arguments: &Map<String, Value>, name: &str, usual: u64, most: u64) -> Result<u64, String> {
    let value = arguments.get(name).map_or(Some(usual), Value::as_u64);
    value
        .filter(|value| (1..=most).contains(value))
        .ok_or_else(|| format!("`{name}` is a whole number from 1 to {most}"))
}

impl Service for Archive {
    fn info(&self) -> Value {
        json!({"name": "fleet-archive", "version": "1.2.0"})
    }

    fn instructions(&self) -> Option<String> {
        Some(
            "Records of the ferries: reports of the crews, sheets of the workshop, inspections, bulletins, memos, and \
             corrections of other records."
                .to_owned(),
        )
    }

    fn tools(&self, _: Era) -> Vec<Value> {
        let text = |what: &str| json!({"type": "string", "description": what});
        let tool = |name: &str, what: &str, properties: Value, required: Option<&str>| {
            let mut schema = json!({"type": "object", "properties": properties, "additionalProperties": false});
            if let Some(required) = required {
                schema["required"] = json!([required]);
            }
            json!({"name": name, "description": what, "inputSchema": schema, "annotations": {"readOnlyHint": true}})
        };
        let page_size = json!({
            "type": "integer", "minimum": 1, "maximum": MOST_IN_A_PAGE, "description": "10 if it is not there",
        });
        vec![
            tool(
                "search_records",
                "Finds records of the archive, the oldest first, in pages. It gives their id, date, kind, vessel, \
                 component and title. `get_record` has the text.",
                json!({
                    "words": text("Only records with all of these words in their title or text"),
                    "kind": text("report, workshop, inspection, bulletin, correction or memo"),
                    "vessel": text("As they filed it. Records about the whole fleet have none"),
                    "component": text("As they filed it, such as cooling or ramp. Some have none"),
                    "from": text("First day, as 2023-01-31"),
                    "to": text("Last day, as 2023-12-31"),
                    "page": {"type": "integer", "minimum": 1, "description": "1 if it is not there"},
                    "page_size": page_size,
                }),
                None,
            ),
            tool(
                "get_record",
                "One whole record, with its text and who wrote it.",
                json!({"id": text("Such as LF-7K2QX")}),
                Some("id"),
            ),
            tool(
                "list_values",
                "Which kinds, vessels and components there are, with how many records each one has.",
                json!({}),
                None,
            ),
        ]
    }

    async fn call(&self, call: Call) -> Result<Value, Failure> {
        let none = Map::new();
        let arguments = match &call.arguments {
            Value::Object(all) => all,
            Value::Null => &none,
            _ => return Ok(failed("the arguments are an object")),
        };
        let done = match call.name.as_str() {
            "search_records" => self.search(arguments),
            "get_record" => self.get(arguments),
            "list_values" => Ok(self.values()),
            other => return Err(Failure::new(code::INVALID_PARAMS, format!("there is no tool {other}"))),
        };
        Ok(match done {
            Ok(value) => json!({"content": [{"type": "text", "text": value.to_string()}], "isError": false}),
            Err(why) => failed(&why),
        })
    }
}
