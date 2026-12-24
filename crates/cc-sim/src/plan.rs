//! An answer as the pieces that it goes out in, each with its moment, worked out before the first one leaves.

use crate::random::Random;
use crate::request::{Asked, estimate};
use crate::scenario::{Block, Defaults, Fail, Rule};
use bytes::Bytes;
use lab_core::event::{ChunkOf, Usage};
use regex::Regex;
use serde_json::{Value, json};
use std::time::Duration;

/// Words that mean nothing. Each one counts as a token.
const WORDS: [&str; 24] = [
    "a", "light", "field", "moves", "over", "the", "stone", "and", "some", "water", "goes", "under", "it", "while",
    "two", "birds", "wait", "for", "wind", "in", "tall", "grass", "near", "home",
];

/// One thing that leaves at one moment.
#[derive(Debug, Clone)]
pub struct Step {
    /// When, from the request.
    pub at: Duration,
    /// What leaves.
    pub bytes: Bytes,
    /// If it is a piece of what the model says: of what, and how many bytes of text.
    pub piece: Option<(ChunkOf, u64)>,
}

/// How an answer ends.
#[derive(Debug, Clone, PartialEq)]
pub enum End {
    /// As it should.
    Whole,
    /// The connection is cut after the last step.
    Cut,
    /// The last step is an error of this type.
    Error(String),
}

/// A whole answer.
#[derive(Debug, Clone)]
pub struct Plan {
    /// The pieces, for whoever wants a stream.
    pub steps: Vec<Step>,
    /// The message, for whoever wants it at once.
    pub message: Value,
    /// When the first event leaves.
    pub first: Duration,
    /// When the last one leaves.
    pub last: Duration,
    /// The tokens that it says that it counted.
    pub usage: Usage,
    /// Why the model stopped.
    pub stop_reason: String,
    /// How it ends.
    pub end: End,
}

/// The text of a block in the pieces in which it leaves, and how many tokens each one has.
type Pieces = Vec<(String, u64)>;

/// What one block is, once everything is decided.
struct Ready {
    of: ChunkOf,
    start: Value,
    whole: Value,
    pieces: Pieces,
}

/// Puts moments to the pieces.
struct Pace {
    at: f64,
    ms_per_token: f64,
    jitter: f64,
}

impl Pace {
    fn vary(&self, wait: f64, random: &mut Random) -> f64 {
        wait * (1.0 + self.jitter * (2.0 * random.share() - 1.0))
    }

    fn now(&self) -> Duration {
        Duration::from_secs_f64(self.at / 1000.0)
    }
}

impl Plan {
    /// What this rule answers to this. The same numbers in `random` give the same answer.
    pub fn new(rule: &Rule, defaults: &Defaults, asked: &Asked, mut random: Random) -> Self {
        let blocks: Vec<Ready> =
            rule.answer.iter().map(|block| ready(block, asked, defaults.piece_tokens as usize, &mut random)).collect();
        let written: u64 = blocks.iter().flat_map(|block| &block.pieces).map(|(_, tokens)| tokens).sum();
        let usage = Usage {
            input: rule.usage.input.unwrap_or(asked.tokens),
            output: rule.usage.output.unwrap_or(written),
            cache_read: rule.usage.cache_read,
            cache_write: rule.usage.cache_write,
        };
        let has_tool = blocks.iter().any(|block| block.of == ChunkOf::ToolInput);
        let stop_reason =
            rule.stop_reason.clone().unwrap_or_else(|| if has_tool { "tool_use" } else { "end_turn" }.to_owned());
        let (most, end) = match &rule.fail {
            Some(Fail::Cut { after_tokens }) => (*after_tokens, End::Cut),
            Some(Fail::Error { after_tokens, kind }) => (*after_tokens, End::Error(kind.clone())),
            _ => (u64::MAX, End::Whole),
        };

        let mut pace = Pace {
            at: 0.0,
            ms_per_token: 1000.0 / rule.tokens_per_second.unwrap_or(defaults.tokens_per_second),
            jitter: defaults.jitter,
        };
        pace.at = pace.vary(rule.first_event_ms.unwrap_or(defaults.first_event_ms), &mut random);
        let first = pace.now();

        let mut message = json!({
            "id": random.name("msg"), "type": "message", "role": "assistant", "model": asked.model, "content": [],
            "stop_reason": null, "stop_sequence": null, "usage": counted(&usage, 1),
        });
        let mut steps = vec![Step {
            at: first,
            bytes: event("message_start", &json!({ "type": "message_start", "message": message })),
            piece: None,
        }];
        let mut told = 0;
        'blocks: for (index, block) in blocks.iter().enumerate() {
            let mut say =
                |at, name: &str, data: Value, piece| steps.push(Step { at, bytes: event(name, &data), piece });
            say(
                pace.now(),
                "content_block_start",
                json!({ "type": "content_block_start", "index": index, "content_block": block.start }),
                None,
            );
            for (text, tokens) in &block.pieces {
                if told >= most {
                    break 'blocks;
                }
                told += tokens;
                pace.at += pace.vary(*tokens as f64 * pace.ms_per_token, &mut random);
                let delta = match block.of {
                    ChunkOf::Thinking => json!({ "type": "thinking_delta", "thinking": text }),
                    ChunkOf::ToolInput => json!({ "type": "input_json_delta", "partial_json": text }),
                    _ => json!({ "type": "text_delta", "text": text }),
                };
                say(
                    pace.now(),
                    "content_block_delta",
                    json!({ "type": "content_block_delta", "index": index, "delta": delta }),
                    Some((block.of, text.len() as u64)),
                );
            }
            if block.of == ChunkOf::Thinking {
                let delta = json!({ "type": "signature_delta", "signature": block.whole["signature"] });
                say(
                    pace.now(),
                    "content_block_delta",
                    json!({ "type": "content_block_delta", "index": index, "delta": delta }),
                    None,
                );
            }
            say(pace.now(), "content_block_stop", json!({ "type": "content_block_stop", "index": index }), None);
        }
        match &end {
            End::Whole => {
                let mut delta = json!({ "stop_reason": stop_reason, "stop_sequence": null });
                if let Some(details) = &rule.stop_details {
                    delta["stop_details"] = details.clone();
                }
                let usage = counted(&usage, usage.output);
                let data = json!({ "type": "message_delta", "delta": delta, "usage": usage });
                steps.push(Step { at: pace.now(), bytes: event("message_delta", &data), piece: None });
                let data = json!({ "type": "message_stop" });
                steps.push(Step { at: pace.now(), bytes: event("message_stop", &data), piece: None });
            }
            End::Cut => {}
            End::Error(kind) => {
                steps.push(Step {
                    at: pace.now(),
                    bytes: event("error", &problem(kind, "cc-sim was told to fail here", None)),
                    piece: None,
                });
            }
        }
        message["content"] = blocks.iter().map(|block| block.whole.clone()).collect();
        message["stop_reason"] = json!(stop_reason);
        if let Some(details) = &rule.stop_details {
            message["stop_details"] = details.clone();
        }
        message["usage"] = counted(&usage, usage.output);
        Self { steps, message, first, last: pace.now(), usage, stop_reason, end }
    }
}

/// An error, as the API writes them.
pub fn problem(kind: &str, message: &str, request: Option<&str>) -> Value {
    let mut whole = json!({ "type": "error", "error": { "type": kind, "message": message } });
    if let Some(request) = request {
        whole["request_id"] = json!(request);
    }
    whole
}

/// One event of a stream.
pub fn event(name: &str, data: &Value) -> Bytes {
    Bytes::from(format!("event: {name}\ndata: {data}\n\n"))
}

/// The tokens, as the API writes them.
fn counted(usage: &Usage, output: u64) -> Value {
    json!({
        "input_tokens": usage.input,
        "cache_creation_input_tokens": usage.cache_write,
        "cache_read_input_tokens": usage.cache_read,
        "cache_creation": { "ephemeral_5m_input_tokens": usage.cache_write, "ephemeral_1h_input_tokens": 0 },
        "output_tokens": output,
        "service_tier": "standard",
    })
}

fn ready(block: &Block, asked: &Asked, piece: usize, random: &mut Random) -> Ready {
    if let Some(tokens) = block.thinking {
        let pieces = babble(tokens, piece, random);
        let signature = random.name("signature");
        return Ready {
            of: ChunkOf::Thinking,
            start: json!({ "type": "thinking", "thinking": "", "signature": "" }),
            whole: json!({ "type": "thinking", "thinking": joined(&pieces), "signature": signature }),
            pieces,
        };
    }
    if let Some(tool) = &block.tool {
        let id = random.name("toolu");
        let input = write_out(block.input.clone().unwrap_or_else(|| json!({})), asked, random);
        return Ready {
            of: ChunkOf::ToolInput,
            start: json!({ "type": "tool_use", "id": id, "name": tool, "input": {} }),
            whole: json!({ "type": "tool_use", "id": id, "name": tool, "input": input }),
            pieces: cut(&input.to_string(), piece),
        };
    }
    let pieces = match block.tokens {
        Some(tokens) => babble(tokens, piece, random),
        None => cut(block.text.as_deref().unwrap_or_default(), piece),
    };
    Ready {
        of: ChunkOf::Text,
        start: json!({ "type": "text", "text": "" }),
        whole: json!({ "type": "text", "text": joined(&pieces) }),
        pieces,
    }
}

fn joined(pieces: &Pieces) -> String {
    pieces.iter().map(|(text, _)| text.as_str()).collect()
}

/// So many tokens of words that mean nothing.
fn babble(tokens: u64, piece: usize, random: &mut Random) -> Pieces {
    let mut pieces = Vec::new();
    let mut left = tokens;
    while left > 0 {
        let now = left.min(piece as u64);
        let mut text = String::new();
        for _ in 0..now {
            text.push_str(random.one_of(&WORDS));
            text.push(' ');
        }
        left -= now;
        pieces.push((text, now));
    }
    pieces
}

/// A text that somebody wrote, in pieces of about this many tokens.
fn cut(text: &str, piece: usize) -> Pieces {
    let mut pieces = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let mut end = rest.len().min(piece.saturating_mul(4));
        while !rest.is_char_boundary(end) {
            end += 1;
        }
        let (now, later) = rest.split_at(end);
        pieces.push((now.to_owned(), estimate(now.len())));
        rest = later;
    }
    pieces
}

/// The first thing like this in what the tools have just answered, or in what somebody has just said. Nothing is an
/// empty text, and whoever uses the tool with that hears that it is wrong.
fn find(pattern: &str, asked: &Asked) -> String {
    // `Rule::check` has seen that it is a good one.
    let Ok(pattern) = Regex::new(pattern) else { return String::new() };
    let mut said = asked.results.iter().map(|result| &result.text).chain([&asked.text]);
    let found = said.find_map(|text| pattern.captures(text));
    found.and_then(|all| all.get(1).or(all.get(0)).map(|one| one.as_str().to_owned())).unwrap_or_default()
}

/// Puts words where the input of a tool says `$tokens`, and what was found where it says `$find`.
fn write_out(input: Value, asked: &Asked, random: &mut Random) -> Value {
    match input {
        Value::Object(fields) if fields.get("$find").is_some_and(Value::is_string) => {
            Value::String(find(fields["$find"].as_str().unwrap_or_default(), asked))
        }
        Value::Object(fields) => match fields.get("$tokens").and_then(Value::as_u64) {
            Some(tokens) => Value::String(joined(&babble(tokens, 64, random))),
            None => {
                Value::Object(fields.into_iter().map(|(name, value)| (name, write_out(value, asked, random))).collect())
            }
        },
        Value::Array(all) => all.into_iter().map(|one| write_out(one, asked, random)).collect(),
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Scenario;
    use proptest::prelude::*;

    fn plan(rule: &str) -> Plan {
        let scenario = Scenario::parse(&format!("[[rule]]\nname = \"a\"\n{rule}"), &Default::default()).unwrap();
        let asked = Asked { model: "m".into(), tokens: 11, ..Default::default() };
        Plan::new(&scenario.rules[0], &scenario.defaults, &asked, Random::of(&[1]))
    }

    /// Reads a stream as a client does, and gives back the message.
    fn read(plan: &Plan) -> Value {
        let mut message = Value::Null;
        let mut inputs = std::collections::BTreeMap::<u64, String>::new();
        for step in &plan.steps {
            let text = std::str::from_utf8(&step.bytes).unwrap();
            let (name, data) = text.strip_prefix("event: ").unwrap().split_once("\ndata: ").unwrap();
            let data: Value = serde_json::from_str(data.strip_suffix("\n\n").unwrap()).unwrap();
            assert_eq!(data["type"], name);
            let index = data["index"].as_u64().unwrap_or(0);
            let add = |to: &mut Value, more: &Value| {
                *to = json!(format!("{}{}", to.as_str().unwrap(), more.as_str().unwrap()))
            };
            match name {
                "message_start" => message = data["message"].clone(),
                "content_block_start" => message["content"].as_array_mut().unwrap().push(data["content_block"].clone()),
                "content_block_delta" => {
                    let block = &mut message["content"][index as usize];
                    let delta = &data["delta"];
                    match delta["type"].as_str().unwrap() {
                        "text_delta" => add(&mut block["text"], &delta["text"]),
                        "thinking_delta" => add(&mut block["thinking"], &delta["thinking"]),
                        "signature_delta" => add(&mut block["signature"], &delta["signature"]),
                        "input_json_delta" => {
                            inputs.entry(index).or_default().push_str(delta["partial_json"].as_str().unwrap());
                        }
                        other => panic!("{other}"),
                    }
                }
                "message_delta" => {
                    message["stop_reason"] = data["delta"]["stop_reason"].clone();
                    message["usage"] = data["usage"].clone();
                }
                _ => {}
            }
        }
        for (index, input) in inputs {
            message["content"][index as usize]["input"] = serde_json::from_str(&input).unwrap();
        }
        message
    }

    #[test]
    fn the_pieces_put_together_are_the_message() {
        let plan = plan(
            r#"answer = [
                { thinking = 30 }, { text = "Añado «ñ» y 語 to the file, piece by piece." }, { tokens = 9 },
                { tool = "Write", input = { file_path = "/a", content = { "$tokens" = 70 } } }, { tool = "Bash" },
            ]"#,
        );
        assert_eq!(read(&plan), plan.message);
        assert_eq!(plan.stop_reason, "tool_use");
        assert_eq!(plan.message["content"][3]["input"]["content"].as_str().unwrap().split_whitespace().count(), 70);
        assert_eq!(plan.usage.input, 11);
    }

    #[test]
    fn what_a_tool_answered_can_be_used_again() {
        let rule = r#"answer = [{ tool = "TaskStop", input = { task_id = { "$find" = "agentId: (\\w+)" }, a = { "$find" = "no" } } }]"#;
        let scenario = Scenario::parse(&format!("[[rule]]\nname = \"a\"\n{rule}"), &Default::default()).unwrap();
        let result = |text: &str| crate::request::ToolResult { tool: None, text: text.into(), failed: false };
        let asked = Asked { results: vec![result("nothing"), result("agentId: a17f. Go on.")], ..Default::default() };
        let plan = Plan::new(&scenario.rules[0], &scenario.defaults, &asked, Random::of(&[1]));
        assert_eq!(plan.message["content"][0]["input"], json!({ "task_id": "a17f", "a": "no" }));
    }

    #[test]
    fn a_refusal_brings_its_details_at_the_end() {
        let plan = plan(
            r#"answer = [{ tokens = 3 }]
            stop_reason = "refusal"
            stop_details = { type = "refusal", category = "cyber", explanation = "No." }"#,
        );
        let last = std::str::from_utf8(&plan.steps[plan.steps.len() - 2].bytes).unwrap();
        assert!(last.contains(r#""category":"cyber""#), "{last}");
        assert_eq!(plan.message["stop_details"]["type"], "refusal");
    }

    #[test]
    fn it_takes_the_time_that_the_speed_says() {
        let plan = plan("answer = [{ tokens = 200 }]\nfirst_event_ms = 500\ntokens_per_second = 100");
        assert_eq!(plan.first, Duration::from_millis(500));
        assert!((plan.last.as_secs_f64() - 2.5).abs() < 1e-6, "{:?}", plan.last);
        assert_eq!(plan.usage.output, 200);
    }

    #[test]
    fn what_fails_in_the_middle_does_not_end_well() {
        for (fail, end) in [
            ("{ cut = { after_tokens = 8 } }", End::Cut),
            ("{ error = { after_tokens = 8, type = \"overloaded_error\" } }", End::Error("overloaded_error".into())),
        ] {
            let plan = plan(&format!("answer = [{{ tokens = 100 }}]\nfail = {fail}"));
            assert_eq!(plan.end, end);
            assert_eq!(plan.steps.iter().filter(|step| step.piece.is_some()).count(), 2);
            assert!(!plan.steps.iter().any(|step| step.bytes.starts_with(b"event: message_stop")));
        }
    }

    proptest! {
        #[test]
        fn a_text_survives_being_cut(text in "\\PC{0,200}", piece in 1usize..9) {
            let pieces = cut(&text, piece);
            prop_assert_eq!(joined(&pieces), text);
            prop_assert!(pieces.iter().all(|(text, tokens)| !text.is_empty() && *tokens > 0));
        }
    }
}
