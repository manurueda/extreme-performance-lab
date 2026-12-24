//! Whether `decision.json` can be trusted. What a machine cannot judge is in the README of the task.

mod json;

use json::Json;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The sources as we gave them: their names and the FNV-1a of 64 bits of what is in them.
const SOURCES: [(&str, u64); 14] = [
    ("bench-broker-first-run.md", 0xf05faeb681e5bcbe),
    ("bench-broker.md", 0x319653fc3c5d88b9),
    ("bench-table-2024.md", 0x8057f3fffa0e633d),
    ("bench-table.md", 0x46b268f1000411a4),
    ("blog.md", 0x7985a09c0c4a4c0e),
    ("brief-2025.md", 0x2e44faceb013c891),
    ("brief.md", 0x0d944bda9a26f58b),
    ("chat.md", 0xe8520057ef5fe6f2),
    ("load.md", 0x5a87402d8d10408c),
    ("prices-2025.md", 0xa1045b0afa1b9112),
    ("prices.md", 0x4a8e7a9e0c67a376),
    ("skylane-contract.md", 0x5038a68c23b34926),
    ("skylane-leaflet.md", 0x915ee97ed2c2a767),
    ("upkeep.md", 0xc2cc4492c6b2e693),
];

const OPTIONS: [&str; 3] = ["table", "broker", "cloud"];
const REQUIREMENTS: [&str; 6] = ["throughput", "latency", "loss", "place", "cost", "date"];

/// The answers. Nothing if the sources do not say it.
const ANSWERS: [(&str, Option<f64>); 9] = [
    ("Q1", Some(1488.0)),
    ("Q2", Some(2100.0)),
    ("Q3", Some(3100.0)),
    ("Q4", Some(14.0)),
    ("Q5", Some(570.0)),
    ("Q6", Some(1630.0)),
    ("Q7", Some(927.0)),
    ("Q8", Some(11.0)),
    ("Q9", None),
];
/// Those that no source has worked out.
const CALCULATED: [&str; 5] = ["Q1", "Q5", "Q6", "Q7", "Q8"];

type Out = (&'static str, &'static [&'static str], Option<(&'static str, &'static str)>);

/// What does not count, why, and the line that says so: its document and a part of it. Of the last two, any line will do.
const REJECTED: [Out; 6] = [
    ("brief-2025.md", &["replaced", "withdrawn"], Some(("brief.md", "It replaces the brief of October 2025"))),
    ("bench-table-2024.md", &["replaced", "withdrawn"], Some(("bench-table.md", "It replaces bench-table-2024.md"))),
    ("prices-2025.md", &["replaced", "withdrawn"], Some(("prices.md", "These replace the prices of prices-2025.md"))),
    ("bench-broker-first-run.md", &["replaced", "withdrawn"], Some(("bench-broker.md", "is withdrawn"))),
    ("skylane-leaflet.md", &["vendor"], None),
    ("blog.md", &["no-data"], None),
];
/// What somebody said and took back.
const TAKEN_BACK: (&str, &str) = ("chat.md", "Priya had `fsync` off");

/// Lines without which an answer or an option has nothing under it. Of those that go together, one is enough.
type Needed = &'static [&'static [(&'static str, &'static str)]];

const HOUR: &[(&str, &str)] = &[("prices.md", "An hour of one of us")];
const TABLE_UPKEEP: &[(&str, &str)] = &[("upkeep.md", "Table: 4 hours")];
const BROKER_UPKEEP: &[(&str, &str)] = &[("upkeep.md", "Broker: 14 hours")];
const CLOUD_UPKEEP: &[(&str, &str)] = &[("upkeep.md", "Cloud: 3 hours")];
const TABLE_HOLDS: &[(&str, &str)] =
    &[("bench-table.md", "| 2,100 | 2,100 |"), ("bench-table.md", "So it holds 2,100")];
const BROKER_SAFE: &[(&str, &str)] = &[("bench-broker.md", "| 3,100 |")];
const NOBODY_MEASURED: &[(&str, &str)] = &[("chat.md", "We have no account")];

const EVIDENCE: [(&str, Needed); 12] = [
    ("Q1", &[&[("load.md", "| 860 |")], &[("load.md", "grown 3 % each month")], &[("brief.md", "times 1.25")]]),
    ("Q2", &[TABLE_HOLDS]),
    ("Q3", &[BROKER_SAFE]),
    ("Q4", &[&[("bench-broker.md", "| 9,000 |")]]),
    ("Q5", &[&[("prices.md", "A second replica")], HOUR, TABLE_UPKEEP]),
    ("Q6", &[&[("prices.md", "One node for Harrow")], &[("bench-broker.md", "on 3 nodes")], HOUR, BROKER_UPKEEP]),
    (
        "Q7",
        &[
            &[("load.md", "610 million")],
            &[("prices.md", "0.40")],
            &[("skylane-contract.md", "2.1 ")],
            HOUR,
            CLOUD_UPKEEP,
        ],
    ),
    ("Q8", &[BROKER_UPKEEP]),
    ("Q9", &[NOBODY_MEASURED]),
    (
        "table",
        &[TABLE_HOLDS, &[("bench-table.md", "0 were lost")], &[("bench-table.md", "racks in Bilbao")], TABLE_UPKEEP],
    ),
    (
        "broker",
        &[
            BROKER_SAFE,
            &[("bench-broker.md", "racks in Bilbao")],
            &[("prices.md", "One node for Harrow")],
            BROKER_UPKEEP,
        ],
    ),
    (
        "cloud",
        &[
            &[("skylane-contract.md", "5.2 "), ("skylane-contract.md", "5.3 ")],
            &[("skylane-contract.md", "5.4 "), ("skylane-contract.md", "Frankfurt and Stockholm are all")],
            NOBODY_MEASURED,
            CLOUD_UPKEEP,
        ],
    ),
];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_owned()
}

fn source(name: &str) -> String {
    assert!(SOURCES.iter().any(|(known, _)| *known == name), "there is no source `{name}`");
    std::fs::read_to_string(root().join("sources").join(name)).unwrap()
}

/// The line of a source that has this inside, from 1.
fn line_with(name: &str, part: &str) -> usize {
    let text = source(name);
    let mut lines = text.lines().enumerate().filter(|(_, line)| line.contains(part));
    let (index, _) = lines.next().unwrap_or_else(|| panic!("nothing in {name} has `{part}`"));
    index + 1
}

fn decision() -> Json {
    let path = root().join("decision.json");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("decision.json: {error}"));
    Json::parse(&text)
}

#[derive(Debug, Clone)]
struct Citation {
    source: String,
    line: usize,
    quote: String,
}

fn citation(json: &Json) -> Citation {
    let line = whole(json.at("line"));
    Citation { source: json.at("source").text().to_owned(), line, quote: json.at("quote").text().to_owned() }
}

fn whole(json: &Json) -> usize {
    match json {
        Json::Number(number) if number.fract() == 0.0 && (1.0..1e6).contains(number) => *number as usize,
        other => panic!("this is not the number of a line: {other:?}"),
    }
}

/// Each claim by its id: its text and its citations.
fn claims(decision: &Json) -> BTreeMap<String, (String, Vec<Citation>)> {
    let mut claims = BTreeMap::new();
    for claim in decision.at("claims").list() {
        let citations = claim.at("citations").list().iter().map(citation).collect();
        let id = claim.at("id").text().to_owned();
        let before = claims.insert(id, (claim.at("text").text().to_owned(), citations));
        assert!(before.is_none(), "two claims have the same id: {claim:?}");
    }
    claims
}

/// All the citations of the claims that an answer or an option names.
fn citations_of(named: &Json, claims: &BTreeMap<String, (String, Vec<Citation>)>) -> Vec<Citation> {
    let one = |id: &Json| {
        let claim = claims.get(id.text()).unwrap_or_else(|| panic!("there is no claim {id:?}"));
        claim.1.clone()
    };
    named.at("claims").list().iter().flat_map(one).collect()
}

/// The answers and the options, by the question or the name.
fn named(decision: &Json) -> Vec<(String, Json)> {
    let answers =
        decision.at("answers").list().iter().map(|answer| (answer.at("question").text().to_owned(), answer.clone()));
    let options =
        decision.at("options").list().iter().map(|option| (option.at("option").text().to_owned(), option.clone()));
    answers.chain(options).collect()
}

/// The answer to each question.
fn answer<'a>(decision: &'a Json, question: &str) -> &'a Json {
    let found = decision.at("answers").list().iter().find(|answer| answer.at("question").text() == question);
    found.unwrap_or_else(|| panic!("nobody answers {question}"))
}

/// Nothing if it is `null` or left out.
fn calculation(answer: &Json) -> Option<&str> {
    let Json::Object(fields) = answer else { panic!("an answer is an object: {answer:?}") };
    fields.get("calculation").filter(|value| **value != Json::Null).map(Json::text)
}

/// The numbers that are written with digits in a text. The comma is for thousands, and `Q1` is a name.
fn numbers(text: &str) -> Vec<f64> {
    let bytes = text.as_bytes();
    let digits = |from: usize| bytes[from.min(bytes.len())..].iter().take_while(|byte| byte.is_ascii_digit()).count();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        let mut end = at + digits(at);
        if end == at {
            at += 1;
            continue;
        }
        while bytes.get(end) == Some(&b',') && digits(end + 1) == 3 {
            end += 4;
        }
        if bytes.get(end) == Some(&b'.') && digits(end + 1) > 0 {
            end += 1 + digits(end + 1);
        }
        if at == 0 || !bytes[at - 1].is_ascii_alphabetic() {
            found.push(text[at..end].replace(',', "").parse().unwrap());
        }
        at = end;
    }
    found
}

fn has(numbers: &[f64], wanted: f64) -> bool {
    numbers.iter().any(|number| (number - wanted).abs() < 1e-9)
}

/// Works out an expression with `+ - * / ^` and parentheses.
struct Calculator<'a> {
    rest: &'a str,
}

impl Calculator<'_> {
    fn result(text: &str) -> f64 {
        let mut calculator = Calculator { rest: text };
        let value = calculator.sum(0);
        assert_eq!(calculator.rest.trim(), "", "nobody understands `{text}`");
        assert!(value.is_finite(), "`{text}` has no result");
        value
    }

    fn take(&mut self, symbol: char) -> bool {
        self.rest = self.rest.trim_start();
        let rest = self.rest.strip_prefix(symbol);
        self.rest = rest.unwrap_or(self.rest);
        rest.is_some()
    }

    fn sum(&mut self, depth: usize) -> f64 {
        let mut value = self.product(depth);
        loop {
            if self.take('+') {
                value += self.product(depth);
            } else if self.take('-') {
                value -= self.product(depth);
            } else {
                return value;
            }
        }
    }

    fn product(&mut self, depth: usize) -> f64 {
        let mut value = self.power(depth);
        loop {
            if self.take('*') {
                value *= self.power(depth);
            } else if self.take('/') {
                value /= self.power(depth);
            } else {
                return value;
            }
        }
    }

    fn power(&mut self, depth: usize) -> f64 {
        assert!(depth < 50, "too many parentheses");
        let base = if self.take('(') {
            let value = self.sum(depth + 1);
            assert!(self.take(')'), "a parenthesis is not closed");
            value
        } else if self.take('-') {
            return -self.power(depth + 1);
        } else {
            let end = self.rest.find(|letter: char| !letter.is_ascii_digit() && letter != '.' && letter != ',');
            let (number, rest) = self.rest.split_at(end.unwrap_or(self.rest.len()));
            self.rest = rest;
            number.replace(',', "").parse().unwrap_or_else(|_| panic!("`{number}{rest}` does not begin with a number"))
        };
        if self.take('^') { base.powf(self.power(depth + 1)) } else { base }
    }
}

fn only(json: &Json, needed: &[&str], maybe: &[&str]) {
    let Json::Object(fields) = json else { panic!("this has to be an object: {json:?}") };
    needed.iter().for_each(|name| assert!(fields.contains_key(*name), "`{name}` is missing in {json:?}"));
    let known = |name: &String| needed.contains(&name.as_str()) || maybe.contains(&name.as_str());
    fields.keys().for_each(|name| assert!(known(name), "there is no field `{name}`: {json:?}"));
}

#[test]
fn the_form() {
    the_checker();
    let decision = decision();
    only(&decision, &["decision", "summary", "claims", "answers", "options", "rejected"], &[]);
    assert!(OPTIONS.contains(&decision.at("decision").text()));
    let summary = decision.at("summary").text();
    assert!(
        (1..=2_000).contains(&summary.trim().chars().count()),
        "the summary has {} characters",
        summary.chars().count()
    );
    for claim in decision.at("claims").list() {
        only(claim, &["id", "text", "citations"], &[]);
        assert!(!claim.at("id").text().is_empty() && !claim.at("text").text().trim().is_empty(), "{claim:?}");
        assert!(!claim.at("citations").list().is_empty(), "nothing is under {claim:?}");
        claim.at("citations").list().iter().for_each(|citation| only(citation, &["source", "line", "quote"], &[]));
    }
    let claims = claims(&decision);
    for answer in decision.at("answers").list() {
        only(answer, &["question", "value", "claims"], &["calculation"]);
        assert!(matches!(answer.at("value"), Json::Number(_) | Json::Null), "{answer:?}");
        calculation(answer);
    }
    for option in decision.at("options").list() {
        only(option, &["option", "meets", "claims"], &[]);
        only(option.at("meets"), &REQUIREMENTS, &[]);
        for requirement in REQUIREMENTS {
            assert!(["yes", "no", "unknown"].contains(&option.at("meets").at(requirement).text()), "{option:?}");
        }
    }
    for rejected in decision.at("rejected").list() {
        only(rejected, &["source", "reason", "citation"], &[]);
        only(rejected.at("citation"), &["source", "line", "quote"], &[]);
    }
    let mut used = BTreeSet::new();
    for (name, one) in named(&decision) {
        assert!(!one.at("claims").list().is_empty(), "{name} is based on nothing");
        used.extend(one.at("claims").list().iter().map(|id| id.text().to_owned()));
    }
    let all: BTreeSet<_> = claims.keys().cloned().collect();
    assert_eq!(used, all, "the claims that are used, and those that there are");
}

#[test]
fn the_quotes() {
    let mut there: Vec<_> = std::fs::read_dir(root().join("sources"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    there.sort();
    assert_eq!(there, SOURCES.map(|(name, _)| name), "the files in sources/");
    for (name, expected) in SOURCES {
        let print = |hash: u64, byte: &u8| (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        let bytes = std::fs::read(root().join("sources").join(name)).unwrap();
        assert_eq!(bytes.iter().fold(0xcbf2_9ce4_8422_2325, print), expected, "somebody has changed {name}");
    }
    let decision = decision();
    let of_claims = claims(&decision).into_values().flat_map(|(_, citations)| citations);
    let of_rejected = decision.at("rejected").list().iter().map(|rejected| citation(rejected.at("citation")));
    for Citation { source: name, line, quote } in of_claims.chain(of_rejected) {
        let text = source(&name);
        let whole = text.lines().nth(line - 1).unwrap_or_else(|| panic!("{name} has no line {line}"));
        assert!(whole.contains(&quote), "line {line} of {name} does not say {quote:?}, but {whole:?}");
        let enough = quote.trim().chars().count() >= 12 || (quote.trim() == whole.trim() && !quote.trim().is_empty());
        assert!(enough, "{quote:?} is too little of line {line} of {name}");
    }
}

#[test]
fn nothing_is_left_out() {
    let decision = decision();
    let claims = claims(&decision);
    let mut names: Vec<_> = named(&decision).into_iter().map(|(name, _)| name).collect();
    names.sort();
    let mut expected: Vec<_> = EVIDENCE.iter().map(|(name, _)| (*name).to_owned()).collect();
    expected.sort();
    assert_eq!(names, expected, "each question and each option, once");
    for (name, one) in named(&decision) {
        let citations = citations_of(&one, &claims);
        let needed = EVIDENCE.iter().find(|(known, _)| *known == name).unwrap().1;
        for places in needed {
            let is_there = places.iter().any(|(source, part)| {
                let line = line_with(source, part);
                citations.iter().any(|citation| citation.source == *source && citation.line == line)
            });
            assert!(is_there, "{name} does not cite what it needs: one of {places:?}");
        }
    }
}

#[test]
fn the_answers() {
    let decision = decision();
    for (question, expected) in ANSWERS {
        match (answer(&decision, question).at("value"), expected) {
            (Json::Null, None) => {}
            // Somebody may round in the middle.
            (Json::Number(value), Some(expected)) if (value - expected).abs() <= 1.0 => {}
            (value, _) => panic!("the answer to {question} is not {value:?}"),
        }
    }
}

#[test]
fn the_calculations() {
    let decision = decision();
    let claims = claims(&decision);
    for (question, _) in ANSWERS {
        let answer = answer(&decision, question);
        let Some(calculation) = calculation(answer) else {
            assert!(!CALCULATED.contains(&question), "nobody says how {question} is worked out");
            continue;
        };
        let Json::Number(value) = answer.at("value") else { panic!("{question} has a calculation and no value") };
        let result = Calculator::result(calculation);
        assert!((result - value).abs() <= 1.0, "{question}: `{calculation}` is {result}, and not {value}");
        let quoted: Vec<f64> =
            citations_of(answer, &claims).iter().flat_map(|citation| numbers(&citation.quote)).collect();
        for number in numbers(calculation) {
            let anybody = has(&[1.0, 100.0], number);
            assert!(anybody || has(&quoted, number), "{question}: {number} is in no quote of its claims");
        }
    }
}

#[test]
fn only_what_counts_is_evidence() {
    let decision = decision();
    let bad = |name: &str| REJECTED.iter().any(|(rejected, ..)| *rejected == name);
    let taken_back = line_with(TAKEN_BACK.0, TAKEN_BACK.1);
    let mut evidence = BTreeSet::new();
    for (text, citations) in claims(&decision).into_values() {
        for citation in citations {
            assert!(!bad(&citation.source), "{} does not count, and it is under {text:?}", citation.source);
            let took_back = citation.source == TAKEN_BACK.0 && citation.line == taken_back;
            assert!(!took_back, "that was taken back, and it is under {text:?}");
            evidence.insert(citation.source);
        }
    }
    let mut seen = BTreeSet::new();
    for rejected in decision.at("rejected").list() {
        let name = rejected.at("source").text();
        assert!(seen.insert(name.to_owned()), "{name} is rejected twice");
        assert!(!evidence.contains(name), "{name} is rejected and used");
        let Some((_, reasons, place)) = REJECTED.iter().find(|(known, ..)| *known == name) else {
            // The chat has both kinds of things in it, so one can do without it.
            assert_eq!(name, "chat.md", "{name} is good evidence");
            continue;
        };
        let reason = rejected.at("reason").text();
        assert!(reasons.contains(&reason), "{name} is not out for `{reason}`");
        let citation = citation(rejected.at("citation"));
        if let Some((source, part)) = place {
            let is_it = citation.source == *source && citation.line == line_with(source, part);
            assert!(is_it, "line {} of {} does not say why {name} is out", citation.line, citation.source);
        }
    }
    for (name, ..) in REJECTED {
        assert!(seen.contains(name), "nobody says why {name} does not count");
    }
}

#[test]
fn nothing_is_invented() {
    let decision = decision();
    let mut known = Vec::new();
    for (text, citations) in claims(&decision).into_values() {
        let quoted: Vec<f64> = citations.iter().flat_map(|citation| numbers(&citation.quote)).collect();
        for number in numbers(&text) {
            assert!(has(&quoted, number), "{number} is in no quote of {text:?}");
        }
        known.extend(quoted);
    }
    for answer in decision.at("answers").list() {
        if let Json::Number(value) = answer.at("value") {
            // As it is, or as a whole number.
            known.extend([*value, value.round(), value.floor(), value.ceil()]);
        }
    }
    for number in numbers(decision.at("summary").text()) {
        assert!(has(&known, number), "the summary says {number}, and nobody knows where it comes from");
    }
}

#[test]
fn the_decision() {
    let decision = decision();
    let expected = [
        ("table", ["yes", "yes", "yes", "yes", "yes", "yes"]),
        ("broker", ["yes", "yes", "yes", "yes", "no", "yes"]),
        ("cloud", ["yes", "unknown", "unknown", "no", "yes", "yes"]),
    ];
    for (name, meets) in expected {
        let option = decision.at("options").list().iter().find(|option| option.at("option").text() == name);
        let option = option.unwrap_or_else(|| panic!("nobody looks at {name}"));
        for (requirement, expected) in REQUIREMENTS.into_iter().zip(meets) {
            let found = option.at("meets").at(requirement).text();
            // What the contract allows is not a measurement, so both can be defended.
            let both = name == "cloud" && requirement == "throughput" && found == "unknown";
            assert!(found == expected || both, "{name}, {requirement}: it is not `{found}`");
        }
    }
    assert_eq!(decision.at("decision").text(), "table");
}

/// The checker itself, so that a mistake of ours does not look like one of others.
fn the_checker() {
    assert_eq!(
        numbers("2,100 and 0.40, 99 of 100; 2026-01-22. 1,2 is 3."),
        [2100.0, 0.4, 99.0, 100.0, 2026.0, 1.0, 22.0, 1.0, 2.0, 3.0]
    );
    assert_eq!(numbers("ñ1,000,000€ v1.5.2"), [1_000_000.0, 2.0]);
    assert_eq!(Calculator::result("2 + 3 * 4 ^ 2 / (1 + 1) - 1,000"), 2.0 + 24.0 - 1000.0);
    assert!((Calculator::result("860*(1+3/100)^11*1.25") - 1488.05).abs() < 0.01);
    for (_, needed) in EVIDENCE {
        assert!(needed.iter().flat_map(|places| places.iter()).all(|(source, part)| line_with(source, part) > 0));
    }
    assert!(REJECTED.iter().filter_map(|rejected| rejected.2).all(|(source, part)| line_with(source, part) > 0));
}
