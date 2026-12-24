//! A server of our own: where a text or a name is in the code, from `cc-index`.
//!
//! It stays open, so nobody waits for a program to start or for an index to open. It looks at the files again before each
//! answer, and each answer says which revision it is about.

use crate::protocol::Era;
use crate::rpc::{Failure, code};
use crate::server::{Call, Service, failed};
use cc_index::symbols::{Kind, Language};
use cc_index::{Answer, Filter, Index, Match, Name, Options, Page, Source, Store, Symbol};
use serde::Deserialize;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::Arc;

/// The code of one folder.
pub struct Code {
    index: Arc<Index>,
}

impl Code {
    /// Of this folder, with the pieces of this store.
    pub fn new(store: Store, root: &Path) -> Self {
        Self { index: Arc::new(Index::new(store, Source::Folder(root.to_owned()))) }
    }
}

fn first_page() -> usize {
    50
}

/// What all of them take.
#[derive(Deserialize)]
struct Which {
    #[serde(default)]
    paths: Vec<String>,
    #[serde(default)]
    language: Option<Language>,
    #[serde(default = "first_page")]
    limit: usize,
    #[serde(default)]
    offset: usize,
}

impl Which {
    fn filter(&self) -> anyhow::Result<Filter> {
        Filter::new(&self.paths, self.language)
    }

    fn page(&self) -> Page {
        Page { limit: self.limit, offset: self.offset }
    }
}

#[derive(Deserialize)]
struct Search {
    pattern: String,
    #[serde(default)]
    literal: bool,
    #[serde(default)]
    ignore_case: bool,
    #[serde(default)]
    word: bool,
    #[serde(flatten)]
    which: Which,
}

#[derive(Deserialize)]
struct Symbols {
    name: String,
    #[serde(default)]
    prefix: bool,
    #[serde(default)]
    kinds: Vec<Kind>,
    #[serde(flatten)]
    which: Which,
}

#[derive(Deserialize)]
struct References {
    name: String,
    #[serde(default)]
    definitions: bool,
    #[serde(default)]
    kinds: Vec<Kind>,
    #[serde(flatten)]
    which: Which,
}

fn tool(name: &str, description: &str, own: Value, required: &str, found: Value) -> Value {
    let languages: Vec<&str> = Language::ALL.into_iter().map(Language::name).collect();
    let mut properties = json!({
        "paths": {
            "type": "array", "items": {"type": "string"},
            "description": "Only these files, folders or globs. A ! in front leaves out.",
        },
        "language": {"enum": languages},
        "limit": {"type": "integer", "minimum": 1, "maximum": cc_index::index::LARGEST_PAGE, "default": first_page()},
        "offset": {"type": "integer", "minimum": 0, "description": "The `next` of the page before."},
    });
    for (name, schema) in own.as_object().into_iter().flatten() {
        properties[name] = schema.clone();
    }
    json!({
        "name": name,
        "description": description,
        "inputSchema": {"type": "object", "properties": properties, "required": [required], "additionalProperties": false},
        "outputSchema": {
            "type": "object",
            "properties": {
                "revision": {
                    "type": "object",
                    "properties": {
                        "commit": {"type": ["string", "null"]},
                        "changed": {"type": ["integer", "null"], "description": "Files that are not as in the commit."},
                        "files": {"type": "string", "description": "Fingerprint of all the files."},
                    },
                    "required": ["commit", "changed", "files"],
                },
                "found": {"type": "array", "items": found},
                "total": {"type": "integer"},
                "next": {"type": ["integer", "null"]},
                "left_out": {"type": "integer", "description": "Files that nobody looked into: binary or too large."},
            },
            "required": ["revision", "found", "total", "next", "left_out"],
        },
        "annotations": {"readOnlyHint": true, "idempotentHint": true, "destructiveHint": false, "openWorldHint": false},
    })
}

fn place(more: Value) -> Value {
    let mut properties = json!({
        "path": {"type": "string"}, "line": {"type": "integer"}, "column": {"type": "integer"}, "text": {"type": "string"},
    });
    for (name, schema) in more.as_object().into_iter().flatten() {
        properties[name] = schema.clone();
    }
    json!({"type": "object", "properties": properties, "required": ["path", "line", "column", "text"]})
}

impl Service for Code {
    fn info(&self) -> Value {
        json!({"name": "cc-index", "version": env!("CARGO_PKG_VERSION")})
    }

    fn instructions(&self) -> Option<String> {
        Some(
            "Finds text and names in the code of this project as it is now, uncommitted changes included. `symbols` and \
             `references` go by name and not by type. Every answer has the revision that it is true of."
                .to_owned(),
        )
    }

    fn tools(&self, _: Era) -> Vec<Value> {
        let kinds: Vec<&str> = Kind::ALL.into_iter().map(Kind::name).collect();
        let kinds = json!({"type": "array", "items": {"enum": kinds}});
        let symbol = place(json!({
            "name": {"type": "string"}, "kind": {"type": "string"}, "definition": {"type": "boolean"},
            "end_line": {"type": "integer"}, "inside": {"type": "string"},
        }));
        vec![
            tool(
                "search",
                "Lines of the code where a regular expression matches.",
                json!({
                    "pattern": {"type": "string"},
                    "literal": {"type": "boolean", "description": "The pattern is the text itself."},
                    "ignore_case": {"type": "boolean"},
                    "word": {"type": "boolean", "description": "Only whole words."},
                }),
                "pattern",
                place(json!({})),
            ),
            tool(
                "symbols",
                "Where a function, type, constant, field or module is defined.",
                json!({
                    "name": {"type": "string"},
                    "prefix": {"type": "boolean", "description": "The name is only how it begins."},
                    "kinds": kinds,
                }),
                "name",
                symbol.clone(),
            ),
            tool(
                "references",
                "Where a name is used. Kind `call` for who calls it.",
                json!({
                    "name": {"type": "string"},
                    "definitions": {"type": "boolean", "description": "Where it is defined too."},
                    "kinds": kinds,
                }),
                "name",
                symbol,
            ),
        ]
    }

    async fn call(&self, call: Call) -> Result<Value, Failure> {
        let index = self.index.clone();
        // It reads files, and that is not for the threads that wait for messages.
        let answer = tokio::task::spawn_blocking(move || answer(&index, &call.name, call.arguments)).await;
        answer
            .map_err(|_| Failure::new(code::INTERNAL, "the search broke"))
            .map(|answer| answer.unwrap_or_else(|problem| failed(&lab_core::private::scrub(&format!("{problem:#}")))))
    }
}

fn answer(index: &Index, name: &str, arguments: Value) -> anyhow::Result<Value> {
    match name {
        "search" => {
            let Search { pattern, literal, ignore_case, word, which } = serde_json::from_value(arguments)?;
            let options = Options { literal, ignore_case, word };
            let answer = index.search(&pattern, &options, &which.filter()?, which.page())?;
            say(&answer, |one: &Match| format!("{}:{}: {}", one.path, one.line, one.text))
        }
        "symbols" => {
            let Symbols { name, prefix, kinds, which } = serde_json::from_value(arguments)?;
            let name = if prefix { Name::Begins(name) } else { Name::Is(name) };
            say(&index.definitions(&name, &kinds, &which.filter()?, which.page())?, symbol)
        }
        _ => {
            let References { name, definitions, kinds, which } = serde_json::from_value(arguments)?;
            say(&index.references(&name, definitions, &kinds, &which.filter()?, which.page())?, symbol)
        }
    }
}

fn symbol(one: &Symbol) -> String {
    let inside = if one.inside.is_empty() { String::new() } else { format!(" in {}", one.inside) };
    format!("{}:{}: {}{inside}: {}", one.path, one.line, one.kind.name(), one.text.trim())
}

/// The same for whoever reads and for programs. What is to be read is shorter than JSON.
fn say<T: serde::Serialize>(answer: &Answer<T>, line: impl Fn(&T) -> String) -> anyhow::Result<Value> {
    let mut text: Vec<String> = answer.found.iter().map(line).collect();
    let next = answer.next.map(|next| format!(", more with offset {next}")).unwrap_or_default();
    text.push(format!("{} found{next}. {}", answer.total, answer.revision));
    Ok(
        json!({"content": [{"type": "text", "text": text.join("\n")}], "structuredContent": serde_json::to_value(answer)?}),
    )
}
