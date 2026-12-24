//! Up to where several requests begin the same, and what breaks that.
//!
//! The provider can take from its cache only what is equal from the very beginning: first the tools, then the
//! instructions of the system, then the messages. One time of the day at the top, and everything after it is read
//! again. This looks at requests that somebody has kept, one after another, and says where they part and why.
//!
//! It knows nothing about what the provider really had in its cache: that is in the `usage` of each answer.

use crate::tokens;
use crate::units::shorten;
use anyhow::{Context, Result, ensure};
use regex::Regex;
use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::{Serialize, Serializer, ser::SerializeMap};
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// How many blocks back from a mark the provider looks for something that it kept.
const LOOKS_BACK: usize = 20;

/// About what an image takes.
const FILE_TOKENS: u64 = 1500;

/// How many causes are said for each pair. Whoever mends those can ask again.
const MOST_CAUSES: usize = 20;

/// JSON whose fields stay in the order in which somebody wrote them, because for the cache another order is another
/// text.
#[derive(Debug, Clone, PartialEq)]
enum Json {
    Plain(serde_json::Value),
    List(Vec<Json>),
    Fields(Vec<(String, Json)>),
}

impl<'de> Deserialize<'de> for Json {
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        struct Any;
        impl<'de> Visitor<'de> for Any {
            type Value = Json;
            fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str("JSON")
            }
            fn visit_bool<E>(self, value: bool) -> Result<Json, E> {
                Ok(Json::Plain(value.into()))
            }
            fn visit_i64<E>(self, value: i64) -> Result<Json, E> {
                Ok(Json::Plain(value.into()))
            }
            fn visit_u64<E>(self, value: u64) -> Result<Json, E> {
                Ok(Json::Plain(value.into()))
            }
            fn visit_f64<E>(self, value: f64) -> Result<Json, E> {
                Ok(Json::Plain(value.into()))
            }
            fn visit_str<E>(self, value: &str) -> Result<Json, E> {
                Ok(Json::Plain(value.into()))
            }
            fn visit_unit<E>(self) -> Result<Json, E> {
                Ok(Json::Plain(serde_json::Value::Null))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, mut from: A) -> Result<Json, A::Error> {
                let mut all = Vec::new();
                while let Some(one) = from.next_element()? {
                    all.push(one);
                }
                Ok(Json::List(all))
            }
            fn visit_map<A: MapAccess<'de>>(self, mut from: A) -> Result<Json, A::Error> {
                let mut all = Vec::new();
                while let Some(one) = from.next_entry()? {
                    all.push(one);
                }
                Ok(Json::Fields(all))
            }
        }
        from.deserialize_any(Any)
    }
}

impl Serialize for Json {
    fn serialize<S: Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Plain(value) => value.serialize(to),
            Self::List(all) => all.serialize(to),
            Self::Fields(all) => {
                let mut map = to.serialize_map(Some(all.len()))?;
                for (name, value) in all {
                    map.serialize_entry(name, value)?;
                }
                map.end()
            }
        }
    }
}

impl Json {
    fn get(&self, name: &str) -> Option<&Self> {
        match self {
            Self::Fields(all) => all.iter().find(|(field, _)| field == name).map(|(_, value)| value),
            _ => None,
        }
    }

    fn text(&self) -> Option<&str> {
        match self {
            Self::Plain(serde_json::Value::String(text)) => Some(text),
            _ => None,
        }
    }

    fn list(&self) -> Option<&[Self]> {
        match self {
            Self::List(all) => Some(all),
            _ => None,
        }
    }

    /// Without the marks that say where to keep: they are not part of what is kept.
    fn unmarked(&self) -> Self {
        match self {
            Self::Fields(all) => {
                let rest = all.iter().filter(|(name, _)| name != "cache_control");
                Self::Fields(rest.map(|(name, value)| (name.clone(), value.clone())).collect())
            }
            other => other.clone(),
        }
    }

    /// The same with the fields in the order of the alphabet, everywhere.
    fn in_order(&self) -> Self {
        match self {
            Self::Plain(_) => self.clone(),
            Self::List(all) => Self::List(all.iter().map(Self::in_order).collect()),
            Self::Fields(all) => {
                let mut all: Vec<_> = all.iter().map(|(name, value)| (name.clone(), value.in_order())).collect();
                all.sort_by(|one, other| one.0.cmp(&other.0));
                Self::Fields(all)
            }
        }
    }

    fn write(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

/// Which part of a request a block is of. Each one is after the one before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Part {
    /// The tools that the model has.
    Tools,
    /// The instructions of the system.
    System,
    /// The conversation.
    Messages,
    /// It is not a request, but a text.
    Text,
}

/// A piece that the cache takes whole or not at all.
#[derive(Debug, Clone, PartialEq)]
struct Block {
    part: Part,
    place: String,
    /// For a message, who says it. For a tool, its name.
    whose: String,
    text: String,
    /// The same with its fields in order, if it has fields.
    ordered: Option<String>,
    /// Somebody asked to keep everything up to here.
    marked: bool,
    /// Its place as the provider counts them to look back: several uses of tools together are one.
    slot: usize,
}

impl Block {
    /// About how many tokens it has. An image or a document is not read letter by letter, so of those we only say
    /// what one of a usual size takes.
    fn tokens(&self) -> u64 {
        static DATA: LazyLock<Regex> =
            LazyLock::new(|| Regex::new(r#""[A-Za-z0-9+/=]{1000,}""#).expect("our pattern is right"));
        if self.ordered.is_none() || !self.text.contains("base64") {
            return tokens(&self.text);
        }
        let files = DATA.find_iter(&self.text).count() as u64;
        tokens(&DATA.replace_all(&self.text, "")) + files * FILE_TOKENS
    }
}

/// A request, or a text, as the cache sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    /// What to call it: the file, and the line if there are several in it.
    pub name: String,
    blocks: Vec<Block>,
    /// Fields that are not in the blocks and change what can be taken from the cache.
    around: BTreeMap<&'static str, String>,
}

/// What a change in one of these fields does to the cache, as the documentation of the provider has it.
const AROUND: [(&str, &str); 6] = [
    ("model", "each model has a cache of its own"),
    ("speed", "the system and the messages are read again"),
    ("tool_choice", "the messages are read again"),
    ("thinking", "the messages are read again, and with some models everything"),
    ("output_config", "with some models the messages are read again, or everything"),
    ("fallbacks", "another model can answer, and it has a cache of its own"),
];

impl Request {
    /// Reads what is in a file: a request in JSON, one in each line if its name ends in `.jsonl`, or else a text.
    pub fn read(name: &str, text: &str) -> Result<Vec<Self>> {
        if name.ends_with(".jsonl") {
            let lines = text.lines().enumerate().filter(|(_, line)| !line.trim().is_empty());
            return lines
                .map(|(number, line)| {
                    let name = format!("{name}:{}", number + 1);
                    let json = serde_json::from_str(line).with_context(|| format!("{name} is not JSON"))?;
                    Self::of_json(&name, &json).with_context(|| format!("{name} is not a request"))
                })
                .collect();
        }
        let json = serde_json::from_str::<Json>(text).ok();
        Ok(vec![json.and_then(|json| Self::of_json(name, &json)).unwrap_or_else(|| Self::of_text(name, text))])
    }

    /// A plain text, line by line.
    fn of_text(name: &str, text: &str) -> Self {
        let block = |(number, line): (usize, &str)| Block {
            part: Part::Text,
            place: format!("line {}", number + 1),
            whose: String::new(),
            text: line.to_owned(),
            ordered: None,
            marked: false,
            slot: number,
        };
        let blocks = text.split_inclusive('\n').enumerate().map(block).collect();
        Self { name: name.to_owned(), blocks, around: BTreeMap::new() }
    }

    /// The body of a request to the Messages API. Nothing if it is something else.
    fn of_json(name: &str, body: &Json) -> Option<Self> {
        let messages = body.get("messages")?.list()?;
        let mut request = Self { name: name.to_owned(), blocks: Vec::new(), around: BTreeMap::new() };
        for (place, tool) in body.get("tools").and_then(Json::list).unwrap_or_default().iter().enumerate() {
            let whose = tool.get("name").and_then(Json::text).unwrap_or_default();
            request.add(Part::Tools, format!("tools[{place}] ({whose})"), whose, tool);
        }
        match body.get("system") {
            Some(Json::List(all)) => {
                for (place, block) in all.iter().enumerate() {
                    request.add(Part::System, format!("system[{place}]"), "", block);
                }
            }
            Some(block) => request.add(Part::System, "system".to_owned(), "", block),
            None => {}
        }
        for (number, message) in messages.iter().enumerate() {
            let whose = message.get("role").and_then(Json::text).unwrap_or_default();
            match message.get("content")? {
                Json::List(all) => {
                    for (place, block) in all.iter().enumerate() {
                        request.add(Part::Messages, format!("messages[{number}].content[{place}]"), whose, block);
                    }
                }
                block => request.add(Part::Messages, format!("messages[{number}].content"), whose, block),
            }
        }
        // One mark for the whole request is a mark in its last block.
        if let Some(last) = request.blocks.last_mut().filter(|_| body.get("cache_control").is_some()) {
            last.marked = true;
        }
        for (field, _) in AROUND {
            if let Some(value) = body.get(field) {
                request.around.insert(field, value.in_order().write());
            }
        }
        Some(request)
    }

    fn add(&mut self, part: Part, place: String, whose: &str, block: &Json) {
        let kind = block.get("type").and_then(Json::text).unwrap_or_default();
        // `"content": "x"` is a short way to write one block of text.
        let text = block.text().or_else(|| block.get("text").filter(|_| kind == "text").and_then(Json::text));
        let plain = text.map(str::to_owned);
        let ordered = plain.is_none().then(|| block.unmarked().in_order().write());
        let together = matches!(kind, "tool_use" | "tool_result")
            && self
                .blocks
                .last()
                .is_some_and(|last| last.part == part && last.text.contains(&format!("\"type\":\"{kind}\"")));
        let slot = self.blocks.last().map_or(0, |last| last.slot + usize::from(!together));
        self.blocks.push(Block {
            part,
            place,
            whose: whose.to_owned(),
            text: plain.unwrap_or_else(|| block.unmarked().write()),
            ordered,
            marked: block.get("cache_control").is_some(),
            slot,
        });
    }

    fn tokens(&self, blocks: std::ops::Range<usize>) -> u64 {
        self.blocks[blocks].iter().map(Block::tokens).sum()
    }
}

/// Why two requests are not the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Why {
    /// A date or a time of the day.
    Time,
    /// Something that is drawn each time.
    RandomId,
    /// The same fields, in another order.
    KeyOrder,
    /// The same tools, in another order.
    ToolOrder,
    /// Tools that come or go.
    ToolList,
    /// A tool that is the same by its name and not by what it says.
    ToolDefinition,
    /// Something around the prompt, such as the model.
    Parameter,
    /// The text is another one.
    Text,
    /// Something that was there is not there any more.
    Shorter,
}

/// One thing that is not the same.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Cause {
    /// Where, such as `system[1]`.
    pub place: String,
    /// What kind of thing it is.
    pub why: Why,
    /// What there was and what there is, in a few words, without what looks like a secret.
    pub what: String,
}

/// Two requests, one after the other.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Pair {
    /// The first one.
    pub before: String,
    /// The one after it.
    pub after: String,
    /// Whether all of the first one is at the beginning of the second one, and nothing around it changes.
    pub stable: bool,
    /// Where they part. Nothing if they do not.
    pub parts_at: Option<String>,
    /// How many whole blocks are the same from the beginning. For a text, lines.
    pub blocks: usize,
    /// About how many tokens are in them. The cache cannot give more than this.
    pub stable_tokens: u64,
    /// About how many tokens the second one has.
    pub all_tokens: u64,
    /// About how many tokens come after they part and were in the first one all the same. This is what is lost: it is
    /// read again only for what is before it.
    pub lost_tokens: u64,
    /// About how many tokens the marks of both requests let the cache give. Nothing if there is no mark.
    pub marked_tokens: Option<u64>,
    /// What is not the same, the first one first.
    pub causes: Vec<Cause>,
}

/// Compares each request with the next one.
pub fn compare(requests: &[Request]) -> Result<Vec<Pair>> {
    ensure!(requests.len() > 1, "it takes two requests to compare, and there are {}", requests.len());
    Ok(requests.windows(2).map(|two| pair(&two[0], &two[1])).collect())
}

fn same(one: &Block, other: &Block) -> bool {
    one.part == other.part && one.whose == other.whose && one.text == other.text
}

fn pair(before: &Request, after: &Request) -> Pair {
    let mut blocks = before.blocks.iter().zip(&after.blocks).take_while(|(one, other)| same(one, other)).count();
    // The last line of a text has no end of line until something comes after it.
    if let (Some(one), Some(other)) = (before.blocks.get(blocks), after.blocks.get(blocks))
        && one.part == Part::Text
        && blocks + 1 == before.blocks.len()
        && other.text.starts_with(&one.text)
    {
        blocks += 1;
    }
    let mut causes: Vec<Cause> = AROUND
        .iter()
        .filter(|(field, _)| before.around.get(field) != after.around.get(field))
        .map(|(field, effect)| {
            let say =
                |request: &Request| request.around.get(field).map_or("nothing".to_owned(), |text| shorten(text, 40));
            let what = format!("{} → {}: {effect}", say(before), say(after));
            Cause { place: (*field).to_owned(), why: Why::Parameter, what }
        })
        .collect();
    let around = causes.len();
    find_causes(before, after, blocks, &mut causes);
    causes.truncate(MOST_CAUSES);

    let whole = blocks == before.blocks.len();
    let place = |request: &Request| request.blocks.get(blocks).map(|block| block.place.clone());
    Pair {
        before: before.name.clone(),
        after: after.name.clone(),
        stable: whole && around == 0,
        parts_at: if whole { None } else { place(after).or_else(|| Some("its end".to_owned())) },
        blocks,
        stable_tokens: after.tokens(0..blocks),
        all_tokens: after.tokens(0..after.blocks.len()),
        lost_tokens: if whole {
            0
        } else {
            lost(&before.blocks[blocks..], &after.blocks[blocks.min(after.blocks.len())..])
        },
        marked_tokens: marked(before, after, blocks),
        causes,
    }
}

/// About how many tokens of what comes later were there before. Texts are looked at line by line, and tools, images and
/// the like whole.
fn lost(before: &[Block], after: &[Block]) -> u64 {
    fn pieces(block: &Block) -> impl Iterator<Item = &str> {
        let whole = block.ordered.is_some().then_some(block.text.as_str());
        whole.into_iter().chain(block.text.lines().filter(|_| block.ordered.is_none()))
    }
    let mut there = BTreeMap::<&str, usize>::new();
    for piece in before.iter().flat_map(pieces) {
        *there.entry(piece).or_default() += 1;
    }
    let mut lines = String::new();
    let mut lost = 0;
    for block in after {
        for piece in pieces(block) {
            let Some(left) = there.get_mut(piece).filter(|left| **left > 0) else { continue };
            *left -= 1;
            if block.ordered.is_some() {
                lost += block.tokens();
            } else {
                lines.push_str(piece);
                lines.push('\n');
            }
        }
    }
    lost + tokens(&lines)
}

/// What the marks let the cache give: something is written only at a mark of the first request, and the second one looks
/// for it from each of its marks, a few blocks back.
fn marked(before: &Request, after: &Request, blocks: usize) -> Option<u64> {
    let marks = |request: &Request| -> Vec<usize> {
        request.blocks.iter().enumerate().filter(|(_, block)| block.marked).map(|(place, _)| place).collect()
    };
    let (written, asked) = (marks(before), marks(after));
    if written.is_empty() && asked.is_empty() {
        return None;
    }
    let reaches = |written: usize| {
        asked
            .iter()
            .any(|&asked| asked >= written && after.blocks[asked].slot - after.blocks[written].slot < LOOKS_BACK)
    };
    let best = written.into_iter().filter(|&place| place < blocks && reaches(place)).max();
    Some(best.map_or(0, |place| after.tokens(0..place + 1)))
}

/// What changes each time by its nature, and what to call it.
static CHANGING: LazyLock<[(Regex, Why); 2]> = LazyLock::new(|| {
    [
        (
            r"(?x) \d{4}-\d{2}-\d{2} (?:[T\ ]\d{2}:\d{2}(?::\d{2}(?:\.\d+)?)?(?:Z|[+-]\d{2}:?\d{2})?)?
              | \b\d{1,2}:\d{2}(?::\d{2})?(?:\s?[AaPp][Mm])?\b
              | \b1[5-9]\d{8}(?:\d{3})?\b
              | \b(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-z]*\.?\s\d{1,2}(?:,?\s\d{4})?\b",
            Why::Time,
        ),
        (
            r"(?x) \b[0-9a-fA-F]{8}-(?:[0-9a-fA-F]{4}-){3}[0-9a-fA-F]{12}\b
              | \b(?:toolu|msg|req|srvtoolu|call|sess|session|run)[_-][A-Za-z0-9_-]{6,}
              | \b[0-9a-f]*[0-9][0-9a-f]*\b
              | \b[A-Za-z0-9_-]*[0-9][A-Za-z0-9_-]{15,}\b",
            Why::RandomId,
        ),
    ]
    .map(|(pattern, why)| (Regex::new(pattern).expect("our patterns are right"), why))
});

/// If two texts differ only in things that change each time, which ones are the first ones that do.
fn only_changing(one: &str, other: &str) -> Option<(Why, String)> {
    let (mut one, mut other) = (one.to_owned(), other.to_owned());
    let mut first = None;
    for (pattern, why) in CHANGING.iter() {
        // A short number is a number: only what is long enough was drawn.
        let long = |found: &str| *why == Why::Time || found.len() >= 8;
        let all = |text: &str| -> Vec<String> {
            pattern.find_iter(text).map(|found| found.as_str().to_owned()).filter(|found| long(found)).collect()
        };
        let (had, has) = (all(&one), all(&other));
        if let Some((had, has)) = had.iter().zip(&has).find(|(had, has)| had != has) {
            // What was drawn can be a secret that we do not know, so of that only the beginning.
            let most = if *why == Why::Time { 40 } else { 12 };
            first.get_or_insert_with(|| (*why, format!("{} → {}", shorten(had, most), shorten(has, most))));
        }
        let mask = |text: &str| {
            let put = |found: &regex::Captures| if long(&found[0]) { "\0".to_owned() } else { found[0].to_owned() };
            pattern.replace_all(text, put).into_owned()
        };
        (one, other) = (mask(&one), mask(&other));
    }
    first.filter(|_| one == other)
}

fn find_causes(before: &Request, after: &Request, from: usize, causes: &mut Vec<Cause>) {
    let tools = |request: &Request| -> Vec<String> {
        request.blocks.iter().filter(|block| block.part == Part::Tools).map(|block| block.whose.clone()).collect()
    };
    let (had, has) = (tools(before), tools(after));
    let mut skip_tools = false;
    if had != has {
        skip_tools = true;
        let missing = |some: &[String], others: &[String]| -> Vec<String> {
            some.iter().filter(|name| !others.contains(name)).cloned().collect()
        };
        let (gone, new) = (missing(&had, &has), missing(&has, &had));
        let (why, what) = if gone.is_empty() && new.is_empty() {
            (Why::ToolOrder, "the same tools come in another order".to_owned())
        } else {
            let list = |what: &str, names: &[String]| match names {
                [] => String::new(),
                _ => format!("{what} {}", names.join(", ")),
            };
            let both = [list("without", &gone), list("with", &new)];
            (Why::ToolList, both.iter().filter(|text| !text.is_empty()).cloned().collect::<Vec<_>>().join("; "))
        };
        causes.push(Cause { place: "tools".to_owned(), why, what });
    }
    // What comes after the tools is compared from its own beginning, because a tool more moves all of it.
    let rest = |request: &Request| request.blocks.iter().take_while(|block| block.part == Part::Tools).count();
    let (skip, starts) = if skip_tools { ((rest(before), rest(after)), 0) } else { ((0, 0), from) };
    let pairs = before.blocks.iter().skip(skip.0).zip(after.blocks.iter().skip(skip.1)).skip(starts);
    let mut compared = 0;
    for (one, other) in pairs {
        compared += 1;
        if same(one, other) || causes.len() >= MOST_CAUSES {
            continue;
        }
        let place = other.place.clone();
        if one.ordered.is_some() && one.ordered == other.ordered {
            causes.push(Cause { place, why: Why::KeyOrder, what: "the same fields come in another order".to_owned() });
        } else if let Some((why, what)) = only_changing(&one.text, &other.text) {
            causes.push(Cause { place, why, what });
        } else if one.part == Part::Tools && other.part == Part::Tools {
            causes.push(Cause { place, why: Why::ToolDefinition, what: differ(&one.text, &other.text) });
        } else if one.part == Part::Text && one.text.trim_end_matches('\n') == other.text.trim_end_matches('\n') {
            // Only the end of the last line.
        } else {
            // From here on they are two different things, and there is no use in comparing them piece by piece.
            causes.push(Cause { place, why: Why::Text, what: differ(&one.text, &other.text) });
            return;
        }
    }
    let left = before.blocks.len() - skip.0;
    let first_missing = starts + compared;
    if first_missing < left && after.blocks.len() - skip.1 <= first_missing {
        let gone = &before.blocks[skip.0 + first_missing];
        causes.push(Cause {
            place: gone.place.clone(),
            why: Why::Shorter,
            what: "it is not there any more".to_owned(),
        });
    }
}

/// A few words of each text from where they begin to differ.
fn differ(one: &str, other: &str) -> String {
    let same: usize = one.chars().zip(other.chars()).take_while(|(a, b)| a == b).map(|(a, _)| a.len_utf8()).sum();
    // From the beginning of the word, so that what looks like a secret is whole and is seen as one.
    let start = one[..same].rfind(char::is_whitespace).map_or(0, |space| space + 1);
    let say = |text: &str| {
        let text = shorten(&text[start..], 40);
        if text.is_empty() { "nothing".to_owned() } else { format!("`{text}`") }
    };
    format!("{} → {}", say(one), say(other))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn request(name: &str, body: &serde_json::Value) -> Request {
        Request::read(name, &body.to_string()).unwrap().remove(0)
    }

    fn one(before: &serde_json::Value, after: &serde_json::Value) -> Pair {
        compare(&[request("a.json", before), request("b.json", after)]).unwrap().remove(0)
    }

    fn body(system: &str, tools: &[&str], messages: &[&str]) -> serde_json::Value {
        json!({
            "model": "claude-opus-5-6",
            "tools": tools.iter().map(|name| json!({ "name": name, "description": "d ".repeat(200) })).collect::<Vec<_>>(),
            "system": [{ "type": "text", "text": system }, { "type": "text", "text": "rules ".repeat(500) }],
            "messages": messages.iter().map(|text| json!({ "role": "user", "content": text })).collect::<Vec<_>>(),
        })
    }

    #[test]
    fn a_conversation_that_grows_is_stable() {
        let pair = one(&body("s", &["Bash"], &["one"]), &body("s", &["Bash"], &["one", "two"]));
        assert!(pair.stable && pair.causes.is_empty(), "{pair:?}");
        assert_eq!((pair.blocks, pair.lost_tokens, pair.marked_tokens), (4, 0, None));
        assert!(pair.stable_tokens < pair.all_tokens);
    }

    #[test]
    fn a_time_at_the_top_costs_everything_below() {
        let system = |time: &str| format!("It is {time}.");
        let pair = one(
            &body(&system("2026-12-24T10:00:00Z"), &["Bash"], &["one"]),
            &body(&system("2026-12-24T10:00:07Z"), &["Bash"], &["one", "two"]),
        );
        assert!(!pair.stable);
        assert_eq!(pair.parts_at.as_deref(), Some("system[0]"));
        assert_eq!(pair.causes.len(), 1, "{:?}", pair.causes);
        assert_eq!(pair.causes[0].why, Why::Time);
        assert!(pair.causes[0].what.contains("10:00:07"));
        // The rules are the same and are read again: 3000 characters.
        assert!((850..870).contains(&pair.lost_tokens), "{}", pair.lost_tokens);
    }

    #[test]
    fn ids_and_numbers_are_told_apart() {
        let id = |text: &str| format!("session {text} begins");
        for (had, has, why) in [
            ("0b5b2c1e-6f0a-4c1e-9d57-0a8f3a1c2b4d", "7c9e6679-7425-40de-944b-e07fc1f90ae7", Why::RandomId),
            ("toolu_01AbCdEfGh", "toolu_01XyZwVuTs", Why::RandomId),
            ("8f14e45fceea167a", "c9f0f895fb98ab91", Why::RandomId),
            ("1766570000", "1766570060", Why::Time),
            ("Dec 24, 2026", "Dec 25, 2026", Why::Time),
            ("12", "13", Why::Text),
            ("red", "blue", Why::Text),
        ] {
            let pair = one(&body(&id(had), &[], &["x"]), &body(&id(has), &[], &["x"]));
            assert_eq!(pair.causes.iter().map(|cause| cause.why).collect::<Vec<_>>(), [why], "{had} {has}");
        }
    }

    #[test]
    fn a_list_of_tools_that_changes_is_named() {
        let pair = one(&body("s", &["Bash", "Read"], &["x"]), &body("s", &["Bash", "mcp__a__b", "Read"], &["x"]));
        assert_eq!(pair.causes.len(), 1, "{:?}", pair.causes);
        assert_eq!((pair.causes[0].why, pair.causes[0].what.as_str()), (Why::ToolList, "with mcp__a__b"));
        assert_eq!(pair.parts_at.as_deref(), Some("tools[1] (mcp__a__b)"));
        let pair = one(&body("s", &["Bash", "Read"], &["x"]), &body("s", &["Read", "Bash"], &["x"]));
        assert_eq!(pair.causes[0].why, Why::ToolOrder);
        assert_eq!(pair.blocks, 0);
    }

    #[test]
    fn the_order_of_the_fields_counts() {
        let read = |schema: &str| {
            let text = format!(r#"{{"tools": [{{"name": "A", "input_schema": {schema}}}], "messages": []}}"#);
            Request::read("x.json", &text).unwrap().remove(0)
        };
        let two = [
            read(r#"{"type": "object", "a": {"b": 1, "c": 2}}"#),
            read(r#"{"type": "object", "a": {"c": 2, "b": 1}}"#),
        ];
        let pair = compare(&two).unwrap().remove(0);
        assert_eq!(pair.causes[0].why, Why::KeyOrder);
        assert!(compare(&[two[0].clone(), read(r#"{"type":"object","a":{"b":1,"c":2}}"#)]).unwrap()[0].stable);
        let other = compare(&[two[0].clone(), read(r#"{"type": "object", "a": {"b": 1}}"#)]).unwrap().remove(0);
        assert_eq!(other.causes[0].why, Why::ToolDefinition);
    }

    #[test]
    fn what_is_around_the_prompt_counts_too() {
        let mut after = body("s", &[], &["x"]);
        after["model"] = "claude-sonnet-5-6".into();
        after["tool_choice"] = json!({ "type": "any" });
        let pair = one(&body("s", &[], &["x"]), &after);
        assert!(!pair.stable);
        assert_eq!(pair.parts_at, None);
        assert_eq!(pair.causes.iter().map(|cause| cause.place.as_str()).collect::<Vec<_>>(), ["model", "tool_choice"]);
    }

    #[test]
    fn marks_say_what_the_cache_can_give() {
        let mark = |mut body: serde_json::Value, message: usize| {
            let text = body["messages"][message]["content"].take();
            body["messages"][message]["content"] =
                json!([{ "type": "text", "text": text, "cache_control": { "type": "ephemeral" } }]);
            body
        };
        let words: Vec<String> = (0..40).map(|number| format!("message {number}")).collect();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        // The mark moves, and what it marks is the same.
        let near = one(&mark(body("s", &[], &words[..2]), 1), &mark(body("s", &[], &words[..4]), 3));
        assert!(near.stable);
        assert_eq!(near.marked_tokens, Some(near.stable_tokens));
        // Too many blocks later nobody finds it.
        let far = one(&mark(body("s", &[], &words[..2]), 1), &mark(body("s", &[], &words), 39));
        assert!(far.stable);
        assert_eq!(far.marked_tokens, Some(0));
        let mut whole = body("s", &[], &words[..2]);
        whole["cache_control"] = json!({ "type": "ephemeral" });
        assert!(one(&whole, &whole).marked_tokens.unwrap() > 0);
    }

    #[test]
    fn texts_are_compared_line_by_line() {
        let read = |name: &str, text: &str| Request::read(name, text).unwrap().remove(0);
        let grown = compare(&[read("a.md", "one\ntwo"), read("b.md", "one\ntwo\nthree\n")]).unwrap().remove(0);
        assert!(grown.stable, "{grown:?}");
        let changed = compare(&[read("a.md", "one\nat 10:15\nthe rest\n"), read("b.md", "one\nat 10:16\nthe rest\n")]);
        let changed = changed.unwrap().remove(0);
        assert_eq!((changed.blocks, changed.parts_at.as_deref()), (1, Some("line 2")));
        assert_eq!(changed.lost_tokens, 3);
        let shorter = compare(&[read("a.md", "one\ntwo\n"), read("b.md", "one\n")]).unwrap().remove(0);
        assert_eq!((shorter.stable, shorter.causes[0].why), (false, Why::Shorter));
    }

    #[test]
    fn a_file_with_many_requests() {
        let text = format!("{}\n\n{}\n", body("s", &[], &["x"]), body("s", &[], &["x", "y"]));
        let all = Request::read("log.jsonl", &text).unwrap();
        assert_eq!(all.iter().map(|one| one.name.as_str()).collect::<Vec<_>>(), ["log.jsonl:1", "log.jsonl:3"]);
        assert!(Request::read("log.jsonl", "{\"a\": 1}\n").is_err());
        assert!(compare(&all[..1]).is_err());
    }

    #[test]
    fn an_image_is_not_counted_by_its_letters() {
        let data = "iVBOR".repeat(100_000);
        let image = json!({ "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": data } });
        let body = json!({ "messages": [{ "role": "user", "content": [image] }] });
        let pair = one(&body, &body);
        assert!((1500..1600).contains(&pair.stable_tokens), "{}", pair.stable_tokens);
    }

    #[test]
    fn a_secret_is_not_shown() {
        let key = |fill: &str| format!("the key is sk-ant-{} for all", fill.repeat(8));
        let pair = one(&body(&key("a1B2"), &[], &["x"]), &body(&key("c3D4"), &[], &["x"]));
        assert!(!pair.causes[0].what.contains("a1B2") && !pair.causes[0].what.contains("c3D4"), "{:?}", pair.causes);
    }
}
