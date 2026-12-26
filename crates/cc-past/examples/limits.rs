//! Not part of what is delivered: thousands of invented folders, good and broken, through all the answers of cc-past.
//!
//!     limits SECONDS SEED THREADS [FOLDER]
//!
//! It looks for a panic, a sum that does not add up, a word that nobody may read, or something that never ends.
#![allow(warnings, missing_docs, clippy::all, clippy::pedantic)]

use cc_past::answer::{self, Asked};
use cc_past::json::{By, Cost, Listed, Shown};
use cc_past::model::{MAIN, Tokens};
use cc_past::money::Prices;
use cc_past::names::Numbers;
use cc_past::page::page;
use cc_past::read::Past;
use cc_past::say::{Priced, Voice};
use cc_past::text;
use cc_past::time::Period;
use cc_report::Style;
use jiff::tz::TimeZone;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

const START: i64 = 1_796_119_200_000;
/// What nobody may ever read.
const SAID: &str = "zq7zq7zq7zq7";
/// A name that somebody chose: it may get out, but not without names.
const NAME: &str = "nm5nm5";
const PRICES: &str = "
[claude-opus-5-6]
input = 4.0
output = 20.0
cache_read = 0.2
cache_write_5m = 5.0
cache_write_1h = 8.0
[claude-haiku-5-5]
input = 0.1
output = 0.5
cache_read = 0.01
cache_write_5m = 0.125
cache_write_1h = 0.2
[claude-haiku-5-5.long]
over = 100_000
input = 0.5
output = 2.5
cache_read = 0.05
cache_write_5m = 0.625
cache_write_1h = 1.0
";

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, most: usize) -> usize {
        if most == 0 { 0 } else { (self.next() % most as u64) as usize }
    }
    fn one_in(&mut self, many: usize) -> bool {
        self.below(many) == 0
    }
    fn pick<'a, T: ?Sized>(&mut self, all: &[&'a T]) -> &'a T {
        all[self.below(all.len())]
    }
}

fn moment(ms: i64) -> String {
    jiff::Timestamp::from_millisecond(ms).map_or_else(
        |_| "9999-12-31T23:59:59.999Z".to_owned(),
        |at| {
            let at = TimeZone::UTC.to_datetime(at);
            format!(
                "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
                at.year(),
                at.month(),
                at.day(),
                at.hour(),
                at.minute(),
                at.second(),
                at.millisecond()
            )
        },
    )
}

/// Writes the lines of one file, as they could be.
struct Lines {
    text: Vec<u8>,
    ms: i64,
    /// Every line has its time, so nobody has to guess whether one of them is broken for that.
    timed: bool,
}

fn junk(rng: &mut Rng) -> String {
    match rng.below(16) {
        0 => "null".into(),
        1 => "true".into(),
        2 => "-1".into(),
        3 => "18446744073709551615".into(),
        4 => "18446744073709551616".into(),
        5 => "1.5".into(),
        6 => "1e3".into(),
        7 => format!("\"{SAID}\""),
        8 => format!("[\"{SAID}\",{{\"{SAID}\":1}}]"),
        9 => format!("{{\"{SAID}\":\"{SAID}\",\"id\":\"{SAID}\",\"type\":\"text\"}}"),
        10 => "\"\"".into(),
        11 => "[]".into(),
        12 => "{}".into(),
        13 => "false".into(),
        14 => "[[[[]]]]".into(),
        _ => "9223372036854775807".into(),
    }
}

impl Lines {
    fn new(ms: i64) -> Self {
        Self { text: Vec::new(), ms, timed: true }
    }

    fn step(&mut self, rng: &mut Rng) {
        self.ms += match rng.below(40) {
            0 => 86_400_000 * rng.below(40) as i64,
            1 => -(rng.below(100_000) as i64),
            2 => 3_600_000,
            3 => -(rng.below(5) as i64),
            4..=8 => 0,
            9..=20 => rng.below(1_500) as i64,
            _ => rng.below(60_000) as i64,
        };
        if rng.one_in(3_000) {
            self.ms = [0, 1, 253_402_207_200_000, 253_370_764_800_000, START, START + 86_400_000][rng.below(6)];
        }
        // Nobody had a computer before 1970, and a time that cannot be is no time.
        self.ms = self.ms.max(0);
    }

    fn put(&mut self, rng: &mut Rng, wild: bool, kind: &str, more: &str) {
        self.step(rng);
        let mut line = format!("{{\"type\":\"{kind}\",{more}");
        if wild && rng.one_in(30) {
            self.timed = false;
            if rng.one_in(2) {
                let _ = write!(line, ",\"timestamp\":{}", junk(rng));
            }
        } else {
            let _ = write!(line, ",\"timestamp\":\"{}\"", moment(self.ms));
        }
        let folder = rng.pick(&["shop", "shop", "shop", "atlas", "nm5nm5"]);
        let _ = write!(line, ",\"cwd\":\"/srv/{SAID}/{folder}\",\"gitBranch\":\"{SAID}\",\"uuid\":\"{SAID}\"");
        if wild && rng.one_in(12) {
            let key = rng.pick(&[
                "type",
                "timestamp",
                "cwd",
                "message",
                "effort",
                "isMeta",
                "isCompactSummary",
                "isSidechain",
                "promptSource",
                "origin",
                "zq7zq7",
                "uuid",
            ]);
            if key == "timestamp" || key == "type" || key == "message" {
                self.timed = false;
            }
            let _ = write!(
                line,
                ",\"{key}\":{}",
                match key {
                    "cwd" => "\"/\"".to_owned(),
                    // That one is a name.
                    "effort" => format!("\"{NAME}\""),
                    _ => junk(rng),
                }
            );
        }
        line.push_str("}\n");
        self.text.extend_from_slice(line.as_bytes());
    }
}

struct Made {
    /// What a request has in each file, in order: for sessions that copy another one.
    main: Vec<u8>,
    timed: bool,
}

#[allow(clippy::too_many_arguments)]
fn write_agent(
    rng: &mut Rng,
    wild: bool,
    main: bool,
    lines: usize,
    ids: usize,
    begin: i64,
    copy: &[u8],
    names: &[String],
) -> Lines {
    let mut out = Lines::new(begin);
    out.text.extend_from_slice(copy);
    if !main && !rng.one_in(8) {
        out.put(
            rng,
            wild,
            "user",
            &format!("\"isSidechain\":true,\"message\":{{\"role\":\"user\",\"content\":\"{SAID}\"}}"),
        );
    }
    for _ in 0..lines {
        let request = format!("msg_{}", rng.below(ids));
        let call = format!("toolu_{}", rng.below(ids));
        match rng.below(20) {
            0..=2 => {
                let how = rng.pick(&["typed", "queued", "sdk", "suggestion_accepted", "typed"]);
                out.put(
                    rng,
                    wild,
                    "user",
                    &format!("\"promptSource\":\"{how}\",\"message\":{{\"content\":\"{SAID}\"}}"),
                );
            }
            3 => {
                let more = "\"promptSource\":\"system\",\"origin\":{\"kind\":\"task-notification\"},\"isMeta\":false";
                out.put(
                    rng,
                    wild,
                    "user",
                    &format!("{more},\"message\":{{\"content\":\"<task-notification>{SAID}\"}}"),
                );
            }
            4 => {
                let kind = rng.pick(&["peer", "coordinator", "channel", "auto-continuation", "zq7zq7"]);
                out.put(
                    rng,
                    wild,
                    "user",
                    &format!(
                        "\"isMeta\":true,\"origin\":{{\"kind\":\"{kind}\"}},\"message\":{{\"content\":\"{SAID}\"}}"
                    ),
                );
            }
            5 => {
                let text = rng.pick(&[
                    "[Request interrupted by user]",
                    "<command-name>zq7zq7",
                    "<command-message>zq7zq7",
                    "<local-command-stdout>zq7",
                    "zq7zq7",
                ]);
                let content = format!("[{{\"type\":\"text\",\"text\":\"{text}\"}}]");
                out.put(rng, wild, "user", &format!("\"message\":{{\"content\":{content}}}"));
            }
            6..=9 => {
                let failed = rng.pick(&["", ",\"is_error\":true", ",\"is_error\":\"zq7zq7\""]);
                let more = format!("toolu_{}", rng.below(ids));
                let content = format!(
                    "[{{\"type\":\"tool_result\",\"tool_use_id\":\"{call}\"{failed},\"content\":\"{SAID}\"}},{{\"type\":\"tool_result\",\"tool_use_id\":\"{more}\",\"content\":[{{\"type\":\"text\",\"text\":\"{SAID}\"}}]}}]"
                );
                out.put(
                    rng,
                    wild,
                    "user",
                    &format!("\"toolUseResult\":\"{SAID}\",\"message\":{{\"content\":{content}}}"),
                );
            }
            10 => {
                let kind = rng.pick(&["system", "attachment", "summary", "zq7zq7", "queue-operation"]);
                out.put(rng, wild, kind, &format!("\"content\":\"{SAID}\",\"summary\":\"{SAID}\""));
            }
            _ => {
                let model = rng.pick(&[
                    "claude-opus-5-6",
                    "claude-opus-5-6",
                    "claude-haiku-5-5",
                    "claude-mystery-1",
                    "nm5nm5-model",
                    "<synthetic>",
                ]);
                let tool = rng.pick(&["Bash", "Agent", "Agent", "Read", "mcp__nm5nm5__send", "nm5nm5_tool"]);
                let block = match rng.below(3) {
                    0 => format!("{{\"type\":\"text\",\"text\":\"{SAID}\"}}"),
                    1 => format!("{{\"type\":\"thinking\",\"thinking\":\"{SAID}\",\"signature\":\"{SAID}\"}}"),
                    _ => format!(
                        "{{\"type\":\"tool_use\",\"id\":\"{call}\",\"name\":\"{tool}\",\"input\":{{\"{SAID}\":\"{SAID}\"}}}}"
                    ),
                };
                let tokens = |rng: &mut Rng| match rng.below(if wild { 60 } else { 1_000 }) {
                    0 => junk(rng),
                    _ => rng.below(200_000).to_string(),
                };
                let (a, b, c, d, e) = (tokens(rng), tokens(rng), tokens(rng), tokens(rng), tokens(rng));
                let usage = format!(
                    "{{\"input_tokens\":{a},\"output_tokens\":{b},\"cache_read_input_tokens\":{c},\"cache_creation\":{{\"ephemeral_5m_input_tokens\":{d},\"ephemeral_1h_input_tokens\":{e}}}}}"
                );
                let effort = rng.pick(&["medium", "high", "nm5nm5-hard"]);
                out.put(
                    rng,
                    wild,
                    "assistant",
                    &format!(
                        "\"effort\":\"{effort}\",\"message\":{{\"id\":\"{request}\",\"model\":\"{model}\",\"content\":[{block}],\"usage\":{usage}}}"
                    ),
                );
            }
        }
    }
    let _ = names;
    out
}

/// Breaks some bytes of a file.
fn spoil(rng: &mut Rng, bytes: &mut Vec<u8>) {
    for _ in 0..=rng.below(4) {
        if bytes.is_empty() {
            return;
        }
        let at = rng.below(bytes.len());
        let end = (at + rng.below(200)).min(bytes.len());
        match rng.below(14) {
            0 => bytes[at] = rng.next() as u8,
            1 => drop(bytes.drain(at..end)),
            2 => {
                let some = bytes[at..end].to_vec();
                for _ in 0..=rng.below(3) {
                    bytes.splice(at..at, some.iter().copied());
                }
            }
            3 => bytes.truncate(at),
            4 => {
                let some: Vec<u8> = (0..rng.below(30)).map(|_| rng.next() as u8).collect();
                bytes.splice(at..at, some);
            }
            5 => bytes.insert(at, b'\n'),
            6 => {
                if let Some(line) = bytes[at..].iter().position(|one| *one == b'\n') {
                    bytes.remove(at + line);
                }
            }
            7 => bytes.insert(at, 0),
            8 => bytes.insert(at, *rng.pick(&[&b'"', &b'\\', &b'{', &b'}', &b'[', &b']', &b',', &b':'])),
            9 => {
                // Lines in another order.
                let mut lines: Vec<Vec<u8>> = bytes.split_inclusive(|one| *one == b'\n').map(<[u8]>::to_vec).collect();
                let (a, b) = (rng.below(lines.len()), rng.below(lines.len()));
                lines.swap(a, b);
                *bytes = lines.concat();
            }
            10 => {
                // A digit that is another one: a time, a number of tokens or an id.
                if let Some(digit) = bytes[at..].iter().position(u8::is_ascii_digit) {
                    bytes[at + digit] = b'0' + rng.below(10) as u8;
                }
            }
            11 => {
                if let Some(digit) = bytes[at..].iter().position(u8::is_ascii_digit) {
                    let many = rng.below(25);
                    bytes.splice(at + digit..at + digit, std::iter::repeat_n(b'9', many));
                }
            }
            12 => {
                let mut lines: Vec<Vec<u8>> = bytes.split_inclusive(|one| *one == b'\n').map(<[u8]>::to_vec).collect();
                lines.reverse();
                *bytes = lines.concat();
            }
            _ => bytes.splice(at..at, [0xff, 0xe2, 0x82]).for_each(drop),
        }
    }
}

/// A folder with some sessions. How they are is `kind`: 0 good, 1 with fields that make no sense, 2 with broken bytes.
fn make(rng: &mut Rng, folder: &Path, kind: usize) -> std::io::Result<Vec<(String, PathBuf, Vec<u8>, bool)>> {
    let mut mains = Vec::new();
    let sessions = 1 + rng.below(4);
    let ids = [2, 5, 30, 200][rng.below(4)];
    let mut before: Vec<Made> = Vec::new();
    for session in 0..sessions {
        let id = match rng.below(8) {
            0 => format!("nm5nm5-{session}"),
            1 => "5f3c2a1b-0000-4000-8000-000000000000".to_owned(),
            _ => format!("{:08x}-0000-4000-8000-{:012x}", rng.next() as u32, session),
        };
        let project = folder.join(format!("-srv-{SAID}-{}", rng.below(3)));
        fs::create_dir_all(&project)?;
        let begin = START + rng.below(400) as i64 * 3_600_000;
        let copy = match before.last() {
            Some(old) if rng.one_in(3) => {
                let lines: Vec<&[u8]> = old.main.split_inclusive(|one| *one == b'\n').collect();
                lines[..rng.below(lines.len() + 1)].concat()
            }
            _ => Vec::new(),
        };
        let copied = !copy.is_empty();
        let many = [0, 1, 3, 10, 40, 150][rng.below(6)];
        let mut main = write_agent(rng, kind == 1, true, many, ids, begin, &copy, &[]);
        let timed = main.timed && !(copied && before.last().is_some_and(|old| !old.timed));
        if kind == 2 && rng.one_in(2) {
            spoil(rng, &mut main.text);
            main.timed = false;
        }
        let path = project.join(format!("{id}.jsonl"));
        if !rng.one_in(30) {
            fs::write(&path, &main.text)?;
            mains.push((id.clone(), path, main.text.clone(), timed && kind != 2));
        }
        before.push(Made { main: main.text.clone(), timed });
        let agents = [0, 0, 1, 2, 5, 12][rng.below(6)];
        let own = project.join(&id).join("subagents");
        let mut there: Vec<String> = Vec::new();
        for agent in 0..agents {
            let name = match rng.below(10) {
                0 => format!("nm5nm5fixer-{agent}"),
                1 => "main".to_owned(),
                _ => format!("a{:06x}", (rng.next() & 0xff_ffff) | agent as u64),
            };
            let deep = match rng.below(10) {
                0 => own.join("workflows/wf_zq7zq7"),
                _ => own.clone(),
            };
            fs::create_dir_all(&deep)?;
            let copy = if rng.one_in(6) {
                let lines: Vec<&[u8]> = main.text.split_inclusive(|one| *one == b'\n').collect();
                lines[..rng.below(lines.len() + 1)].concat()
            } else {
                Vec::new()
            };
            let (many, begin) = ([0, 1, 4, 20][rng.below(4)], begin + rng.below(600_000) as i64);
            let mut one = write_agent(rng, kind == 1, false, many, ids, begin, &copy, &there);
            if kind == 2 && rng.one_in(3) {
                spoil(rng, &mut one.text);
            }
            fs::write(deep.join(format!("agent-{name}.jsonl")), &one.text)?;
            if !rng.one_in(6) {
                let parent = match rng.below(5) {
                    0 => format!(",\"parentAgentId\":\"{name}\""),
                    1 if !there.is_empty() => format!(",\"parentAgentId\":\"{}\"", there[rng.below(there.len())]),
                    2 => ",\"parentAgentId\":\"nm5nm5-gone\"".to_owned(),
                    _ => String::new(),
                };
                let kind_of = rng.pick(&["general-purpose", "Explore", "nm5nm5-tester"]);
                let mut about = format!(
                    "{{\"agentType\":\"{kind_of}\",\"description\":\"{NAME} looks {agent}\",\"toolUseId\":\"toolu_{}\",\"effort\":\"low\",\"prompt\":\"{SAID}\"{parent}}}",
                    rng.below(ids)
                )
                .into_bytes();
                if kind == 2 && rng.one_in(6) {
                    spoil(rng, &mut about);
                }
                fs::write(deep.join(format!("agent-{name}.meta.json")), about)?;
            }
            there.push(name);
        }
    }
    Ok(mains)
}

macro_rules! must {
    ($bad:expr, $good:expr, $($why:tt)*) => { if !$good { $bad.push(format!($($why)*)); } };
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1.0)
}

fn full(tokens: &Tokens) -> bool {
    [tokens.input, tokens.output, tokens.cache_read, tokens.cache_write_5m, tokens.cache_write_1h].contains(&u64::MAX)
}

fn cost_makes_sense(bad: &mut Vec<String>, what: &str, cost: &Cost, all_read: bool) {
    must!(bad, cost.cost_known_usd.is_finite() && cost.cost_known_usd >= 0.0, "{what}: cost {cost:?}");
    if let Some(usd) = cost.cost_usd {
        let known = cost.no_price.is_empty() && cost.no_tokens == 0;
        must!(bad, usd == cost.cost_known_usd && known, "{what}: cost {cost:?}");
    } else {
        let missing = !cost.no_price.is_empty() || cost.no_tokens > 0 || !all_read;
        must!(bad, missing, "{what}: unknown for nothing {cost:?}");
    }
}

fn listed_makes_sense(bad: &mut Vec<String>, one: &Listed) {
    must!(bad, one.started <= one.ended, "ends before it begins");
    must!(bad, one.elapsed_ms == one.ended.0 - one.started.0, "elapsed");
    must!(bad, one.elapsed_ms == one.working_ms + one.waiting_ms, "elapsed is not working and waiting");
    must!(bad, one.most_at_once <= one.agents + 1, "more at once than there are");
    cost_makes_sense(bad, "listed", &one.cost, one.all_read());
}

fn shown_makes_sense(bad: &mut Vec<String>, shown: &Shown) {
    let whole = &shown.whole;
    listed_makes_sense(bad, whole);
    must!(bad, whole.rounds == shown.by_round.len(), "rounds");
    must!(bad, whole.agents + 1 == shown.by_agent.len(), "agents");
    must!(bad, shown.by_agent[0].agent == MAIN && shown.by_agent[0].number == 0, "the main one is not the first");
    let (mut n, mut last) = (0, None);
    for round in &shown.by_round {
        n += 1;
        must!(bad, round.n == n, "a round has another number");
        must!(bad, round.started <= round.ended, "a round ends before it begins");
        must!(bad, last.is_none_or(|last| last == round.started), "a hole between two rounds");
        last = Some(round.ended);
        cost_makes_sense(bad, "round", &round.cost, true);
    }
    let sum = |some: &mut dyn Iterator<Item = u64>| some.fold(0_u64, u64::saturating_add);
    let working = sum(&mut shown.by_round.iter().map(|one| one.working_ms));
    let waiting = sum(&mut shown.by_round.iter().map(|one| one.waiting_ms));
    let asked = shown.by_round.iter().map(|one| one.requests).sum::<usize>();
    must!(bad, working <= whole.working_ms, "the rounds worked {working} and the session {}", whole.working_ms);
    must!(bad, waiting <= whole.waiting_ms, "the rounds waited {waiting} and the session {}", whole.waiting_ms);
    must!(bad, asked <= whole.requests, "the rounds asked {asked} and the session {}", whole.requests);
    if shown.by_round.first().is_some_and(|one| one.started <= whole.started) {
        must!(bad, working == whole.working_ms, "the rounds worked {working}, and all of it {}", whole.working_ms);
        must!(bad, waiting == whole.waiting_ms, "the rounds waited {waiting}, and all of it {}", whole.waiting_ms);
    }

    let mut ids = HashSet::new();
    for (at, one) in shown.by_agent.iter().enumerate() {
        must!(bad, one.number == at, "an agent has another number");
        must!(bad, ids.insert(&one.agent), "two agents have the same id");
        must!(bad, one.path_ms <= one.working_ms, "{}: more on the path than it worked", one.agent);
        must!(bad, one.stretches == one.spans.len(), "stretches");
        must!(bad, one.spans.windows(2).all(|two| two[0].1 <= two[1].0), "its stretches overlap: {:?}", one.spans);
        must!(bad, one.spans.iter().all(|span| span.0 <= span.1), "a stretch goes back");
        must!(bad, one.working_ms == one.spans.iter().map(|span| span.1 - span.0).sum::<u64>(), "working of an agent");
        must!(bad, one.started.is_some() == !one.spans.is_empty(), "began");
        cost_makes_sense(bad, "agent", &one.cost, !one.unread);
    }
    must!(
        bad,
        shown.by_agent.iter().map(|one| one.requests).sum::<usize>() == whole.requests,
        "requests of the agents"
    );
    let tokens: Tokens = shown.by_agent.iter().map(|one| one.tokens).sum();
    must!(bad, tokens == whole.tokens || full(&whole.tokens), "tokens of the agents {tokens:?} {:?}", whole.tokens);
    let usd: f64 = shown.by_agent.iter().map(|one| one.cost.cost_known_usd).sum();
    must!(
        bad,
        near(usd, whole.cost.cost_known_usd) || full(&whole.tokens),
        "cost of the agents {usd} {:?}",
        whole.cost
    );
    must!(
        bad,
        shown.by_agent.iter().map(|one| one.path_ms).sum::<u64>() == whole.working_ms,
        "the path of the agents is not the work"
    );
    let tools = shown.by_agent.iter().map(|one| one.tools).sum::<usize>();
    must!(bad, tools == shown.by_tool.iter().map(|one| one.calls).sum::<usize>(), "calls");
    for one in &shown.by_tool {
        must!(bad, one.calls > 0 && one.failed + one.unfinished <= one.calls, "a tool {one:?}");
        must!(bad, one.longest_ms <= one.total_ms, "a tool {one:?}");
        must!(bad, one.total_ms == 0 || one.unfinished < one.calls, "a tool {one:?}");
    }

    let at_once = &shown.at_once;
    must!(bad, at_once.most == whole.most_at_once, "at once");
    must!(bad, at_once.ms.keys().copied().eq(0..=at_once.most), "at once: {:?}", at_once.ms);
    must!(bad, at_once.ms.values().sum::<u64>() == whole.elapsed_ms, "at once is not elapsed");
    must!(bad, at_once.ms[&0] == whole.waiting_ms, "none at once is not waiting");
    let each: u64 = at_once.ms.iter().map(|(many, ms)| *many as u64 * ms).sum();
    must!(bad, each == shown.by_agent.iter().map(|one| one.working_ms).sum::<u64>(), "at once, one by one");

    let mut at = whole.started.0;
    let mut by_agent: BTreeMap<&str, u64> = BTreeMap::new();
    for piece in &shown.path {
        must!(bad, piece.ms > 0, "a piece of nothing");
        must!(bad, piece.started.0 >= at, "the path overlaps");
        must!(bad, ids.contains(&piece.agent), "the path has a stranger");
        at = piece.started.0 + piece.ms;
        *by_agent.entry(&piece.agent).or_default() += piece.ms;
    }
    must!(bad, at <= whole.ended.0, "the path goes on after the end");
    for one in &shown.by_agent {
        must!(bad, by_agent.get(one.agent.as_str()).copied().unwrap_or(0) == one.path_ms, "the path of {}", one.agent);
    }
}

/// The page as somebody who only knows that what is opened has to be closed.
fn page_makes_sense(bad: &mut Vec<String>, page: &str) {
    must!(
        bad,
        !page.contains("NaN") && !page.contains("inf%") && !page.contains("inf\""),
        "the page has a number that is none"
    );
    let mut open: Vec<&str> = Vec::new();
    let body = page.split_once("</style>").map_or(page, |(_, rest)| rest);
    open.push("html");
    open.push("head");
    let mut rest = body;
    while let Some(at) = rest.find('<') {
        rest = &rest[at + 1..];
        let Some(end) = rest.find('>') else {
            bad.push("a tag without an end".into());
            break;
        };
        let tag = &rest[..end];
        rest = &rest[end + 1..];
        for part in tag.split(' ') {
            for name in ["x=\"", "x1=\"", "x2=\"", "width=\""] {
                if let Some(value) =
                    part.strip_prefix(name).and_then(|value| value.strip_suffix("%\"").or(value.strip_suffix("%\"/")))
                {
                    let good = value.parse::<f64>().is_ok_and(|x| (-0.01..=100.01).contains(&x));
                    must!(bad, good, "the drawing has something at {value}");
                }
            }
        }
        if let Some(name) = tag.strip_prefix('/') {
            let last = open.pop();
            must!(bad, last == Some(name), "the page closes {name} and {last:?} was open");
        } else if !tag.ends_with('/') {
            let name = tag.split([' ', '\n']).next().unwrap_or_default();
            must!(bad, name != "script" && !name.starts_with('!'), "the page has {name}");
            if !["br", "input", "meta", "link"].contains(&name) {
                open.push(name);
            }
        }
        if bad.len() > 20 {
            return;
        }
    }
    must!(bad, open.is_empty(), "the page leaves open {open:?}");
}

/// What another reader finds in the file of the main agent: the requests, the output of all of them, and the lines that are
/// no object.
fn another(bytes: &[u8]) -> (usize, u64, u64) {
    let text = String::from_utf8_lossy(bytes);
    let (mut requests, mut broken) = (HashMap::<String, u64>::new(), 0);
    let ended = text.ends_with('\n');
    let lines: Vec<&str> = text.split('\n').collect();
    for (at, line) in lines.iter().enumerate() {
        let last = at + 1 == lines.len();
        if line.trim_ascii().is_empty() {
            continue;
        }
        let line = match serde_json::from_str::<Value>(line) {
            Ok(Value::Object(line)) => line,
            other => {
                if !last || ended {
                    broken += 1;
                    WHY.with_borrow_mut(|why| {
                        let what = other.map_or_else(|problem| problem.to_string(), |_| "no object".to_owned());
                        why.push(format!("line {at}: {what}: {}", around_byte(line, &what)));
                    });
                }
                continue;
            }
        };
        if line.get("type").and_then(Value::as_str) != Some("assistant") {
            continue;
        }
        let message = &line.get("message").cloned().unwrap_or_default();
        let Some(id) = message["id"].as_str().filter(|id| !id.is_empty()) else { continue };
        if message["model"].as_str() == Some("<synthetic>") {
            continue;
        }
        let usage = &message["usage"];
        let output = usage["input_tokens"].as_u64().and(usage["output_tokens"].as_u64());
        let one = requests.entry(id.to_owned()).or_insert(0);
        *one = output.unwrap_or(*one);
    }
    (requests.len(), requests.values().fold(0, |sum, one| sum.saturating_add(*one)), broken)
}

/// What there is where a parser says that something is wrong.
fn around_byte(line: &str, what: &str) -> String {
    let at = what.rsplit(' ').next().and_then(|at| at.parse::<usize>().ok()).unwrap_or(0);
    let from = (0..=at.saturating_sub(30).min(line.len())).rev().find(|at| line.is_char_boundary(*at)).unwrap_or(0);
    line[from..].chars().take(60).collect()
}

thread_local! {
    /// Why the other reader says that some lines are broken.
    static WHY: std::cell::RefCell<Vec<String>> = const { std::cell::RefCell::new(Vec::new()) };
    /// What is being tried.
    static SEED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}
/// What took longest of each thing, and with which seed.
static SLOW: Mutex<BTreeMap<&'static str, (Duration, u64)>> = Mutex::new(BTreeMap::new());

fn timed<T>(what: &'static str, then: impl FnOnce() -> T) -> T {
    let since = Instant::now();
    let done = then();
    let (took, seed) = (since.elapsed(), SEED.get());
    let mut slow = SLOW.lock().unwrap();
    let old = slow.entry(what).or_default();
    if took > old.0 {
        *old = (took, seed);
    }
    done
}

fn json(all: &[impl serde::Serialize]) -> String {
    all.iter().map(|one| serde_json::to_string(one).unwrap() + "\n").collect()
}

fn look(bad: &mut Vec<String>, words: bool, names: bool, what: &str, text: &str) {
    if !words {
        return;
    }
    let text = text.to_lowercase();
    must!(bad, !text.contains("zq7"), "{what} says what nobody may read: {}", around(&text, "zq7"));
    if !names {
        must!(bad, !text.contains("nm5"), "{what} without names says one: {}", around(&text, "nm5"));
    }
}

fn around(text: &str, word: &str) -> String {
    let at = text.find(word).unwrap_or(0);
    let from = (0..=at.saturating_sub(60)).rev().find(|at| text.is_char_boundary(*at)).unwrap_or(0);
    text[from..].chars().take(150).collect()
}

/// All the answers about a folder, and whatever is wrong with them.
fn try_it(
    rng: &mut Rng,
    folder: &Path,
    prices: &Path,
    mains: &[(String, PathBuf, Vec<u8>, bool)],
    kind: usize,
) -> Vec<String> {
    let mut bad = Vec::new();
    // Where the bytes are broken, what was said can be anywhere: also where a name goes.
    let words = kind < 2;
    let zone = match rng.below(4) {
        0 => TimeZone::UTC,
        1 => TimeZone::get("Europe/Madrid").unwrap_or(TimeZone::UTC),
        2 => TimeZone::get("Asia/Kolkata").unwrap_or(TimeZone::UTC),
        _ => TimeZone::get("America/St_Johns").unwrap_or(TimeZone::UTC),
    };
    let prices = if rng.one_in(6) { Prices::default() } else { Prices::read(prices).unwrap() };
    let past = Past::open(folder).unwrap();
    let priced = if prices.is_empty() { Priced::Nowhere } else { Priced::File };
    let voice = |names| Voice { names, zone: zone.clone(), letters: past.letters(), prices: priced };
    past.notes().iter().for_each(|note| look(&mut bad, words, false, "a note", note));
    let every = || Asked { project: None, period: Period::new(None, None, &zone).unwrap(), limit: None };

    // The clock went back in one of them, so far that a request is of no stretch.
    let mut clock = "";
    // Each session from the inside.
    let mut whole: Vec<Listed> = Vec::new();
    for one in past.sessions() {
        let session = past.read(one);
        if let Ok(same) = past.find(&one.id, &zone) {
            must!(bad, same.id == one.id, "another session was found");
        } else {
            bad.push(format!("nobody finds {}", one.id));
        }
        if one.folders == 1 {
            if let Some((.., bytes, timed)) = mains.iter().rev().find(|(id, ..)| *id == one.id) {
                WHY.with_borrow_mut(Vec::clear);
                let (requests, output, broken) = another(bytes);
                let main = &session.agents[0];
                if *timed || kind == 2 {
                    let read = main
                        .requests
                        .iter()
                        .fold(0_u64, |sum, one| sum.saturating_add(one.tokens.unwrap_or_default().output));
                    let same = (main.requests.len(), read) == (requests, output);
                    must!(
                        bad,
                        same || kind == 2,
                        "requests {:?}, and another reader has {:?}",
                        (main.requests.len(), read),
                        (requests, output)
                    );
                    // Of broken bytes, only whether they are far apart: a line can lose its time.
                    must!(
                        bad,
                        main.requests.len() <= requests,
                        "{} requests, and there are {requests}",
                        main.requests.len()
                    );
                    must!(
                        bad,
                        session.broken >= broken || session.agents.len() > 1,
                        "{} broken lines, and there are {broken}: {}",
                        session.broken,
                        WHY.with_borrow(|why| why.join(" | "))
                    );
                }
            }
        }
        let Some(shown) = timed("show", || answer::show(&session, &prices)) else {
            must!(bad, answer::listed(&session, &prices).is_none(), "listed, and there is nothing to show");
            continue;
        };
        must!(bad, answer::listed(&session, &prices).as_ref() == Some(&shown.whole), "listed is not shown");
        let mut asked = session.agents.iter().flat_map(|agent| &agent.requests);
        let spans: Vec<_> = shown.by_agent.iter().flat_map(|one| &one.spans).copied().collect();
        if asked.any(|one| !spans.iter().any(|(from, until)| (*from..=*until).contains(&one.at))) {
            clock = "CLOCK ";
        }
        shown_makes_sense(&mut bad, &shown);
        whole.push(shown.whole.clone());
        for names in [true, false] {
            let mut shown = shown.clone();
            if !names {
                let mut numbers = Numbers::of(past.projects());
                numbers.shown(&mut shown);
                shown_makes_sense(&mut bad, &shown);
            }
            let voice = voice(names);
            look(&mut bad, words, names, "show --json", &json(std::slice::from_ref(&shown)));
            look(&mut bad, words, names, "show", &text::show::doc(&shown, &voice).write(Style::Terminal));
            let page = timed("page", || page(&shown, &voice));
            page_makes_sense(&mut bad, &page);
            look(&mut bad, words, names, "the page", &page);
        }
    }

    // All of them.
    let list = timed("list", || answer::list(&past, &every(), &prices));
    must!(bad, list.sessions.len() == whole.len(), "{} are listed and {} shown", list.sessions.len(), whole.len());
    for one in &list.sessions {
        must!(bad, whole.contains(one), "a row of the list is not what is shown");
    }
    must!(bad, list.sessions.windows(2).all(|two| two[0].started >= two[1].started), "the list is not in order");
    must!(
        bad,
        list.working_ms <= whole.iter().map(|one| one.working_ms).fold(0, u64::saturating_add),
        "worked together"
    );
    must!(
        bad,
        list.working_ms >= whole.iter().map(|one| one.working_ms).max().unwrap_or(0),
        "worked together less than one"
    );
    cost_makes_sense(&mut bad, "all of the list", &list.cost, false);
    let mut totals = Vec::new();
    for by in [By::Day, By::Project, By::Model, By::Agent] {
        let costs = timed("cost", || answer::costs(&past, &every(), by, &prices, &zone));
        let requests: usize = costs.groups.iter().map(|one| one.requests).sum();
        must!(bad, requests == costs.all.requests, "{by:?}: the groups have {requests} and all {}", costs.all.requests);
        let tokens: Tokens = costs.groups.iter().map(|one| one.tokens).sum();
        must!(bad, tokens == costs.all.tokens || full(&costs.all.tokens), "{by:?}: tokens");
        let usd: f64 = costs.groups.iter().map(|one| one.cost.cost_known_usd).sum();
        must!(
            bad,
            near(usd, costs.all.cost.cost_known_usd) || full(&costs.all.tokens),
            "{by:?}: usd {usd} {:?}",
            costs.all.cost
        );
        must!(
            bad,
            near(costs.all.cost.cost_known_usd, list.cost.cost_known_usd),
            "{by:?}: cost and list say another total"
        );
        must!(
            bad,
            costs.groups.iter().all(|one| one.sessions <= costs.all.sessions && one.requests > 0),
            "{by:?}: groups"
        );
        let keys: BTreeSet<_> = costs.groups.iter().map(|one| one.key.clone()).collect();
        must!(bad, keys.len() == costs.groups.len(), "{by:?}: a key twice");
        for one in &costs.groups {
            cost_makes_sense(&mut bad, "group", &one.cost, one.all_read());
        }
        totals.push(costs.all.requests);
        for names in [true, false] {
            let mut costs = costs.clone();
            if !names {
                let mut numbers = Numbers::of(past.projects());
                numbers.groups(&mut costs.groups);
                numbers.groups(std::slice::from_mut(&mut costs.all));
                costs.sessions.iter_mut().for_each(|one| numbers.listed(one));
                numbers.unread(&mut costs.unread);
            }
            look(&mut bad, words, names, "cost --json", &json(&costs.groups));
            look(&mut bad, words, names, "cost", &text::cost::doc(&costs, &voice(names)).write(Style::Terminal));
        }
    }
    must!(bad, totals.windows(2).all(|two| two[0] == two[1]), "cost says another total each time: {totals:?}");
    for names in [true, false] {
        let mut list = list.clone();
        if !names {
            let mut numbers = Numbers::of(past.projects());
            list.sessions.iter_mut().for_each(|one| numbers.listed(one));
            numbers.cost(&mut list.cost);
            numbers.unread(&mut list.unread);
        }
        look(&mut bad, words, names, "list --json", &json(&list.sessions));
        look(&mut bad, words, names, "list", &text::list::doc(&list, &voice(names)).write(Style::Terminal));
    }

    // The days before one and those after it are all of them, whatever day it is. And so with the projects.
    let day = moment(START + rng.below(1_000) as i64 * 3_600_000)[..10].to_owned();
    let next: jiff::civil::Date = day.parse().unwrap();
    let next = next.tomorrow().unwrap().to_string();
    let of = |period: Period, project: Option<&str>, limit| {
        let asked = Asked { project: project.map(str::to_owned), period, limit };
        let (costs, list) =
            (answer::costs(&past, &asked, By::Day, &prices, &zone), answer::list(&past, &asked, &prices));
        (
            costs.all.requests,
            costs.all.cost.cost_known_usd,
            list.working_ms,
            list.cost.cost_known_usd,
            list.sessions.len(),
        )
    };
    let all = of(Period::new(None, None, &zone).unwrap(), None, None);
    let before = of(Period::new(None, Some(&day), &zone).unwrap(), None, None);
    let after = of(Period::new(Some(&next), None, &zone).unwrap(), None, None);
    must!(
        bad,
        before.0 + after.0 == all.0,
        "{clock}requests until {day} and from {next}: {before:?} {after:?} {all:?}"
    );
    must!(
        bad,
        near(before.1 + after.1, all.1) || all.1 > 1e9,
        "{clock}usd until {day} and from {next}: {before:?} {after:?} {all:?}"
    );
    must!(
        bad,
        near(before.3, before.1) && near(after.3, after.1),
        "{clock}list and cost of some days: {before:?} {after:?}"
    );
    must!(bad, before.2 + after.2 == all.2, "{clock}work until {day} and from {next}: {before:?} {after:?} {all:?}");
    let nothing = of(Period::new(Some(&next), Some(&day), &zone).unwrap(), None, None);
    must!(bad, (nothing.0, nothing.2) == (0, 0), "from {next} until {day}: {nothing:?}");
    must!(bad, nothing.4 == 0, "NOTHING from {next} until {day}, and it lists some: {nothing:?}");
    let known: Vec<_> = ["shop", "atlas", "nm5nm5"]
        .iter()
        .map(|project| of(Period::new(None, None, &zone).unwrap(), Some(*project), None))
        .collect();
    if whole.iter().all(|one| one.project.as_deref().is_some_and(|name| ["shop", "atlas", "nm5nm5"].contains(&name))) {
        must!(
            bad,
            known.iter().map(|one| one.0).sum::<usize>() == all.0,
            "requests of the projects: {known:?} {all:?}"
        );
        must!(
            bad,
            known.iter().map(|one| one.4).sum::<usize>() == all.4,
            "sessions of the projects: {known:?} {all:?}"
        );
    }
    let one = of(Period::new(None, None, &zone).unwrap(), None, Some(1));
    must!(bad, one.4 == all.4.min(1) && one.0 <= all.0, "only one: {one:?} {all:?}");

    // Two of them.
    if let [a, .., b] = whole.as_slice() {
        let compared = answer::compare(a.clone(), b.clone());
        let far = compared.difference.elapsed_ms;
        must!(bad, i128::from(far) == i128::from(b.elapsed_ms) - i128::from(a.elapsed_ms), "the difference");
        look(&mut bad, words, true, "compare", &json(std::slice::from_ref(&compared)));
        look(&mut bad, words, true, "compare", &text::compare::doc(&compared, &voice(true)).write(Style::Terminal));
    }
    bad
}

/// The same with the program itself, as somebody would use it: the five commands, with whatever options.
fn with_the_program(rng: &mut Rng, program: &str, folder: &Path, prices: &Path, words: bool) -> Vec<String> {
    let mut bad = Vec::new();
    let mut ids: Vec<String> = Vec::new();
    for project in fs::read_dir(folder).into_iter().flatten().flatten() {
        for one in fs::read_dir(project.path()).into_iter().flatten().flatten() {
            let name = one.file_name().to_string_lossy().into_owned();
            ids.extend(name.strip_suffix(".jsonl").map(str::to_owned));
        }
    }
    ids.push("5f".to_owned());
    let out = folder.with_file_name("page.html");
    for command in 0..5 {
        let (a, b) = (ids[rng.below(ids.len())].clone(), ids[rng.below(ids.len())].clone());
        let by = rng.pick(&["day", "project", "model", "agent"]).to_owned();
        let page = out.to_string_lossy().into_owned();
        let mut line: Vec<String> = match command {
            0 => vec!["list".into()],
            1 => vec!["show".into(), a],
            2 => vec!["cost".into(), "--by".into(), by],
            3 => vec!["compare".into(), a, b],
            _ => vec!["page".into(), a, "--out".into(), page],
        };
        if command == 0 || command == 2 {
            let day = moment(START + rng.below(1_500) as i64 * 3_600_000)[..10].to_owned();
            match rng.below(5) {
                0 => line.extend(["--since".into(), day]),
                1 => line.extend(["--until".into(), day]),
                2 => line.extend(["--project".into(), "SHO".into()]),
                3 => line.extend(["--limit".into(), "2".into()]),
                _ => {}
            }
        }
        let (json, names) = (rng.one_in(2), rng.one_in(2));
        line.extend(json.then(|| "--json".to_owned()));
        line.extend((!names).then(|| "--no-names".to_owned()));
        let zone = rng.pick(&["UTC", "Europe/Madrid", "Pacific/Apia"]).to_owned();
        let done = std::process::Command::new("timeout")
            .args(["20", program])
            .args(&line)
            .arg("--from")
            .arg(folder)
            .arg("--prices")
            .arg(prices)
            .env_clear()
            .envs([("PATH", "/usr/bin:/bin"), ("HOME", "/nowhere"), ("TZ", zone.as_str())])
            .output()
            .unwrap();
        let (said, aside) = (String::from_utf8_lossy(&done.stdout), String::from_utf8_lossy(&done.stderr));
        let code = done.status.code().unwrap_or(-1);
        must!(bad, code == 0 || code == 2, "PROGRAM {line:?} ends with {code}: {aside}");
        must!(bad, !aside.contains("a mistake of ours"), "PROGRAM {line:?}: {aside}");
        must!(bad, code == 0 || !aside.is_empty(), "PROGRAM {line:?} fails and says nothing");
        must!(bad, code == 0 || said.is_empty(), "PROGRAM {line:?} fails and says something: {said}");
        must!(bad, aside.lines().all(|line| line.starts_with("cc-past: ")), "PROGRAM {line:?} says {aside}");
        must!(bad, !aside.contains(&*folder.to_string_lossy()), "PROGRAM {line:?} says where it is");
        // What was typed may be repeated, and an id is typed here.
        let shown = if names { said.to_string() } else { said.to_string() + &aside };
        let typed = line.iter().any(|one| one.contains("nm5"));
        look(&mut bad, words, names || typed, "the program", &shown);
        look(&mut bad, words, true, "what the program says aside", &aside);
        if json && code == 0 {
            for one in said.lines() {
                let Ok(one) = serde_json::from_str::<Value>(one) else {
                    bad.push(format!("PROGRAM {line:?} says something that is not JSON"));
                    continue;
                };
                negative(&mut bad, &one, "");
            }
        }
    }
    bad
}

/// No number is less than nothing, apart from those of a difference. And all of them are numbers.
fn negative(bad: &mut Vec<String>, one: &Value, name: &str) {
    match one {
        Value::Object(all) => {
            all.iter().filter(|(name, _)| *name != "difference").for_each(|(name, one)| negative(bad, one, name))
        }
        Value::Array(all) => all.iter().for_each(|one| negative(bad, one, name)),
        Value::Number(number) => must!(bad, number.as_f64().is_some_and(|number| number >= 0.0), "{name} is {number}"),
        Value::Null => {
            must!(
                bad,
                ["cost_usd", "project", "name", "type", "parent", "background", "effort", "started", "ended", "key"]
                    .contains(&name),
                "{name} is nothing"
            );
        }
        _ => {}
    }
}

fn main() {
    let mut words = std::env::args().skip(1);
    let mut number = |usual: u64| words.next().and_then(|word| word.parse().ok()).unwrap_or(usual);
    let (seconds, seed, threads) = (number(20), number(1), number(4));
    let root = std::env::args().nth(4).map_or_else(|| PathBuf::from("/dev/shm/limits"), PathBuf::from);
    fs::create_dir_all(&root).unwrap();
    let prices = root.join("prices.toml");
    fs::write(&prices, PRICES).unwrap();
    std::panic::set_hook(Box::new(|_| {}));
    let (began, turns, sessions, started) = (Instant::now(), AtomicU64::new(0), AtomicU64::new(0), AtomicU64::new(0));
    let slowest: Mutex<(Duration, u64)> = Mutex::default();
    let wrong: Mutex<BTreeMap<String, (u64, u64)>> = Mutex::default();
    std::thread::scope(|scope| {
        for thread in 0..threads {
            let (root, prices, turns, sessions, slowest, wrong, started) =
                (&root, &prices, &turns, &sessions, &slowest, &wrong, &started);
            scope.spawn(move || {
                for turn in 0.. {
                    if began.elapsed() > Duration::from_secs(seconds) {
                        return;
                    }
                    let mut own = seed.wrapping_mul(1_000_000_007) + turn * threads + thread;
                    // Only these ones, to look at them again.
                    if let Ok(only) = std::env::var("ONLY") {
                        let Some(one) = only.split(',').nth((turn * threads + thread) as usize) else { return };
                        own = one.parse().unwrap();
                    }
                    SEED.set(own);
                    let mut rng = Rng(own);
                    let folder = root.join(format!("{thread}")).join("projects");
                    let _ = fs::remove_dir_all(&folder);
                    fs::create_dir_all(&folder).unwrap();
                    let kind = rng.below(3);
                    let mains = make(&mut rng, &folder, kind).unwrap();
                    let since = Instant::now();
                    let bad = catch_unwind(AssertUnwindSafe(|| try_it(&mut rng, &folder, prices, &mains, kind)));
                    let took = since.elapsed();
                    let mut bad = bad;
                    if let (Ok(bad), Ok(program), true) = (&mut bad, std::env::var("CC_PAST"), rng.one_in(3)) {
                        bad.extend(with_the_program(&mut rng, &program, &folder, prices, kind < 2));
                        started.fetch_add(5, Ordering::Relaxed);
                    }
                    turns.fetch_add(1, Ordering::Relaxed);
                    sessions.fetch_add(mains.len() as u64, Ordering::Relaxed);
                    let mut slow = slowest.lock().unwrap();
                    if took > slow.0 {
                        *slow = (took, own);
                    }
                    drop(slow);
                    let bad = bad.unwrap_or_else(|panic| {
                        let said = panic.downcast_ref::<String>().cloned();
                        vec![format!(
                            "PANIC {}",
                            said.or_else(|| panic.downcast_ref::<&str>().map(|one| (*one).to_owned()))
                                .unwrap_or_default()
                        )]
                    });
                    for one in bad {
                        // The same with other numbers is the same.
                        let what: String =
                            one.chars().map(|one| if one.is_ascii_digit() { '0' } else { one }).take(60).collect();
                        let mut wrong = wrong.lock().unwrap();
                        let there = wrong.entry(what).or_insert_with(|| {
                            println!("kind {kind}, seed {own}: {}", one.chars().take(600).collect::<String>());
                            let keep = root.join("kept").join(own.to_string());
                            if !keep.exists() {
                                let _ = fs::create_dir_all(root.join("kept"));
                                let _ = std::process::Command::new("cp").arg("-r").arg(&folder).arg(&keep).status();
                            }
                            (own, 0)
                        });
                        there.1 += 1;
                    }
                }
            });
        }
    });
    let (turns, sessions, started) = (turns.into_inner(), sessions.into_inner(), started.into_inner());
    let (slow, which) = *slowest.lock().unwrap();
    println!(
        "{turns} folders with {sessions} sessions and {started} times the program in {:.0} s; the slowest one took {slow:.1?} (seed {which})",
        began.elapsed().as_secs_f64()
    );
    for (what, (seed, times)) in wrong.lock().unwrap().iter() {
        println!("{times:>7} times, seed {seed}: {what}");
    }
    println!("{} kinds of wrong", wrong.lock().unwrap().len());
    for (what, (took, seed)) in SLOW.lock().unwrap().iter() {
        println!("the slowest `{what}` took {took:.2?} (seed {seed})");
    }
}
