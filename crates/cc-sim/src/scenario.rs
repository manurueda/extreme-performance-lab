//! What to answer to what, as a TOML file.
//!
//! The first rule that fits a request answers it. README.md has every field with an example.

use regex::Regex;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

/// The most tokens that one answer may have. A real one has at most 128,000.
const MOST_TOKENS: u64 = 1_000_000;

/// A whole script.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scenario {
    /// Everything that varies comes from this number.
    #[serde(default)]
    pub seed: u64,
    /// What the rules do not say.
    #[serde(default)]
    pub defaults: Defaults,
    /// How much may be asked in how much time.
    #[serde(default, rename = "limit")]
    pub limits: Vec<Limit>,
    /// What to answer to what. The first one that fits.
    #[serde(rename = "rule")]
    pub rules: Vec<Rule>,
}

/// What the rules do not say.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Defaults {
    /// From the request to the first event of the answer.
    pub first_event_ms: f64,
    /// How fast the answer comes after that.
    pub tokens_per_second: f64,
    /// How many tokens there are in a piece of the stream.
    pub piece_tokens: u32,
    /// How much every wait varies, from 0 (nothing) to 1 (between nothing and the double).
    pub jitter: f64,
    /// Headers of every answer, such as those that tell how much of a limit is used.
    pub headers: BTreeMap<String, String>,
}

impl Default for Defaults {
    fn default() -> Self {
        Self { first_event_ms: 50.0, tokens_per_second: 1000.0, piece_tokens: 4, jitter: 0.0, headers: BTreeMap::new() }
    }
}

/// How much may be asked in a window of time that goes along with the clock. Who asks for more gets a 429.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limit {
    /// What to call it in the events.
    pub name: String,
    /// How long the window is.
    pub window_ms: u64,
    /// How many requests fit in it.
    pub requests: Option<u64>,
    /// How many tokens that do not come from the cache fit in it.
    pub input_tokens: Option<u64>,
    /// How many written tokens fit in it.
    pub output_tokens: Option<u64>,
}

/// What to answer to some requests.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    /// What to call it in the report.
    pub name: String,
    /// Which requests it is for. All of them, if it does not say.
    #[serde(default)]
    pub when: When,
    /// How many requests it answers. After those, it is as if it was not there.
    pub times: Option<u64>,
    /// Whether the report calls it a problem if nobody ever asks for it.
    #[serde(default)]
    pub expected: bool,
    /// What the model says, one block after another.
    #[serde(default)]
    pub answer: Vec<Block>,
    /// Why it stops. If it does not say: `tool_use` if there is a tool in the answer, and if not `end_turn`.
    pub stop_reason: Option<String>,
    /// What the API says besides of why it stops, as it is: with `refusal`, a `type`, a `category` and an `explanation`.
    pub stop_details: Option<serde_json::Value>,
    /// What goes wrong.
    pub fail: Option<Fail>,
    /// The tokens that it says that it counted.
    #[serde(default)]
    pub usage: Tokens,
    /// Instead of the one of the defaults.
    pub first_event_ms: Option<f64>,
    /// Instead of the one of the defaults.
    pub tokens_per_second: Option<f64>,
    /// Headers of this answer, besides those of the defaults.
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
}

/// Which requests a rule is for. All that it says has to be true.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct When {
    /// `main` or `sub`.
    pub agent: Option<Who>,
    /// What Claude Code calls the type of the agent. Only there with `CLAUDE_CODE_GATEWAY_HINT_HEADERS=1`.
    pub agent_type: Option<String>,
    /// What the request is for: `main`, `subagent`, `compaction`, `auxiliary`… Only there with that same variable.
    pub class: Option<String>,
    /// How many answers there are in the conversation, with this one. The first request has turn 1.
    pub turn: Option<u64>,
    /// The same, or more.
    pub turn_from: Option<u64>,
    /// In the first thing that somebody said: the task, or what a subagent was told.
    pub prompt: Option<Pattern>,
    /// In the last thing that somebody said.
    pub text: Option<Pattern>,
    /// In one of the results of tools that come with this request.
    pub tool_result: Option<Pattern>,
    /// One of the tools whose results come with this request.
    pub after_tool: Option<String>,
    /// Whether one of those results is an error.
    pub tool_failed: Option<bool>,
    /// The model has this tool.
    pub has_tool: Option<String>,
    /// In the name of the model.
    pub model: Option<Pattern>,
}

/// Who asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Who {
    /// The main agent.
    Main,
    /// Any subagent.
    Sub,
}

/// A regular expression.
#[derive(Debug, Clone)]
pub struct Pattern(Regex);

impl Pattern {
    /// Whether it is somewhere in this text.
    pub fn is_in(&self, text: &str) -> bool {
        self.0.is_match(text)
    }
}

impl<'de> Deserialize<'de> for Pattern {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let text = String::deserialize(from)?;
        Regex::new(&text).map(Self).map_err(serde::de::Error::custom)
    }
}

/// One block of an answer. It has one of `text`, `tokens`, `thinking` and `tool`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Block {
    /// These words.
    pub text: Option<String>,
    /// This many tokens of words that mean nothing.
    pub tokens: Option<u64>,
    /// This many tokens of reasoning that means nothing.
    pub thinking: Option<u64>,
    /// The use of this tool.
    pub tool: Option<String>,
    /// With this. Where a text of N tokens is wanted, `{ "$tokens" = N }`. Where something that a tool has just answered
    /// is wanted, `{ "$find" = "a regular expression" }`: its first group, or all that it finds.
    pub input: Option<serde_json::Value>,
}

/// What goes wrong.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Fail {
    /// An answer of HTTP that is an error.
    Http {
        /// 429, 529, 500…
        status: u16,
        /// The header `retry-after`, in seconds.
        retry_after_s: Option<u64>,
        /// The header `x-should-retry`.
        should_retry: Option<bool>,
        /// The words of the error.
        message: Option<String>,
    },
    /// The connection ends without any answer.
    Refuse,
    /// The connection ends in the middle of an answer.
    Cut {
        /// After this many tokens.
        after_tokens: u64,
    },
    /// An error comes in the middle of an answer, as an event.
    Error {
        /// After this many tokens.
        after_tokens: u64,
        /// Such as `overloaded_error`.
        #[serde(rename = "type")]
        kind: String,
    },
}

/// The tokens that an answer says that it counted. What is not there is worked out from the sizes.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Tokens {
    /// That did not come from the cache.
    pub input: Option<u64>,
    /// Written.
    pub output: Option<u64>,
    /// Read from the cache.
    pub cache_read: u64,
    /// Written to the cache.
    pub cache_write: u64,
}

impl Scenario {
    /// Reads a script, and puts the values where it says `${name}`.
    pub fn parse(text: &str, values: &BTreeMap<String, String>) -> Result<Self, String> {
        // First TOML and then the values, so that a value cannot change what the file says.
        let mut tree: serde_json::Value = toml_to_json(text)?;
        fill(&mut tree, values)?;
        let scenario: Self = serde_json::from_value(tree).map_err(|problem| problem.to_string())?;
        scenario.check()?;
        Ok(scenario)
    }

    /// Reads the script in a file.
    pub fn open(path: &Path, values: &BTreeMap<String, String>) -> Result<Self, lab_core::Error> {
        let text = std::fs::read_to_string(path).map_err(|source| lab_core::Error::file(path, source))?;
        Self::parse(&text, values).map_err(|problem| lab_core::Error::content(path, problem))
    }

    fn check(&self) -> Result<(), String> {
        let good = |what: &str, value: f64, most: f64| {
            if value.is_finite() && value >= 0.0 && value <= most {
                Ok(())
            } else {
                Err(format!("{what}: {value} is not from 0 to {most}"))
            }
        };
        const HOUR: f64 = 3_600_000.0;
        good("defaults.first_event_ms", self.defaults.first_event_ms, HOUR)?;
        good("defaults.jitter", self.defaults.jitter, 1.0)?;
        if self.defaults.piece_tokens == 0 {
            return Err("defaults.piece_tokens: a piece has at least one token".into());
        }
        let speeds =
            self.rules.iter().filter_map(|rule| rule.tokens_per_second).chain([self.defaults.tokens_per_second]);
        for speed in speeds {
            if !(speed.is_finite() && speed >= 0.01) {
                return Err(format!("tokens_per_second: {speed} is not a speed"));
            }
        }
        if self.rules.is_empty() {
            return Err("a scenario has at least one [[rule]]".into());
        }
        for limit in &self.limits {
            if limit.window_ms == 0 || (limit.requests, limit.input_tokens, limit.output_tokens) == (None, None, None) {
                return Err(format!(
                    "limit {}: it needs a window, and requests, input_tokens or output_tokens",
                    limit.name
                ));
            }
        }
        let headers = self.rules.iter().flat_map(|rule| &rule.headers).chain(&self.defaults.headers);
        for (name, value) in headers {
            if hyper::header::HeaderName::try_from(name).is_err()
                || hyper::header::HeaderValue::try_from(value).is_err()
            {
                return Err(format!("headers: {name:?} is not a header"));
            }
        }
        for rule in &self.rules {
            rule.check().map_err(|problem| format!("rule {:?}: {problem}", rule.name))?;
            good("first_event_ms", rule.first_event_ms.unwrap_or(0.0), HOUR)?;
        }
        Ok(())
    }
}

impl Rule {
    fn check(&self) -> Result<(), String> {
        let whole = matches!(self.fail, Some(Fail::Http { .. } | Fail::Refuse));
        match (self.answer.is_empty(), whole) {
            (true, false) => {
                return Err("it says nothing: it needs an answer, or fail.http, or fail = \"refuse\"".into());
            }
            (false, true) => return Err("it has an answer, and with this fail nobody would see it".into()),
            _ => {}
        }
        if let Some(Fail::Http { status, .. }) = self.fail
            && !(400..600).contains(&status)
        {
            return Err(format!("fail.http.status: {status} is not an error"));
        }
        let mut tokens = 0u64;
        for block in &self.answer {
            let kinds = [block.text.is_some(), block.tokens.is_some(), block.thinking.is_some(), block.tool.is_some()];
            if kinds.iter().filter(|there| **there).count() != 1 {
                return Err("a block has one of text, tokens, thinking and tool".into());
            }
            if block.input.is_some() && block.tool.is_none() {
                return Err("only a tool has an input".into());
            }
            if block.input.as_ref().is_some_and(|input| !input.is_object()) {
                return Err("the input of a tool is a table".into());
            }
            block.input.as_ref().map_or(Ok(()), good_patterns)?;
            let inside = block.input.as_ref().map_or(0, asked_tokens);
            tokens = [block.tokens.unwrap_or(0), block.thinking.unwrap_or(0), inside]
                .into_iter()
                .fold(tokens, u64::saturating_add);
        }
        if tokens > MOST_TOKENS {
            return Err(format!("an answer has at most {MOST_TOKENS} tokens"));
        }
        Ok(())
    }
}

/// How many tokens `$tokens` asks for in the input of a tool.
fn asked_tokens(input: &serde_json::Value) -> u64 {
    match input {
        serde_json::Value::Object(fields) => match fields.get("$tokens").and_then(serde_json::Value::as_u64) {
            Some(tokens) => tokens,
            None => fields.values().map(asked_tokens).fold(0, u64::saturating_add),
        },
        serde_json::Value::Array(all) => all.iter().map(asked_tokens).fold(0, u64::saturating_add),
        _ => 0,
    }
}

/// Whether every `$find` in the input of a tool is a regular expression.
fn good_patterns(input: &serde_json::Value) -> Result<(), String> {
    match input {
        serde_json::Value::Object(fields) => match fields.get("$find").and_then(serde_json::Value::as_str) {
            Some(pattern) => Regex::new(pattern).map(drop).map_err(|problem| format!("$find: {problem}")),
            None => fields.values().try_for_each(good_patterns),
        },
        serde_json::Value::Array(all) => all.iter().try_for_each(good_patterns),
        _ => Ok(()),
    }
}

fn toml_to_json(text: &str) -> Result<serde_json::Value, String> {
    toml::from_str(text).map_err(|problem| problem.to_string())
}

/// Puts the values where a text says `${name}`.
fn fill(tree: &mut serde_json::Value, values: &BTreeMap<String, String>) -> Result<(), String> {
    match tree {
        serde_json::Value::String(text) => {
            let mut done = String::with_capacity(text.len());
            let mut rest = text.as_str();
            while let Some((before, after)) = rest.split_once("${") {
                let (name, after) = after.split_once('}').ok_or_else(|| format!("{text:?}: a ${{ without its }}"))?;
                let value =
                    values.get(name).ok_or_else(|| format!("nobody said what ${{{name}}} is: --set {name}=…"))?;
                done.push_str(before);
                done.push_str(value);
                rest = after;
            }
            done.push_str(rest);
            *text = done;
        }
        serde_json::Value::Array(all) => all.iter_mut().try_for_each(|one| fill(one, values))?,
        serde_json::Value::Object(all) => all.values_mut().try_for_each(|one| fill(one, values))?,
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Scenario, String> {
        Scenario::parse(text, &[("dir".to_owned(), "/a \"b\"\n[c]".to_owned())].into())
    }

    #[test]
    fn a_value_stays_a_value() {
        let scenario = parse(
            r#"
            [[rule]]
            name = "write"
            answer = [{ tool = "Write", input = { file_path = "${dir}/x", content = { "$tokens" = 9 } } }]
            "#,
        )
        .unwrap();
        let input = scenario.rules[0].answer[0].input.as_ref().unwrap();
        assert_eq!(input["file_path"], "/a \"b\"\n[c]/x");
        assert_eq!(asked_tokens(input), 9);
    }

    #[test]
    fn what_is_wrong_is_said() {
        for (text, problem) in [
            ("", "rule"),
            ("rule = []", "at least one"),
            ("[[rule]]\nname = \"a\"", "says nothing"),
            ("[[rule]]\nname = \"a\"\nanswer = [{ text = \"${nobody}\" }]", "nobody"),
            ("[[rule]]\nname = \"a\"\nanswer = [{ text = \"${open\" }]", "without"),
            ("[[rule]]\nname = \"a\"\nanswer = [{ text = \"x\", tokens = 3 }]", "one of"),
            ("[[rule]]\nname = \"a\"\nanswer = [{ tokens = 3, input = {} }]", "only a tool"),
            ("[[rule]]\nname = \"a\"\nanswer = [{ tokens = 3000000 }]", "at most"),
            ("[[rule]]\nname = \"a\"\nwhen = { text = \"(\" }\nanswer = [{ tokens = 3 }]", "regex"),
            ("[[rule]]\nname = \"a\"\nanswer = [{ tool = \"A\", input = { b = [{ \"$find\" = \"(\" }] } }]", "$find"),
            ("[[rule]]\nname = \"a\"\nwhen = { nobody = 1 }\nanswer = [{ tokens = 3 }]", "unknown field"),
            ("[[rule]]\nname = \"a\"\nfail = { http = { status = 200 } }", "not an error"),
            ("[[rule]]\nname = \"a\"\nfail = \"refuse\"\nanswer = [{ tokens = 3 }]", "nobody would see"),
            ("[[rule]]\nname = \"a\"\ntokens_per_second = 0\nanswer = [{ tokens = 3 }]", "not a speed"),
            (
                "[defaults]\nheaders = { \"a b\" = \"c\" }\n[[rule]]\nname = \"a\"\nanswer = [{ tokens = 3 }]",
                "not a header",
            ),
        ] {
            let said = parse(text).unwrap_err();
            assert!(said.contains(problem), "{text}\n→ {said}");
        }
    }

    #[test]
    fn the_scenarios_that_come_with_it_are_good() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("scenarios");
        let values = [("dir".to_owned(), "/tmp".to_owned())].into();
        let mut seen = 0;
        for file in std::fs::read_dir(folder).unwrap() {
            Scenario::open(&file.unwrap().path(), &values).unwrap();
            seen += 1;
        }
        assert!(seen >= 2);
    }
}
