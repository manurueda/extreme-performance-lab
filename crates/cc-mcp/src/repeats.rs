//! What several tools of one server say with the same words. The protocol has no way to say it once for all of them, so
//! the model reads it once for each.

use crate::catalog::ToolEntry;
use cc_index::estimated_tokens;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// What is smaller, about 100 tokens, is not worth a word: every server has a `path` in several tools.
const SMALLEST: usize = 350;

/// Something that several tools have.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Repeated {
    /// Where it is in the first of them, such as `input/properties/filter`.
    pub at: String,
    /// How many tokens it is each time, more or less.
    pub tokens: u64,
    /// Which tools have it.
    pub tools: Vec<String>,
}

impl Repeated {
    /// How many tokens there would not be if only one tool had it.
    pub fn again(&self) -> u64 {
        self.tokens * (self.tools.len() as u64).saturating_sub(1)
    }
}

/// The largest parts of the inputs that are the same in several tools. What costs most is the first.
pub fn repeated(tools: &[ToolEntry]) -> Vec<Repeated> {
    let mut who: HashMap<String, BTreeSet<usize>> = HashMap::new();
    for (number, tool) in tools.iter().enumerate() {
        each(&tool.tool.input_schema, "input", &mut |text, _| {
            who.entry(text).or_default().insert(number);
            true
        });
    }
    let mut found: BTreeMap<String, Repeated> = BTreeMap::new();
    for tool in tools {
        each(&tool.tool.input_schema, "input", &mut |text, at| {
            if who[&text].len() < 2 {
                return true;
            }
            let tokens = estimated_tokens(text.len() as u64);
            let one = found.entry(text).or_insert_with(|| Repeated { at: at.to_owned(), tokens, tools: Vec::new() });
            if one.tools.last() != Some(&tool.name) {
                one.tools.push(tool.name.clone());
            }
            // What is inside of it is repeated with it.
            false
        });
    }
    let mut found: Vec<Repeated> = found.into_values().filter(|one| one.tools.len() > 1).collect();
    found.sort_by_key(|one| std::cmp::Reverse(one.again()));
    found
}

/// Shows every object that is not small, as text and with its place, and goes inside of it if it is told so.
fn each(value: &Value, at: &str, see: &mut impl FnMut(String, &str) -> bool) {
    match value {
        Value::Object(all) => {
            let text = value.to_string();
            if text.len() >= SMALLEST && see(text, at) {
                all.iter().for_each(|(name, inside)| each(inside, &format!("{at}/{name}"), see));
            }
        }
        Value::Array(all) => {
            all.iter().enumerate().for_each(|(number, inside)| each(inside, &format!("{at}/{number}"), see));
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::Tool;
    use serde_json::json;

    #[test]
    fn what_several_tools_have_is_said_once_and_whole() {
        let inside = json!({"type": "string", "description": "y".repeat(400)});
        let filter = json!({"type": "object", "properties": {"by": inside}, "description": "x".repeat(400)});
        let tool = |name: &str, properties: Value| -> ToolEntry {
            let tool = json!({"name": name, "inputSchema": {"type": "object", "properties": properties}});
            ToolEntry::from(serde_json::from_value::<Tool>(tool).unwrap())
        };
        let small = json!({"type": "string", "description": "A path."});
        let tools = [
            tool("search", json!({"filter": filter, "path": small})),
            // Twice in one tool is one tool.
            tool("list", json!({"filter": filter, "not": filter, "a": 1})),
            tool("get", json!({"path": small})),
            tool("other", json!({"long": {"description": "z".repeat(900)}})),
        ];
        let found = repeated(&tools);
        let tokens = estimated_tokens(filter.to_string().len() as u64);
        let expected =
            Repeated { at: "input/properties/filter".into(), tokens, tools: vec!["search".into(), "list".into()] };
        assert_eq!(found, [expected]);
        assert_eq!(found[0].again(), tokens);
        assert_eq!(repeated(&tools[1..]), []);
    }
}
