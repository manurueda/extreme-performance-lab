//! Whether one server can take the place of another: the same tools, schemas that no client notices, and the same
//! answers to the same questions.

use crate::cases::Cases;
use crate::client::{Client, Options, Problem};
use crate::config::Server;
use crate::protocol::{Era, Tool};
use crate::schema::{self, Effect};
use anyhow::{Context, Result};
use serde::Serialize;
use serde_json::{Value, json};

/// What came out.
#[derive(Debug, Clone, Serialize)]
pub struct Comparison {
    /// The one that there is: its name and its version.
    pub a: String,
    /// The one that would take its place.
    pub b: String,
    /// The revision that both spoke.
    pub version: String,
    /// What is not the same in what they say about themselves.
    pub differences: Vec<Difference>,
    /// How each case ended.
    pub cases: Vec<Outcome>,
    /// Tools of the first one whose answers nobody has compared.
    pub untried: Vec<String>,
    /// Whether the second one can take the place of the first one.
    pub verdict: Verdict,
    /// Why, in a few words.
    pub why: String,
}

/// Whether one can take the place of the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// Everything that was looked at is the same for a client, and every tool was looked at.
    Yes,
    /// Something is not.
    No,
    /// Nothing is against it, and not everything was looked at.
    NotProven,
}

/// Something that is not the same.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Difference {
    /// What it means for a client.
    pub effect: Effect,
    /// Of which tool.
    pub tool: String,
    /// Where: `input/properties/text`.
    pub at: String,
    /// What it is.
    pub what: String,
}

/// How a case ended.
#[derive(Debug, Clone, Serialize)]
pub struct Outcome {
    /// Which tool.
    pub tool: String,
    /// The number of the case in its file, from 1.
    pub case: usize,
    /// Whether both answered the same, once what does not matter was taken away.
    pub same: bool,
    /// If not, where they begin to be different. What they say there is not shown, because it can be private.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

/// Starts both, compares what they say, and asks both every case.
pub async fn compare(a: &Server, b: &Server, cases: &Cases, options: &Options) -> Result<Comparison> {
    let connect = async |server: &Server, options: &Options| {
        Client::connect(server, options).await.with_context(|| format!("the server {}", server.name))
    };
    let (mut one, mut other) = (connect(a, options).await?, connect(b, options).await?);
    let mut differences = Vec::new();
    if one.hello.era != other.hello.era {
        // What a server has can depend on the age, so both have to speak the same one. The new one can be missing.
        let legacy = Options { era: Some(Era::Legacy), ..options.clone() };
        let (server, client) = if one.hello.era == Era::Modern { (a, &mut one) } else { (b, &mut other) };
        match Client::connect(server, &legacy).await {
            Ok(again) => drop(std::mem::replace(client, again).close().await),
            Err(_) => differences.push(Difference {
                effect: Effect::Unclear,
                tool: String::new(),
                at: "protocol".to_owned(),
                what: format!("they do not speak the same age: {} and {}", one.hello.version, other.hello.version),
            }),
        }
    }
    let tools =
        async |client: &Client, name: &str| client.tools().await.with_context(|| format!("the tools of {name}"));
    let (ours, theirs) = (tools(&one, &a.name).await?.tools, tools(&other, &b.name).await?.tools);
    differences.extend(contract(&ours, &theirs));

    let mut ended = Vec::new();
    for (number, case) in cases.cases.iter().enumerate() {
        let find = |tools: &[Tool]| tools.iter().find(|tool| tool.name == case.tool).cloned();
        let tool = find(&ours).with_context(|| format!("{} has no tool called {}", a.name, case.tool))?;
        let why = match find(&theirs) {
            None => Some("the tool is not there".to_owned()),
            Some(same) => {
                let limit = options.request;
                let first = answer(one.call(&tool, &case.arguments, limit).await)?;
                let second = answer(other.call(&same, &case.arguments, limit).await)?;
                different(&case.normal(&first)?, &case.normal(&second)?, String::new())
            }
        };
        ended.push(Outcome { tool: case.tool.clone(), case: number + 1, same: why.is_none(), why });
    }
    let names = |client: &Client, server: &Server| {
        let version = client.hello.server_version.as_deref().unwrap_or("no version");
        format!("{} ({} {version})", server.name, client.hello.name.as_deref().unwrap_or("no name"))
    };
    let (a, b, version) = (names(&one, a), names(&other, b), one.hello.version.clone());
    tokio::join!(one.close(), other.close());

    let tried = |tool: &&Tool| !ended.iter().any(|case| case.tool == tool.name);
    let untried: Vec<String> = ours.iter().filter(tried).map(|tool| tool.name.clone()).collect();
    let count = |effect| differences.iter().filter(|one| one.effect == effect).count();
    let (breaks, unclear) = (count(Effect::Breaks), count(Effect::Unclear));
    let wrong = ended.iter().filter(|case| !case.same).count();
    let (verdict, why) = if breaks + wrong > 0 {
        (Verdict::No, format!("{breaks} differences break a client, and {wrong} answers are not the same"))
    } else if unclear > 0 {
        (Verdict::NotProven, format!("nobody can tell what {unclear} differences mean"))
    } else if !untried.is_empty() {
        (Verdict::NotProven, format!("nobody has compared the answers of {} tools", untried.len()))
    } else {
        (Verdict::Yes, "the same tools and the same answers".to_owned())
    };
    Ok(Comparison { a, b, version, differences, cases: ended, untried, verdict, why })
}

/// An answer as something to compare. That it fails is an answer too, if both fail in the same way.
pub(crate) fn answer(outcome: Result<crate::client::Outcome, Problem>) -> Result<Value> {
    Ok(match outcome {
        Ok(outcome) => {
            let mut answer = json!({"content": outcome.content, "isError": outcome.is_error});
            if let Some(structured) = outcome.structured {
                answer["structuredContent"] = structured;
            }
            answer
        }
        // The words of an error are for people.
        Err(Problem::Refused(failure)) => json!({"error": failure.code}),
        Err(problem) => return Err(problem).context("one of them did not answer, so there is nothing to compare"),
    })
}

/// What is not the same in two lists of tools, for a client that knows the first one.
pub fn contract(ours: &[Tool], theirs: &[Tool]) -> Vec<Difference> {
    let mut differences = Vec::new();
    for tool in ours {
        let mut add = |effect, at: &str, what: String| {
            differences.push(Difference { effect, tool: tool.name.clone(), at: at.to_owned(), what });
        };
        let Some(other) = theirs.iter().find(|other| other.name == tool.name) else {
            add(Effect::Breaks, "", "it is not there any more".to_owned());
            continue;
        };
        for change in schema::inputs(&tool.input_schema, &other.input_schema) {
            add(change.effect, &format!("input{}", change.at), change.what);
        }
        match (&tool.output_schema, &other.output_schema) {
            (None, None) => {}
            (None, Some(_)) => add(Effect::Harmless, "output", "now it says how its answers are".to_owned()),
            (Some(_), None) => add(Effect::Breaks, "output", "it does not say any more how its answers are".to_owned()),
            (Some(own), Some(other)) => {
                for change in schema::outputs(own, other) {
                    add(change.effect, &format!("output{}", change.at), change.what);
                }
            }
        }
        let (own, now) = (tool.effects(), other.effects());
        for (what, own, now) in [
            ("it does not say any more that it only reads", own.read_only, now.read_only),
            ("it does not say any more that it destroys nothing", !own.destructive, !now.destructive),
            ("it does not say any more that it can be repeated", own.idempotent, now.idempotent),
            ("it does not say any more that it stays inside", !own.open_world, !now.open_world),
        ] {
            // Who may use it, and whether a lost call is made again, depends on these.
            if own && !now {
                add(Effect::Breaks, "annotations", what.to_owned());
            }
        }
        if !tool.only_as_a_task() && other.only_as_a_task() {
            add(Effect::Breaks, "execution", "it can only be used as a task now".to_owned());
        }
        if tool.description != other.description {
            // The model reads it, so it can use the tool in another way.
            add(Effect::Harmless, "description", "the description is not the same".to_owned());
        }
    }
    for other in theirs.iter().filter(|other| !ours.iter().any(|tool| tool.name == other.name)) {
        differences.push(Difference {
            effect: Effect::Harmless,
            tool: other.name.clone(),
            at: String::new(),
            what: "it is new".to_owned(),
        });
    }
    differences
}

/// Where two values begin to be different. It says where and what kind of thing, and not the values.
pub(crate) fn different(a: &Value, b: &Value, at: String) -> Option<String> {
    let here = |what: String| Some(format!("{}: {what}", if at.is_empty() { "/" } else { &at }));
    match (a, b) {
        (Value::Object(one), Value::Object(other)) => {
            if let Some(name) = one.keys().find(|name| !other.contains_key(*name)) {
                return here(format!("only the first one has `{name}`"));
            }
            if let Some(name) = other.keys().find(|name| !one.contains_key(*name)) {
                return here(format!("only the second one has `{name}`"));
            }
            one.iter().find_map(|(name, value)| different(value, &other[name], format!("{at}/{name}")))
        }
        (Value::Array(one), Value::Array(other)) if one.len() == other.len() => {
            one.iter().zip(other).enumerate().find_map(|(n, (one, other))| different(one, other, format!("{at}/{n}")))
        }
        (Value::Array(one), Value::Array(other)) => here(format!("{} things and {}", one.len(), other.len())),
        _ if a == b => None,
        // What one says as 1 the other can say as 1.0.
        (Value::Number(one), Value::Number(other)) if one.as_f64() == other.as_f64() => None,
        (Value::String(one), Value::String(other)) => {
            let same = one.bytes().zip(other.bytes()).take_while(|(a, b)| a == b).count();
            here(format!("texts of {} and {} bytes, that are the same until byte {same}", one.len(), other.len()))
        }
        _ => here("two different values".to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tools(value: Value) -> Vec<Tool> {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn what_a_client_notices() {
        let ours = tools(json!([
            {"name": "a", "inputSchema": {"type": "object"}, "annotations": {"readOnlyHint": true}},
            {"name": "b", "inputSchema": {"type": "object"}, "outputSchema": {"type": "object"}},
            {"name": "c", "inputSchema": {"type": "object"}},
        ]));
        let theirs = tools(json!([
            {"name": "d", "inputSchema": {"type": "object"}},
            {"name": "c", "title": "C", "description": "new", "inputSchema": {"type": "object"}, "annotations": {"readOnlyHint": true}},
            {"name": "a", "inputSchema": {"type": "object"}},
            {"name": "b", "inputSchema": {"type": "object"}},
        ]));
        let found: Vec<String> = contract(&ours, &theirs)
            .iter()
            .filter(|one| one.effect != Effect::Harmless)
            .map(|one| format!("{} {}", one.tool, one.at))
            .collect();
        assert_eq!(found, ["a annotations", "a annotations", "a annotations", "b output"]);
        assert!(contract(&ours, &ours).is_empty());
    }

    #[test]
    fn where_two_answers_are_different() {
        let at = |a, b| different(&a, &b, String::new());
        assert_eq!(at(json!({"a": [1, 2.0]}), json!({"a": [1.0, 2]})), None);
        assert_eq!(at(json!({"a": [1, 2]}), json!({"a": [1, 3]})).unwrap(), "/a/1: two different values");
        assert_eq!(at(json!({"a": 1}), json!({})).unwrap(), "/: only the first one has `a`");
        let text = at(json!("secret one"), json!("secret two")).unwrap();
        assert!(text.contains("until byte 7") && !text.contains("secret"), "{text}");
    }
}
