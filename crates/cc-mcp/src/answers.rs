//! What the answers of a server cost, whether somebody can ask for less, and whether the model sees them whole.
//!
//! The limits are those of the documentation of Claude Code, as it was on 2026-12-25:
//! <https://code.claude.com/docs/en/mcp#mcp-output-limits-and-warnings>.

use crate::audit::{Finding, Level, some_of, words};
use crate::catalog::Looked;
use crate::load::percentile;
use crate::protocol::Tool;
use crate::usage::Uses;
use cc_index::estimated_tokens;
use serde_json::Value;

/// More tokens than this in one answer are a lot. It is where Claude Code itself warns, whatever its settings say.
const LARGE: u64 = 10_000;
/// How many characters of text an answer can have. If it has more, the model gets the name of a file with all of it.
const WHOLE: u64 = 50_000;
/// The most that a tool can ask for in place of that, with [`Tool::asks_for_chars`].
const MOST: u64 = 500_000;
/// An error that is longer loses its middle.
const WHOLE_ERROR: u64 = 11_000;
/// The first revision in which a tool can say how its answers are.
const STRUCTURED_SINCE: &str = "2025-06-18";

fn finding(level: Level, check: &'static str, tool: &str, what: String) -> Finding {
    Finding { level, check, tool: Some(tool.to_owned()), what }
}

/// Whether the answers of a tool are large, and whether its input has something to ask for less.
pub fn large(tool: &Tool, uses: &Uses) -> Option<Finding> {
    let sizes = uses.good_bytes();
    let as_numbers: Vec<f64> = sizes.iter().map(|bytes| *bytes as f64).collect();
    // One that is large by chance says little, if there are enough to know.
    let (bytes, of) = match percentile(&as_numbers, 95.0) {
        Some(bytes) => (bytes as u64, "1 of each 20 of its answers has at least".to_owned()),
        None => (*sizes.last()?, format!("the largest of the {} answers whose size is known has", sizes.len())),
    };
    let tokens = estimated_tokens(bytes);
    if tokens <= LARGE {
        return None;
    }
    let size = format!("{of} about {tokens} tokens, in {} uses", uses.times);
    let less = asks_for_less(&tool.input_schema);
    Some(if less.is_empty() {
        let what = format!(
            "{size}, and nothing in its input asks for less: a limit, pages, a filter or a choice of fields would help. \
             The records do not say whether they are pictures, and those cost something else"
        );
        finding(Level::Warning, "answers", &tool.name, what)
    } else {
        let less: Vec<&str> = less.iter().map(String::as_str).collect();
        let what = format!(
            "{size}, although its input can ask for less ({}): a smaller default, or a word about it in its \
             description, would help",
            some_of(&less)
        );
        finding(Level::Note, "answers", &tool.name, what)
    })
}

/// Whether the model saw only a part of some answers. Without the tool, nobody knows which limit it asks for.
pub fn cut(name: &str, tool: Option<&Tool>, uses: &Uses) -> Vec<Finding> {
    let mut found = Vec::new();
    let sizes = uses.good_bytes();
    let asked = tool.and_then(Tool::asks_for_chars);
    let limit = asked.map_or(WHOLE, |chars| chars.min(MOST));
    let over = sizes.iter().filter(|bytes| **bytes > limit).count();
    let largest = sizes.last().copied().unwrap_or_default();
    let help = match asked {
        Some(chars) if chars >= MOST => {
            "It already asks for all that a tool can have, so only less in each answer helps"
        }
        Some(_) => "Less in each answer helps, or a larger `anthropic/maxResultSizeChars`, that it already has",
        None => "Less in each answer helps, or `anthropic/maxResultSizeChars` in the tool",
    };
    if over > 0 {
        let some = format!("{over} of the {} answers whose size is known", sizes.len());
        let (level, unless) = match tool {
            Some(_) => (Level::Warning, ""),
            None => (Level::Note, ", unless the tool asks for more, and nobody has looked at that (`--start`)"),
        };
        let what = format!(
            "{some} had more than about {limit} characters, and the largest one {largest}: of such a text the model sees \
             only the name of a file that has all of it{unless}. Of a picture that is not so, and the \
             records do not say which they are. {help}"
        );
        found.push(finding(level, "cut", name, what));
    } else if largest > limit / 5 * 4 {
        let what = format!(
            "its largest answer had about {largest} characters, and with more than {limit} the model sees only the name \
             of a file. {help}"
        );
        found.push(finding(Level::Note, "cut", name, what));
    }
    let errors = uses.error_bytes.iter().filter(|bytes| **bytes > WHOLE_ERROR).count();
    if errors > 0 {
        let what = format!(
            "{errors} of its errors had more than about {WHOLE_ERROR} characters: the model sees the first 5000 and the \
             last 5000, and nothing says that the rest is kept"
        );
        found.push(finding(Level::Warning, "cut", name, what));
    }
    found
}

/// How many tools do not say how their answers are, if the protocol of the server lets them say it.
pub fn unstructured(looked: &Looked) -> Option<Finding> {
    // Versions are dates, so they have the order of their letters.
    if looked.hello.version.as_str() < STRUCTURED_SINCE {
        return None;
    }
    let silent = looked.tools.iter().filter(|tool| !tool.output_schema).count();
    let what = format!(
        "{silent} of its {} tools do not say how their answers are (`outputSchema`), so a client has to read their text",
        looked.tools.len()
    );
    (silent > 0).then_some(Finding { level: Level::Note, check: "structure", tool: None, what })
}

/// The properties of a schema that read as if they asked for less: a limit, a page, a filter, a range.
fn asks_for_less(schema: &Value) -> Vec<String> {
    const ALWAYS: [&str; 14] = [
        "limit", "max", "maximum", "page", "pages", "cursor", "offset", "filter", "filters", "range", "fields",
        "columns", "since", "until",
    ];
    // `last` is how many, and `last` with a text is a name.
    const IF_A_NUMBER: [&str; 13] =
        ["first", "last", "top", "head", "tail", "skip", "take", "count", "size", "lines", "depth", "bytes", "length"];
    // Both together are a range. One alone can be anything.
    const BOTH: [(&str, &str); 3] = [("start", "end"), ("from", "to"), ("after", "before")];
    // `page_id` is a page of a wiki. But `max_content_length` is a limit, whatever it is of.
    const A_THING: [&str; 7] = ["id", "ids", "url", "uri", "name", "title", "content"];
    const A_LIMIT: [&str; 3] = ["limit", "max", "maximum"];
    let mut all = Vec::new();
    properties(schema, &mut all);
    let all: Vec<(&str, Vec<String>, &Value)> =
        all.into_iter().map(|(name, inside)| (name, words(name), inside)).collect();
    let somebody_has = |word: &str| all.iter().any(|(_, words, _)| words.iter().any(|one| one == word));
    let mut found = Vec::new();
    for (name, words, inside) in &all {
        let has = |list: &[&str]| words.iter().any(|word| list.contains(&word.as_str()));
        let range = BOTH.iter().any(|(a, b)| has(&[a, b]) && somebody_has(a) && somebody_has(b));
        let less = has(&ALWAYS) || (has(&IF_A_NUMBER) && is_number(inside)) || range;
        if less && (has(&A_LIMIT) || !has(&A_THING)) && !found.iter().any(|one| one == name) {
            found.push((*name).to_owned());
        }
    }
    found
}

fn is_number(schema: &Value) -> bool {
    let number = |kind: &Value| matches!(kind.as_str(), Some("integer" | "number"));
    let kind = &schema["type"];
    number(kind)
        || kind.as_array().is_some_and(|kinds| kinds.iter().any(number))
        || ["anyOf", "oneOf"].iter().any(|word| schema[*word].as_array().into_iter().flatten().any(is_number))
}

/// Every property of a schema with its name, also those inside of others.
fn properties<'a>(schema: &'a Value, found: &mut Vec<(&'a str, &'a Value)>) {
    for (word, inside) in schema.as_object().into_iter().flatten() {
        match word.as_str() {
            "properties" => {
                for (name, one) in inside.as_object().into_iter().flatten() {
                    found.push((name, one));
                    properties(one, found);
                }
            }
            "$defs" | "definitions" => {
                inside.as_object().into_iter().flatten().for_each(|(_, one)| properties(one, found));
            }
            "items" => properties(inside, found),
            "anyOf" | "oneOf" | "allOf" => {
                inside.as_array().into_iter().flatten().for_each(|one| properties(one, found));
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn tool(properties: Value) -> Tool {
        serde_json::from_value(json!({"name": "list", "inputSchema": {"properties": properties}})).unwrap()
    }

    fn uses(answer_bytes: Vec<u64>, error_bytes: Vec<u64>) -> Uses {
        Uses { times: answer_bytes.len() as u64, answer_bytes, error_bytes, ..Uses::default() }
    }

    #[test]
    fn what_asks_for_less() {
        let number = || json!({"type": "integer"});
        for (name, inside) in [
            ("limit", json!({})),
            ("maxResults", number()),
            ("page_size", number()),
            ("max_content_length", number()),
            ("content_limit", number()),
            ("nextCursor", json!({"type": "string"})),
            ("head", json!({"anyOf": [{"type": "integer"}, {"type": "null"}]})),
            ("last", json!({"type": ["number", "null"]})),
            ("options", json!({"type": "object", "properties": {"fields": {"type": "array"}}})),
        ] {
            assert_eq!(asks_for_less(&tool(json!({name: inside})).input_schema).len(), 1, "{name}");
        }
        for name in ["path", "page_id", "pageID", "last_name", "head", "start", "climax", "query"] {
            let schema = tool(json!({name: {"type": "string"}})).input_schema;
            assert_eq!(asks_for_less(&schema), Vec::<String>::new(), "{name}");
        }
        let range = tool(json!({"startDate": {"type": "string"}, "endDate": {"type": "string"}}));
        assert_eq!(asks_for_less(&range.input_schema), ["endDate", "startDate"]);
        assert!(asks_for_less(&Value::Null).is_empty());
    }

    #[test]
    fn large_answers_are_said_with_what_would_help() {
        let (plain, with) = (tool(json!({"path": {}})), tool(json!({"limit": {}})));
        let level = |tool: &Tool, uses: &Uses| large(tool, uses).map(|one| one.level);
        // 35,000 bytes are 10,000 tokens, and more than that is a lot.
        assert_eq!(level(&plain, &uses(vec![1, 35_000], vec![])), None);
        let found = large(&plain, &uses(vec![1, 35_001], vec![])).unwrap();
        assert_eq!((found.level, found.tool.as_deref()), (Level::Warning, Some("list")));
        assert!(found.what.contains("about 10001 tokens, in 2 uses, and nothing"), "{}", found.what);
        let found = large(&with, &uses(vec![40_000], vec![])).unwrap();
        assert!(found.level == Level::Note && found.what.contains("(limit)"), "{}", found.what);
        // Nobody used it, or nobody knows how large they were.
        assert_eq!(level(&plain, &uses(vec![], vec![])), None);
        assert_eq!(level(&plain, &Uses { times: 9, ..Uses::default() }), None);
        // One of twenty is no habit, and two are.
        let mut many = vec![10; 19];
        many.push(90_000);
        assert_eq!(level(&plain, &uses(many.clone(), vec![])), None);
        many[18] = 40_000;
        assert!(large(&plain, &uses(many, vec![])).unwrap().what.contains("1 of each 20"));
        // An error is no answer that a limit would make shorter.
        assert_eq!(level(&plain, &uses(vec![10, 90_000], vec![90_000])), None);
    }

    #[test]
    fn what_the_model_saw_only_in_part() {
        let asking = |chars: Option<u64>| {
            let mut tool = tool(json!({}));
            tool.meta = chars.map(|chars| json!({"anthropic/maxResultSizeChars": chars}));
            tool
        };
        let levels = |tool: Option<&Tool>, sizes: Vec<u64>, errors: Vec<u64>| -> Vec<Level> {
            cut("list", tool, &uses(sizes, errors)).into_iter().map(|one| one.level).collect()
        };
        let plain = asking(None);
        assert_eq!(levels(Some(&plain), vec![40_000], vec![]), []);
        assert_eq!(levels(Some(&plain), vec![40_001], vec![]), [Level::Note]);
        assert_eq!(levels(Some(&plain), vec![50_001], vec![]), [Level::Warning]);
        assert_eq!(levels(Some(&asking(Some(200_000))), vec![100_000], vec![]), []);
        assert_eq!(levels(Some(&asking(Some(200_000))), vec![200_001], vec![]), [Level::Warning]);
        // Nobody gets more than half a million.
        assert_eq!(levels(Some(&asking(Some(9_000_000))), vec![500_001], vec![]), [Level::Warning]);
        // Nobody has looked at what this one asks for.
        assert_eq!(levels(None, vec![50_001], vec![]), [Level::Note]);
        assert_eq!(levels(Some(&plain), vec![11_000], vec![11_000]), []);
        assert_eq!(levels(Some(&plain), vec![60_000], vec![60_000]), [Level::Warning]);
        let what = cut("list", Some(&plain), &uses(vec![9, 60_000], vec![])).remove(0).what;
        assert!(what.starts_with("1 of the 2 answers whose size is known had more than about 50000"), "{what}");
    }
}
