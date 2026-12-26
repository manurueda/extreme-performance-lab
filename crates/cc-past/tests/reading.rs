//! From the files to what happened: what each line is, whose it is, and what nobody can break.

mod common;

use cc_past::model::{Agent, Launch, MAIN, Session, Tokens, What, Which};
use cc_past::problem::Problem;
use cc_past::read::{Found, Past, clean, usual};
use common::{BACKGROUND, FOREGROUND, NESTED, Place, SAID, TOKENS, about, at, background, foreground, nested};
use jiff::tz::TimeZone;
use proptest::prelude::*;
use serde_json::{Value, json};
use std::ffi::OsString;
use std::fs::{OpenOptions, Permissions, create_dir_all, set_permissions, write};
use std::io::{ErrorKind, Write as _};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;

use cc_past::model::Sender::{self, Notice, Peer, Person};

const ID: &str = "5f3c2a1b-7c1d-4e0a-9b1e-2d3c4b5a6f70";
const WORK: What = What::Work { more: false };
const MORE: What = What::Work { more: true };

fn open(place: &Place) -> Past {
    Past::open(&place.projects()).unwrap()
}

fn found<'a>(past: &'a Past, id: &str) -> &'a Found {
    past.sessions().iter().find(|one| one.id == id).unwrap()
}

/// The session [`ID`] of a place.
fn read(place: &Place) -> Session {
    let past = open(place);
    past.read(found(&past, ID))
}

fn agent<'a>(session: &'a Session, id: &str) -> &'a Agent {
    session.agents.iter().find(|one| one.id == id).unwrap()
}

/// What happened to an agent, and when: in seconds, as it is written.
fn events(agent: &Agent) -> Vec<(f64, What)> {
    agent.events.iter().map(|event| ((event.at as f64 - at(0.0).0 as f64) / 1000.0, event.what)).collect()
}

fn from(sender: Sender) -> What {
    What::Message(sender)
}

/// What cannot be read of a session, as somebody gets to see it.
fn unread(session: &Session) -> Vec<String> {
    session.unread.iter().map(ToString::to_string).collect()
}

fn agents_of(place: &Place) -> PathBuf {
    place.project("shop").join(ID).join("subagents")
}

fn main_of(place: &Place) -> PathBuf {
    place.project("shop").join(format!("{ID}.jsonl"))
}

fn add(file: &Path, bytes: &[u8]) {
    OpenOptions::new().append(true).open(file).unwrap().write_all(bytes).unwrap();
}

fn pipe(path: &Path) {
    assert!(Command::new("mkfifo").arg(path).status().unwrap().success());
}

// What each line is.

#[test]
fn each_line_is_what_the_table_says() {
    let result = |call: &str| json!({"type": "tool_result", "tool_use_id": call, "content": SAID});
    let failed = |call: &str| json!({"type": "tool_result", "tool_use_id": call, "is_error": true});
    let text = |text: &str| json!({"type": "text", "text": text});
    let image = json!({"type": "image", "source": {"type": "base64", "data": SAID}});
    let origin = |kind: &str| json!({"origin": {"kind": kind}});
    let prompt = |source: &str| json!({"promptSource": source});
    let both = |source: &str, kind: &str| json!({"promptSource": source, "origin": {"kind": kind}});
    let rows = [
        // The result of a tool, whoever says that it is theirs.
        (json!([result("call-1")]), json!({}), Some(MORE)),
        (json!([text(SAID), result("nobody")]), prompt("typed"), Some(MORE)),
        // The person stops it.
        (json!("[Request interrupted by user]"), json!({}), Some(What::Stopped)),
        (json!([text("[Request interrupted by user for tool use]")]), prompt("typed"), Some(What::Stopped)),
        (json!([image, text("[Request interrupted by user]")]), json!({}), Some(What::Stopped)),
        // What there was before, when it does not fit. It is for nobody, whatever else it says.
        (json!(SAID), json!({"isCompactSummary": true}), None),
        (json!(SAID), json!({"isCompactSummary": true, "promptSource": "typed"}), None),
        // Another session, a team or a channel, and Claude Code that goes on by itself: also with `isMeta`.
        (json!(SAID), json!({"origin": {"kind": "peer"}, "isMeta": true}), Some(from(Peer))),
        (json!([text(SAID)]), origin("peer"), Some(from(Peer))),
        (json!(SAID), json!({"origin": {"kind": "coordinator"}, "isMeta": true}), Some(from(Peer))),
        (json!(SAID), both("system", "channel"), Some(from(Peer))),
        (json!(SAID), json!({"origin": {"kind": "auto-continuation"}, "isMeta": true}), Some(from(Notice))),
        // A reminder.
        (json!(SAID), json!({"isMeta": true}), None),
        (json!(SAID), json!({"isMeta": true, "promptSource": "typed"}), None),
        (json!(SAID), json!({"isMeta": true, "promptSource": "system"}), None),
        // An agent or a command that has ended, and a task that was waiting for its hour.
        (json!(SAID), both("system", "task-notification"), Some(from(Notice))),
        (json!([text(SAID)]), prompt("system"), Some(from(Notice))),
        // The person, whatever it says.
        (json!(SAID), prompt("typed"), Some(from(Person))),
        (json!(SAID), prompt("queued"), Some(from(Person))),
        (json!(SAID), prompt("sdk"), Some(from(Person))),
        (json!(SAID), prompt("suggestion_accepted"), Some(from(Person))),
        (json!([text(SAID), image]), prompt("typed"), Some(from(Person))),
        (json!("<b>why?</b>"), prompt("typed"), Some(from(Person))),
        // A command that goes to the model, and those that do not.
        (json!("<command-message>review</command-message>"), json!({}), Some(from(Person))),
        (json!([text("<command-message>review</command-message>")]), json!({}), Some(from(Person))),
        (json!("<command-name>/clear</command-name>"), json!({}), None),
        (json!("<local-command-stdout></local-command-stdout>"), json!({}), None),
        (json!("<local-command-caveat></local-command-caveat>"), json!({}), None),
        // Nobody says whose it is, in a file where others do.
        (json!(SAID), json!({}), None),
        (json!([text(SAID), image]), json!({}), None),
        (json!(SAID), prompt("what-nobody-knows-yet"), None),
        (json!(SAID), origin("what-nobody-knows-yet"), None),
        (json!(null), json!({}), None),
        (json!([]), json!({}), None),
    ];
    let place = Place::new();
    let mut file = place.session("shop", ID);
    file.person(0.0)
        .calls(1.0, "m1", "Bash", "call-1")
        .calls(1.0, "m1", "Read", "call-2")
        .calls(1.5, "m1", "Bash", "3");
    let mut expected = vec![(0.0, from(Person)), (1.0, MORE), (1.0, MORE), (1.5, MORE)];
    for (row, (content, more, what)) in rows.iter().enumerate() {
        let second = 10.0 + row as f64;
        file.user(second, content.clone(), more.clone());
        expected.extend(what.map(|what| (second, what)));
    }
    // One line with several results, and only the first one of each call counts.
    file.user(90.0, json!([result("call-1"), failed("call-2")]), json!({})).fails(95.0, "call-2");
    file.answer(96.0, "m2", json!({"type": "thinking", "thinking": SAID})).says(97.0, "m2");
    expected.extend([(90.0, MORE), (95.0, MORE), (96.0, WORK), (97.0, WORK)]);

    let session = read(&place);
    let main = &session.agents[0];
    assert_eq!(events(main), expected);
    let calls: Vec<_> = main.calls.iter().map(|call| (&*call.tool, call.at, call.done, call.failed)).collect();
    let expected = [
        ("Bash", at(1.0).0, Some(at(10.0).0), false),
        ("Read", at(1.0).0, Some(at(90.0).0), true),
        ("Bash", at(1.5).0, None, false),
    ];
    assert_eq!(calls, expected);
    assert_eq!((session.broken, session.unread.len(), session.agents.len()), (0, 0, 1));
}

#[test]
fn a_subagent_is_born_with_an_order_and_can_get_more() {
    let place = Place::new();
    place.session("shop", ID).person(0.0).says(1.0, "m1");
    let mut file = place.agent("shop", ID, "a1", None);
    // What there was before is not the order, and what somebody writes later without saying more is nothing.
    file.user(2.0, json!(SAID), json!({"isCompactSummary": true}));
    file.order(10.0).calls(11.0, "s1", "Bash", "call-1").result(12.0, "call-1").says(13.0, "s2");
    file.user(20.0, json!(SAID), json!({})).user(21.0, json!(SAID), json!({"promptSource": "typed"}));
    file.message(30.0).says(31.0, "s3");
    file.user(32.0, json!([{"type": "text", "text": SAID}]), json!({"isMeta": true}));
    file.user(33.0, json!([]), json!({"isMeta": true})).notice(40.0).peer(50.0).stops(60.0);
    file.user(70.0, json!(SAID), json!({"origin": {"kind": "auto-continuation"}}));
    let ended = json!({"isMeta": true, "promptSource": "system", "origin": {"kind": "task-notification"}});
    file.user(75.0, json!(SAID), ended);
    // Whatever its order looks like, it is one.
    place.agent("shop", ID, "b1", None).user(80.0, json!("<command-name>"), json!({"isMeta": true})).says(81.0, "s4");
    let expected = [
        (10.0, from(Sender::Agent)),
        (11.0, MORE),
        (12.0, MORE),
        (13.0, WORK),
        (30.0, from(Sender::Agent)),
        (31.0, WORK),
        (32.0, from(Sender::Agent)),
        (40.0, from(Notice)),
        (50.0, from(Peer)),
        (60.0, What::Stopped),
        (70.0, from(Notice)),
        (75.0, from(Notice)),
    ];
    let session = read(&place);
    assert_eq!(events(agent(&session, "a1")), expected);
    assert_eq!(events(agent(&session, "b1")), [(80.0, from(Sender::Agent)), (81.0, WORK)]);
}

#[test]
fn what_the_program_writes_itself_is_work_and_no_request() {
    let place = Place::new();
    let mut file = place.session("shop", ID);
    file.person(0.0).uses("<synthetic>", TOKENS).says(5.0, "error-1").uses("claude-opus-5-6", TOKENS).says(6.0, "m1");
    // An answer that says less than usual is work all the same.
    file.put(7.0, "assistant", json!({"message": {"content": []}})).put(8.0, "assistant", json!({}));
    file.put(9.0, "assistant", json!({"message": {"id": "m2"}}));
    let session = read(&place);
    let main = &session.agents[0];
    assert_eq!(events(main)[1..], [5.0, 6.0, 7.0, 8.0, 9.0].map(|second| (second, WORK)));
    let said = |tokens: Option<Tokens>| tokens.map(|tokens| tokens.output);
    let requests: Vec<_> = main.requests.iter().map(|one| (&*one.model, one.at, said(one.tokens))).collect();
    assert_eq!(requests, [("claude-opus-5-6", at(6.0).0, Some(100)), ("unknown", at(9.0).0, None)]);
}

#[test]
fn the_last_usage_of_an_answer_is_the_good_one() {
    let place = Place::new();
    let mut file = place.session("shop", ID);
    file.person(0.0).uses("claude-opus-5-6", [10, 1, 1_000, 200, 50]).says(5.0, "m1").says(6.0, "m2");
    file.uses("claude-opus-5-6", [11, 340, 1_001, 201, 51]).calls(7.0, "m1", "Bash", "call-1");
    // Whoever says nothing of it takes nothing away.
    file.put(8.0, "assistant", json!({"message": {"id": "m1", "model": "claude-opus-5-6", "content": []}}));
    let session = read(&place);
    let requests = &session.agents[0].requests;
    let said: Vec<_> = requests.iter().map(|one| (one.at, one.tokens.unwrap().output)).collect();
    assert_eq!(said, [(at(5.0).0, 340), (at(6.0).0, 1)]);
    let last = Tokens { input: 11, output: 340, cache_read: 1_001, cache_write_5m: 201, cache_write_1h: 51 };
    assert_eq!(requests[0].tokens, Some(last));
    assert_ne!(requests[0].id, requests[1].id);
    assert_eq!(session.broken, 0);
}

#[test]
fn a_request_that_does_not_say_its_tokens_does_not_say_that_there_were_none() {
    let place = Place::new();
    let mut file = place.session("shop", ID);
    file.person(0.0);
    let nothing = [
        Value::Null,
        json!("many"),
        json!({}),
        json!({"input_tokens": 5}),
        json!({"output_tokens": 5}),
        json!({"input_tokens": "5", "output_tokens": 5}),
        json!({"input_tokens": 5, "output_tokens": 1.5}),
        // The program can call them in another way some day.
        json!({"tokens_in": 5, "tokens_out": 5, "cache_read_input_tokens": 5}),
    ];
    let mut say = |row: usize, usage: &Value| {
        let message = json!({"id": format!("m{row}"), "model": "claude-opus-5-6", "content": [], "usage": usage});
        // Twice, as if it had two blocks.
        for _ in 0..2 {
            file.put(row as f64, "assistant", json!({"message": message}));
        }
    };
    nothing.iter().enumerate().for_each(|(row, usage)| say(row, usage));
    // One that says that there are none says it.
    say(nothing.len(), &json!({"input_tokens": 0, "output_tokens": 0}));
    let session = read(&place);
    let requests = &session.agents[0].requests;
    let said: Vec<_> = requests.iter().map(|one| one.tokens).collect();
    assert_eq!(said, [vec![None; nothing.len()], vec![Some(Tokens::default())]].concat());
    // It worked all the same, and nothing is broken.
    assert_eq!((events(&session.agents[0]).len(), session.broken), (1 + 2 * requests.len(), 0));
}

#[test]
fn a_cache_that_does_not_say_its_age_is_of_five_minutes() {
    let five = "ephemeral_5m_input_tokens";
    let hour = "ephemeral_1h_input_tokens";
    let place = Place::new();
    let mut file = place.session("shop", ID);
    file.person(0.0);
    let rows = [
        (json!({"cache_creation_input_tokens": 900}), (900, 0)),
        (json!({"cache_creation_input_tokens": 900, "cache_creation": {five: 400, hour: 500}}), (400, 500)),
        (json!({"cache_creation_input_tokens": 900, "cache_creation": {hour: 500}}), (400, 500)),
        (json!({"cache_creation_input_tokens": 900, "cache_creation": {five: 400}}), (400, 500)),
        (json!({"cache_creation_input_tokens": 900, "cache_creation": {}}), (900, 0)),
        (json!({"cache_creation_input_tokens": 900, "cache_creation": null}), (900, 0)),
        (json!({"cache_creation": {five: 400, hour: 500}}), (400, 500)),
        // What makes no sense is not there, and nothing is ever less than nothing.
        (json!({"cache_creation_input_tokens": 100, "cache_creation": {hour: 500}}), (0, 500)),
        (json!({"cache_creation_input_tokens": -900, "cache_read_input_tokens": "many"}), (0, 0)),
    ];
    for (row, (usage, _)) in rows.iter().enumerate() {
        let mut usage = usage.clone();
        (usage["input_tokens"], usage["output_tokens"]) = (json!(0), json!(0));
        let message = json!({"id": format!("m{row}"), "model": "claude-opus-5-6", "content": [], "usage": usage});
        file.put(row as f64, "assistant", json!({"message": message}));
    }
    let session = read(&place);
    let requests = &session.agents[0].requests;
    assert_eq!(requests.len(), rows.len());
    for (request, (usage, (five, hour))) in requests.iter().zip(rows) {
        let expected = Tokens { cache_write_5m: five, cache_write_1h: hour, ..Tokens::default() };
        assert_eq!(request.tokens, Some(expected), "{usage}");
    }
}

#[test]
fn a_file_of_an_older_version_says_who_wrote_by_its_text() {
    let place = Place::new();
    let text = |text: &str| json!({"type": "text", "text": text});
    let image = json!({"type": "image", "source": {}});
    let mut file = place.session("shop", ID);
    file.user(0.0, json!(SAID), json!({})).says(1.0, "m1").user(10.0, json!([text(SAID)]), json!({}));
    file.user(20.0, json!([image]), json!({})).user(
        30.0,
        json!([text("<ide_file>a</ide_file>"), text(SAID)]),
        json!({}),
    );
    // What nobody wrote, and what an agent got in the file of the main one.
    file.user(40.0, json!("<command-name>/clear</command-name>"), json!({}));
    file.user(41.0, json!([text("<system-reminder>a</system-reminder>")]), json!({}));
    file.user(42.0, json!(SAID), json!({"isMeta": true})).user(43.0, json!(SAID), json!({"isSidechain": true}));
    file.result(44.0, "nobody");
    // The same session goes on with a version that says it, and from there on only what it says counts.
    file.person(50.0).user(60.0, json!(SAID), json!({})).says(61.0, "m2");
    let expected = [
        (0.0, from(Person)),
        (1.0, WORK),
        (10.0, from(Person)),
        (20.0, from(Person)),
        (30.0, from(Person)),
        (44.0, MORE),
        (50.0, from(Person)),
        (61.0, WORK),
    ];
    assert_eq!(events(&read(&place).agents[0]), expected);
}

#[test]
fn what_nobody_knows_changes_nothing() {
    let (quiet, loud) = (Place::new(), Place::new());
    for (place, noise) in [(&quiet, false), (&loud, true)] {
        let mut main = place.session("shop", ID);
        let mut agent = place.agent("shop", ID, "a1", Some(about("Look", "Explore", "call-1")));
        agent.order(2.0);
        for (at, line) in [(0.0, json!({"promptSource": "typed"})), (8.0, json!({"promptSource": "queued"}))] {
            if noise {
                main.noise(at).line(json!({})).line(json!({"type": null, "timestamp": []})).raw("\n   \n\r\n");
                agent.line(json!({"type": "summary", "summary": SAID})).put(
                    at + 3.0,
                    "system",
                    json!({"content": SAID}),
                );
                main.put(
                    at,
                    "assistant-of-tomorrow",
                    json!({"message": {"id": "m9", "content": [{"type": "tool_use"}]}}),
                );
            }
            let mut line = line;
            if noise {
                line["whatNobodyKnows"] = json!({SAID: [SAID, {"type": "tool_result"}]});
                line["origin"] = json!({"kind": "human", "more": SAID});
            }
            main.user(at, json!(SAID), line).calls(at + 1.0, &format!("m{at}"), "Agent", "call-1");
            agent.says(at + 4.0, &format!("s{at}"));
        }
    }
    let session = loud.project("shop").join(ID);
    for path in ["tool-results/a.txt", "tool-results/agent-b.jsonl", "subagents/journal.jsonl", "subagents/notes"] {
        create_dir_all(session.join(path).parent().unwrap()).unwrap();
        write(session.join(path), SAID).unwrap();
    }
    write(loud.projects().join("notes.txt"), SAID).unwrap();
    write(loud.project("shop").join(format!("{ID}.json")), SAID).unwrap();
    create_dir_all(loud.project("shop").join("memory")).unwrap();
    let (quiet, loud) = (read(&quiet), read(&loud));
    assert_eq!(quiet, loud);
    assert_eq!((loud.agents.len(), loud.broken, loud.agents[1].events.len()), (2, 0, 3));
}

#[test]
fn half_an_emoji_does_not_break_a_line() {
    let place = Place::new();
    let mut file = place.session("shop", ID);
    let half = r"\ud83d";
    let line = |second: u32, kind: &str, more: &str| {
        format!("{{\"type\":\"{kind}\",\"timestamp\":\"2026-12-01T10:00:{second:02}.000Z\",{more}}}\n")
    };
    let message = format!(
        "\"cwd\":\"/home/ana/sh{half}op\",\"promptSource\":\"typed\",\"message\":{{\"content\":\"{half} {SAID}\"}}"
    );
    file.raw(&line(1, "user", &message));
    let block =
        format!("{{\"type\":\"tool_use\",\"id\":\"c1\",\"name\":\"Ba{half}sh\",\"input\":{{\"{half}\":\"{half}\"}}}}");
    let answer =
        format!("\"gitBranch\":\"{half}\",\"message\":{{\"id\":\"m1\",\"model\":\"one\",\"content\":[{block}]}}");
    file.raw(&line(2, "assistant", &answer));
    let result = format!(
        "\"message\":{{\"content\":[{{\"type\":\"tool_result\",\"tool_use_id\":\"c1\",\"content\":\"{half}\"}}]}}"
    );
    file.raw(&line(3, "user", &result));
    file.raw(&line(
        4,
        "user",
        &format!("\"message\":{{\"content\":[{{\"type\":\"text\",\"text\":\"[Request interrupted {half}\"}}]}}"),
    ));
    // A whole one is written in two halves too.
    file.raw(&line(5, "assistant", r#""message":{"id":"m2","model":"\ud83d\ude80 one","content":[]}"#));
    let mut agent = place.agent("shop", ID, "a1", None);
    agent.order(5.0);
    let name = format!("{{\"description\":\"Fix {half} it\",\"agentType\":\"Explore\"}}");
    write(agents_of(&place).join("agent-a1.meta.json"), name).unwrap();
    let session = read(&place);
    assert_eq!((session.broken, session.project.as_deref()), (0, Some("sh\u{fffd}op")));
    let main = &session.agents[0];
    assert_eq!(events(main), [(1.0, from(Person)), (2.0, MORE), (3.0, MORE), (4.0, What::Stopped), (5.0, WORK)]);
    assert_eq!((&*main.calls[0].tool, main.calls[0].done), ("Ba\u{fffd}sh", Some(at(3.0).0)));
    assert_eq!(&*main.requests[1].model, "\u{1f680} one");
    assert_eq!(session.agents[1].name.as_deref(), Some("Fix \u{fffd} it"));
}

// Lines that are not whole.

#[test]
fn a_broken_line_is_counted_and_the_rest_is_read() {
    let place = Place::new();
    let mut file = place.session("shop", ID);
    // They count for something, and nobody can say when.
    file.line(json!({"type": "assistant", "message": {"id": "m0", "model": "one", "content": []}}));
    file.line(json!({"type": "user", "promptSource": "typed", "message": {"content": SAID}, "timestamp": "today"}));
    // These count for nothing, so nobody needs to know it.
    file.line(json!({"type": "user", "isMeta": true, "message": {"content": SAID}})).line(json!({"type": "summary"}));
    file.person(0.0);
    let broken = [
        format!("{{\"type\":\"user\",\"{SAID}"),
        "[]".to_owned(),
        "5".to_owned(),
        "null".to_owned(),
        format!("\"{SAID}\""),
        format!("{{\"type\":\"{SAID}\"}}{{\"type\":\"user\"}}"),
        "{\"type\":\"assistant\",\"message\":{\"content\":[}}".to_owned(),
        "}{".to_owned(),
        "\0\0\0".to_owned(),
    ];
    for line in &broken {
        file.raw(line).raw("\n");
    }
    add(&main_of(&place), b"\xff\xfe\x00\xd8\n");
    file.says(10.0, "m1");
    // A line without its time is of the time of the one before.
    file.line(json!({"type": "assistant", "timestamp": null, "message": {"id": "m2", "model": "one", "content": []}}));
    // A field that is something else is not there, and the line is good.
    file.line(json!({"type": "assistant", "timestamp": 7, "cwd": 8, "effort": [], "message": "none", "isMeta": "no"}));
    file.line(json!({"type": ["user"], "message": 5}));
    // The last of two fields with one name counts, as it does for whoever writes them.
    file.raw(
        "{\"type\":\"user\",\"type\":\"assistant\",\"message\":{\"id\":\"m0\",\"id\":\"m3\",\"model\":\"one\"}}\r\n",
    );
    // A letter that is not whole is no reason to lose what it cost.
    let mut line =
        br#"{"type":"assistant","message":{"id":"m4","model":"one","content":[{"type":"text","text":""#.to_vec();
    line.extend(b"\xe2\x82\"}]}}\n");
    add(&main_of(&place), &line);
    let mut agent = place.agent("shop", ID, "a1", None);
    agent.order(5.0).raw("{\n").says(6.0, "s1");

    let session = read(&place);
    assert_eq!(session.broken, 2 + broken.len() as u64 + 1 + 1);
    let main = &session.agents[0];
    let work = [WORK; 5].map(|what| (10.0, what));
    assert_eq!(events(main), [&[(0.0, from(Person))][..], &work].concat());
    let requests: Vec<&str> = main.requests.iter().map(|one| &*one.id).collect();
    assert_eq!(requests, ["m1", "m2", "m3", "m4"]);
    assert_eq!(session.agents[1].events.len(), 2);
    let answer = place.json(&["list"]);
    assert_eq!((&answer[0]["broken_lines"], &answer[0]["requests"]), (&json!(13), &json!(5)));
}

#[test]
fn a_line_that_is_being_written_is_not_broken() {
    let line = |id: &str| {
        let message = json!({"id": id, "model": "one", "content": [{"type": "text", "text": "¿qué?"}]});
        json!({"type": "assistant", "timestamp": at(9.0).to_string(), "message": message}).to_string()
    };
    let whole = line("m2");
    // Wherever it stops, also in the middle of a letter.
    let letter = whole.find('é').unwrap() + 1;
    for stop in (0..whole.len()).step_by(7).chain([1, letter, whole.len() - 1]) {
        let place = Place::new();
        place.session("shop", ID).person(0.0).says(5.0, "m1");
        add(&main_of(&place), &whole.as_bytes()[..stop]);
        let session = read(&place);
        assert_eq!((session.broken, session.agents[0].requests.len()), (0, 1), "it stops at {stop}");
    }
    // One that has everything but its end counts, and one that could be placed nowhere is broken as any other.
    let place = Place::new();
    place.session("shop", ID).person(0.0).says(5.0, "m1").raw(&whole);
    assert_eq!((read(&place).broken, read(&place).agents[0].requests.len()), (0, 2));
    // The same one is broken if somebody went on after it.
    let place = Place::new();
    place.session("shop", ID).person(0.0).raw(&whole[..40]).raw("\n").says(5.0, "m1");
    assert_eq!((read(&place).broken, read(&place).agents[0].requests.len()), (1, 1));
    // And there are files where nobody has written yet.
    let place = Place::new();
    place.session("shop", ID);
    let session = read(&place);
    assert_eq!((session.broken, session.agents.len(), session.unread.len()), (0, 1, 0));
}

#[test]
fn a_line_that_is_too_long_is_counted_and_not_kept() {
    let place = Place::new();
    let mut file = place.session("shop", ID);
    let long = |id: &str, megabytes: usize| {
        let text = "a \\\"b\\\" ".repeat((megabytes << 20) / 8 + 1);
        let message =
            format!("{{\"id\":\"{id}\",\"model\":\"one\",\"content\":[{{\"type\":\"text\",\"text\":\"{text}\"}}]}}");
        format!("{{\"type\":\"assistant\",\"timestamp\":\"{}\",\"message\":{message}}}", at(5.0))
    };
    file.person(0.0).raw(&long("m1", 5)).raw("\n").raw(&long("m2", 33)).raw("\n").says(6.0, "m3");
    // Nobody can tell whether this one would have been good.
    file.raw(&long("m4", 33));
    let session = read(&place);
    let requests: Vec<&str> = session.agents[0].requests.iter().map(|one| &*one.id).collect();
    assert_eq!((requests, session.broken), (vec!["m1", "m3"], 1));
}

// Who is who.

#[test]
fn a_project_is_called_as_its_last_folder() {
    let ids = ["a1", "b2", "c3", "d4", "e5", "f6", "07"];
    let place = Place::new();
    let line = |second: f64, cwd: Value| {
        let mut line = json!({"type": "user", "promptSource": "typed", "timestamp": at(second).to_string()});
        line["message"] = json!({"content": SAID});
        line["cwd"] = cwd;
        line
    };
    // Where it began, and not where it went. The name of the folder says something else.
    let there = format!("/home/somebody/{SAID}");
    place.session("x", "a1").line(line(60.0, json!(format!("{there}/shop-2"))));
    place.session("x", "a1").line(line(61.0, json!(format!("{there}/shop-2/crates")))).says(62.0, "m1");
    // It says it late, and first there is a folder without a name.
    let mut late = place.session("x", "b2");
    late.line(line(50.0, json!("/"))).line(line(51.0, json!(5)));
    for _ in 0..3_000 {
        late.line(json!({"type": "summary", "summary": SAID.repeat(100)}));
    }
    late.line(line(52.0, json!(format!("{there}/Straße 1/"))));
    // A computer with other bars.
    place.session("x", "c3").line(line(40.0, json!(format!("C:\\Users\\somebody\\{SAID}\\web app"))));
    // Nobody says it.
    place.session("x", "d4").line(line(30.0, json!(null)));
    // Only an agent says it, and the first one to work is the one that counts.
    place.session("x", "e5").line(line(20.0, json!(null)));
    let agents = place.project("x").join("e5/subagents");
    for (id, second, project) in [("a1", 22.0, "second"), ("b1", 21.0, "first")] {
        common::Writer::of(agents.join(format!("agent-{id}.jsonl")), project, "e5", Some(id)).order(second);
    }
    // The file of the session is gone, and its agents are there.
    let agents = place.project("x").join("f6/subagents");
    common::Writer::of(agents.join("agent-c1.jsonl"), "orphan", "f6", Some("c1")).order(10.0).says(11.0, "s1");
    // Another one of a project that there was, before all of the others.
    place.session("x", "07").line(line(1.0, json!(format!("{there}/web app")))).says(2.0, "m7");

    let past = open(&place);
    let names =
        [Some("shop-2"), Some("Straße 1"), Some("web app"), None, Some("first"), Some("orphan"), Some("web app")];
    for (id, name) in ids.into_iter().zip(names) {
        let one = found(&past, id);
        assert_eq!(past.project(one).as_deref(), name, "{id}");
        assert_eq!(past.read(one).project.as_deref(), name, "{id}");
    }
    assert_eq!(past.projects(), ["web app", "orphan", "first", "Straße 1", "shop-2"]);
    let orphan = past.read(found(&past, "f6"));
    assert_eq!((orphan.agents.len(), orphan.agents[0].id.as_str(), orphan.agents[0].unread), (2, MAIN, true));
    assert_eq!(unread(&orphan), ["session f6 cannot be read: no such file or directory"]);
}

#[test]
fn agents_say_who_launched_them() {
    let place = Place::new();
    foreground(&place);
    background(&place);
    nested(&place);
    let past = open(&place);
    let session = past.read(found(&past, NESTED));
    let who: Vec<_> = session
        .agents
        .iter()
        .map(|one| (one.id.as_str(), one.name.as_deref(), one.kind.as_deref(), one.parent.as_deref(), one.launch))
        .collect();
    let launch = |agent, call| Some(Launch { agent, call });
    let expected = [
        (MAIN, None, Some(MAIN), None, None),
        ("c3c3c3", Some("Review the forecast"), Some("general-purpose"), Some(MAIN), launch(0, 0)),
        ("d3d3d3", Some("Look for old data"), Some("Explore"), Some("c3c3c3"), launch(1, 0)),
        ("e3e3e3", Some("Try to break it"), Some("Explore"), Some("c3c3c3"), launch(1, 1)),
    ];
    assert_eq!(who, expected);

    // One that says nobody, one that a lost agent launched, one that says its own call, and two that say each other's.
    let mut main = place.session("shop", ID);
    main.person(0.0).calls(1.0, "m1", "Agent", "call-1");
    let of = |id: &str, more: Value| {
        let mut about = json!({"agentType": "Explore", "description": "Look", "effort": "low"});
        about.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        place.agent("shop", ID, id, Some(about))
    };
    of("a1", json!({})).order(10.0).says(11.0, "s1");
    of("b1", json!({"parentAgentId": "gone", "toolUseId": "nobody"})).order(20.0);
    of("c1", json!({"toolUseId": "own"})).order(30.0).calls(31.0, "s2", "Agent", "own");
    of("d1", json!({"toolUseId": "of-e"})).order(40.0).calls(41.0, "s3", "Agent", "of-d");
    of("e1", json!({"toolUseId": "of-d"})).order(50.0).calls(51.0, "s4", "Agent", "of-e");
    of("f1", json!({"toolUseId": "of-d"})).order(60.0);
    let session = read(&place);
    // A call that launched somebody was never made by them: what is in the file of that one until then is a copy.
    let who: Vec<_> = session.agents[1..].iter().map(|one| (one.id.as_str(), one.parent.as_deref())).collect();
    assert_eq!(who, ["a1", "b1", "d1", "e1", "f1", "c1"].map(|id| (id, Some(if id == "b1" { "gone" } else { MAIN }))));
    assert_eq!((agent(&session, "c1").events.len(), agent(&session, "c1").calls.len()), (0, 0));
    assert!(["a1", "b1", "c1"].iter().all(|id| agent(&session, id).launch.is_none()));
    // From each one you get to one that nobody launched.
    for mut at in 0..session.agents.len() {
        for _ in 0..session.agents.len() {
            at = session.agents[at].launch.map_or(at, |launch| launch.agent);
        }
        assert!(session.agents[at].launch.is_none(), "{}", session.agents[at].id);
    }
    assert_eq!(agent(&session, "f1").launch.map(|launch| launch.call), Some(0));
    // Nor does anybody go round in circles with who is above of whom.
    of("g1", json!({"parentAgentId": "g1"})).order(70.0);
    of("h1", json!({"parentAgentId": "i1"})).order(71.0);
    of("i1", json!({"parentAgentId": "h1"})).order(72.0);
    let session = read(&place);
    for one in &session.agents {
        let mut parent = one.parent.as_deref();
        for _ in 0..session.agents.len() {
            parent = parent.and_then(|id| session.agents.iter().find(|one| one.id == id)?.parent.as_deref());
        }
        assert_eq!(parent, None, "{}", one.id);
    }
    // What its lines say of the effort is later than what is beside them.
    assert_eq!(agent(&session, "a1").effort.as_deref(), Some("medium"));
    assert_eq!(agent(&session, "b1").effort.as_deref(), Some("low"));
}

#[test]
fn an_agent_without_its_file_beside_has_no_name() {
    let place = Place::new();
    place.session("shop", ID).person(0.0).calls(1.0, "m1", "Agent", "call-1");
    place.agent("shop", ID, "a1", None).order(10.0).says(11.0, "s1");
    for (id, text) in [
        ("b1", "{}"),
        ("c1", "not JSON"),
        ("d1", "[1]"),
        ("e1", "{\"agentType\":5,\"description\":\" \\u0007 \",\"toolUseId\":[],\"parentAgentId\":\"\"}"),
        ("f1", ""),
    ] {
        place.agent("shop", ID, id, None).order(20.0);
        write(agents_of(&place).join(format!("agent-{id}.meta.json")), text).unwrap();
    }
    // It did nothing yet, so it goes last.
    place.agent("shop", ID, "a0", None);
    let session = read(&place);
    let who: Vec<_> = session.agents[1..].iter().map(|one| (one.id.as_str(), one.parent.as_deref())).collect();
    let (by_main, by_nobody) = (Some(MAIN), None);
    let expected =
        [("a1", by_nobody), ("b1", by_main), ("c1", None), ("d1", None), ("e1", by_main), ("f1", None), ("a0", None)];
    assert_eq!(who, expected);
    assert!(session.agents[1..].iter().all(|one| one.name.is_none() && one.kind.is_none() && one.launch.is_none()));
    assert_eq!((session.unread.len(), session.broken), (0, 0));
}

#[test]
fn the_agents_of_a_workflow_are_agents_too() {
    let place = Place::new();
    place
        .session("shop", ID)
        .person(0.0)
        .calls(1.0, "m1", "Workflow", "call-w")
        .result(90.0, "call-w")
        .says(91.0, "m2");
    let flow = agents_of(&place).join("workflows/wf_1");
    let deep =
        |folder: &Path, id: &str| common::Writer::of(folder.join(format!("agent-{id}.jsonl")), "shop", ID, Some(id));
    deep(&flow, "w1").order(10.0).says(20.0, "s1");
    let beside = about("Check the prices", "workflow-subagent", "call-w").to_string();
    write(flow.join("agent-w1.meta.json"), beside).unwrap();
    write(flow.join("journal.jsonl"), format!("{{\"type\":\"started\",\"key\":\"{SAID}\"}}\n")).unwrap();
    // One began there and ended in another folder: it is the same one, and what is in both is there once.
    deep(&flow, "w2").order(11.0).calls(12.0, "s2", "Bash", "call-1");
    place.agent("shop", ID, "w2", None).calls(12.0, "s2", "Bash", "call-1").result(30.0, "call-1").says(31.0, "s3");
    // Nobody goes down for ever.
    deep(&agents_of(&place).join("1/2/3/4/5/6/7/8"), "low").order(40.0);
    deep(&agents_of(&place).join("1/2/3/4/5/6/7/8/9"), "lower").order(41.0);

    let session = read(&place);
    let ids: Vec<&str> = session.agents.iter().map(|one| one.id.as_str()).collect();
    assert_eq!(ids, [MAIN, "w1", "w2", "low"]);
    let first = &session.agents[1];
    assert_eq!((first.name.as_deref(), first.launch), (Some("Check the prices"), Some(Launch { agent: 0, call: 0 })));
    let second = &session.agents[2];
    assert_eq!(second.events[0].what, from(Sender::Agent));
    assert_eq!((second.requests.len(), second.calls.len(), second.calls[0].done), (2, 1, Some(at(30.0).0)));
    assert_eq!(unread(&session), ["the agents of session 5f3c2a1b cannot be read: unsupported"]);
    assert_eq!(place.json(&["list"])[0]["agents"], 3);
}

#[test]
fn a_fork_begins_with_what_its_parent_did() {
    let order = json!({"type": "text", "text": SAID});
    let result = |call: &str| json!({"type": "tool_result", "tool_use_id": call, "content": SAID});
    // With the file beside and without it, and with the order in the line of the result or in its own.
    for (beside, together) in [(true, true), (true, false), (false, true), (false, false)] {
        let place = Place::new();
        let mut main = place.session("shop", ID);
        main.person(0.0).calls(2.0, "m0", "Bash", "call-0").result(3.0, "call-0");
        main.says(9.0, "m1").calls(10.0, "m1", "Agent", "call-f").calls(10.0, "m1", "Agent", "call-g");
        main.result(10.1, "call-f").result(10.1, "call-g").says(12.0, "m2").notice(95.0).says(105.0, "m3");
        let beside = beside.then(|| about("Go on", "fork", "call-f"));
        let mut fork = place.agent("shop", ID, "f1", beside.clone());
        // All of that answer is of the main one, and so is another agent that it launched at once.
        fork.says(9.0, "m1").calls(10.0, "m1", "Agent", "call-f").calls(10.0, "m1", "Agent", "call-g");
        if together {
            fork.user(10.1, json!([result("call-f"), order]), json!({}));
        } else {
            fork.user(10.1, json!([result("call-f")]), json!({})).order(10.1);
        }
        fork.calls(20.0, "s1", "Agent", "call-h").result(30.0, "call-h").message(40.0).says(95.0, "s2");

        let session = read(&place);
        let fork = agent(&session, "f1");
        let expected =
            [(10.1, from(Sender::Agent)), (20.0, MORE), (30.0, MORE), (40.0, from(Sender::Agent)), (95.0, WORK)];
        assert_eq!(events(fork), expected, "{beside:?} {together}");
        let requests: Vec<&str> = fork.requests.iter().map(|one| &*one.id).collect();
        assert_eq!((requests, fork.calls.len()), (vec!["s1", "s2"], 1));
        assert_eq!(fork.launch, Some(Launch { agent: 0, call: 1 }));
        assert_eq!(fork.parent.as_deref(), Some(MAIN));
        assert_eq!((session.agents[0].requests.len(), session.agents[0].calls.len()), (4, 3));
    }

    // Whoever launches after it was asked is no fork, whatever its file is missing.
    let place = Place::new();
    place.session("shop", ID).person(0.0);
    place.agent("shop", ID, "a1", None).order(1.0).calls(2.0, "s1", "Agent", "call-1").result(3.0, "call-1");
    let session = read(&place);
    let one = agent(&session, "a1");
    assert_eq!((one.requests.len(), one.calls.len(), one.launch, one.events.len()), (1, 1, None, 3));
}

// Which sessions there are.

#[test]
fn the_beginning_of_an_id_is_enough_if_nobody_else_has_it() {
    let place = Place::new();
    let (first, second) = ("5f3c2a1b-0001-4000-8000-000000000001", "5f3c2a1b-0002-4000-8000-000000000002");
    place.session("shop", first).person(6_060.0).says(6_061.0, "m1");
    place.session("shop", second).person(86_400.0).says(86_401.0, "m2");
    place.session("shop", "70").person(0.0).says(1.0, "m3");
    place.session("shop", "701").person(0.0).says(1.0, "m4");
    // The same id in two folders: the one with more in it is the one.
    place.session("weather", "80").person(0.0).says(1.0, "m5").says(2.0, "m6").says(3.0, "m7");
    place.session("garden", "80").person(0.0).says(1.0, "m8");
    place.session("a", "80").person(0.0).says(1.0, "m9");

    let past = open(&place);
    let zone = TimeZone::UTC;
    let ids: Vec<&str> = past.sessions().iter().map(|one| one.id.as_str()).collect();
    assert_eq!(ids, [first, second, "70", "701", "80", "80", "80"]);
    assert_eq!(past.letters(), 13);
    for (typed, id) in [("5f3c2a1b-0001", first), (second, second), ("70", "70"), ("701", "701"), ("8", "80")] {
        assert_eq!(past.find(typed, &zone).unwrap().id, id, "{typed}");
    }
    for typed in ["8", "80"] {
        let one = past.find(typed, &zone).unwrap();
        assert_eq!((one.folders, past.read(one).project.as_deref()), (3, Some("weather")));
    }
    assert_eq!(found(&past, first).folders, 1);
    let said = past.find("5f", &zone).unwrap_err().to_string();
    let some = "5f3c2a1b-0001 (2026-12-01 11:41) and 5f3c2a1b-0002 (2026-12-02 10:00)";
    assert_eq!(said, format!("2 sessions begin with `5f`: {some}"));
    assert_eq!(past.find("9", &zone), Err(Problem::Nobody("9".to_owned())));
    for typed in ["", "../shop", "5f 3c", "/home/ana", "5f3c2a1b…", "é"] {
        assert_eq!(past.find(typed, &zone), Err(Problem::NotAnId), "{typed}");
    }
    // Five are enough to choose from.
    for id in 0..8 {
        place.session("shop", &format!("9-{id}")).person(f64::from(id)).says(9.0, "m1");
    }
    let Err(Problem::Several { some, more, .. }) = open(&place).find("9", &zone) else { panic!("there are eight") };
    assert_eq!((some.len(), more, some[0].as_str()), (5, 3, "9-0 (2026-12-01 10:00)"));
    assert_eq!(Past::none().find("9", &zone), Err(Problem::Nobody("9".to_owned())));
    assert_eq!((Past::none().letters(), Past::none().projects().len()), (8, 0));
}

#[test]
fn an_old_copy_that_was_set_aside_is_no_session() {
    let place = Place::new();
    foreground(&place);
    background(&place);
    let folder = place.project("shop");
    let file = folder.join(format!("{FOREGROUND}.jsonl"));
    for old in ["orphaned-1764583200000", "orphaned-1764583200001"] {
        std::fs::copy(&file, folder.join(format!("{FOREGROUND}.{old}.jsonl"))).unwrap();
    }
    // Nor is one of an agent another agent.
    let agents = folder.join(FOREGROUND).join("subagents");
    std::fs::copy(agents.join("agent-a1a1a1.jsonl"), agents.join("agent-a1a1a1.orphaned-1.jsonl")).unwrap();
    let past = open(&place);
    let ids: Vec<&str> = past.sessions().iter().map(|one| one.id.as_str()).collect();
    assert_eq!((ids, past.letters()), (vec![FOREGROUND, BACKGROUND], 8));
    assert_eq!(past.notes(), ["2 old copies that Claude Code set aside are not counted"]);
    assert_eq!(past.find(FOREGROUND, &TimeZone::UTC).unwrap().folders, 1);
    assert_eq!(past.read(found(&past, FOREGROUND)).agents.len(), 3);

    let output = place.run(&["show", FOREGROUND]);
    assert_eq!(output.status.code(), Some(0));
    let said = String::from_utf8(output.stderr).unwrap();
    assert_eq!(said, "cc-past: 2 old copies that Claude Code set aside are not counted\n");
}

#[test]
fn without_saying_it_is_the_folder_of_claude_code() {
    let some = |text: &str| Some(OsString::from(text));
    let path = |text: &str| Some(PathBuf::from(text));
    assert_eq!(usual(None, some("/home/ana")), path("/home/ana/.claude/projects"));
    assert_eq!(usual(some("/etc/claude"), some("/home/ana")), path("/etc/claude/projects"));
    assert_eq!(usual(some(""), some("/home/ana")), path("/home/ana/.claude/projects"));
    assert_eq!(usual(some("/etc/claude"), None), path("/etc/claude/projects"));
    assert_eq!((usual(None, None), usual(some(""), some(""))), (None, None));
}

#[test]
fn a_folder_that_is_not_there_is_not_one_without_sessions() {
    let place = Place::new();
    let past = open(&place);
    assert_eq!((past.sessions().len(), past.notes().len()), (0, 0));
    assert_eq!(past.folder(), Some(place.projects().as_path()));
    let why = |path: &Path| Past::open(path).unwrap_err().kind();
    assert_eq!(why(&place.path().join("nothing")), ErrorKind::NotFound);
    assert_eq!(why(&place.prices()), ErrorKind::NotADirectory);

    // The folder of Claude Code, that of its projects and that of a single one are all good, and so is a link to them.
    foreground(&place);
    nested(&place);
    let linked = place.path().join("linked");
    create_dir_all(&linked).unwrap();
    symlink(place.projects(), linked.join("projects")).unwrap();
    for (folder, sessions) in [
        (place.path(), 2),
        (place.projects(), 2),
        (place.project("shop"), 1),
        (linked.clone(), 2),
        (linked.join("projects"), 2),
    ] {
        let past = Past::open(&folder).unwrap();
        assert_eq!((past.sessions().len(), past.notes().len()), (sessions, 0));
        assert!(past.sessions().iter().all(|one| past.read(one).agents.len() > 2));
    }
    // One file that somebody left among the projects does not hide them, nor does a folder of agents where nobody has one.
    write(place.projects().join("notes.jsonl"), "").unwrap();
    create_dir_all(place.project("shop").join("subagents")).unwrap();
    create_dir_all(place.project("shop").join("7e/subagents")).unwrap();
    create_dir_all(place.project("shop").join("7f/tool-results")).unwrap();
    let past = open(&place);
    let ids: Vec<&str> = past.sessions().iter().map(|one| one.id.as_str()).collect();
    assert_eq!((ids, past.notes().len()), (vec![FOREGROUND, NESTED, "notes"], 0));
}

// What goes wrong.

#[test]
fn what_cannot_be_read_is_said_and_the_rest_goes_on() {
    let place = Place::new();
    let closed = |path: &Path| set_permissions(path, Permissions::from_mode(0o000)).unwrap();
    let mut main = place.session("shop", ID);
    main.person(0.0).says(1.0, "m1");
    for (id, second) in [("a1", 10.0), ("b1", 11.0), ("g1", 12.0)] {
        place.agent("shop", ID, id, Some(about("Look", "Explore", "call-1"))).order(second).says(20.0, id);
    }
    let agents = agents_of(&place);
    closed(&agents.join("agent-b1.jsonl"));
    pipe(&agents.join("agent-c1.jsonl"));
    create_dir_all(agents.join("agent-d1.jsonl")).unwrap();
    symlink(agents.join("agent-a1.jsonl"), agents.join("agent-e1.jsonl")).unwrap();
    std::fs::remove_file(agents.join("agent-g1.meta.json")).unwrap();
    pipe(&agents.join("agent-g1.meta.json"));
    write(agents.join("agent-a1.meta.json"), format!("{{\"description\":\"{}\"}}", "a".repeat(70_000))).unwrap();
    create_dir_all(agents.join("workflows")).unwrap();
    closed(&agents.join("workflows"));

    let session = read(&place);
    let who: Vec<_> = session.agents.iter().map(|one| (one.id.as_str(), one.unread, one.events.len())).collect();
    let expected =
        [(MAIN, false, 2), ("a1", false, 2), ("g1", false, 2), ("b1", true, 0), ("c1", true, 0), ("d1", true, 0)];
    assert_eq!(who, [&expected[..], &[("e1", true, 0)]].concat());
    // The name of one that cannot be read is known, if the file beside says it.
    assert_eq!(agent(&session, "b1").name.as_deref(), Some("Look"));
    let expected = [
        "the agents of session 5f3c2a1b cannot be read: permission denied",
        "the name of agent a1 of session 5f3c2a1b cannot be read: file too large",
        "agent b1 of session 5f3c2a1b cannot be read: permission denied",
        "agent c1 of session 5f3c2a1b cannot be read: it is not a file",
        "agent d1 of session 5f3c2a1b cannot be read: it is not a file",
        "agent e1 of session 5f3c2a1b cannot be read: it is not a file",
        "the name of agent g1 of session 5f3c2a1b cannot be read: it is not a file",
    ];
    assert_eq!(unread(&session), expected);
    let output = place.run(&["list", "--json"]);
    assert_eq!(output.status.code(), Some(0));
    let said: String = expected.iter().map(|line| format!("cc-past: {line}\n")).collect();
    assert_eq!(String::from_utf8(output.stderr).unwrap(), said);
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!((&answer["agents"], &answer["unread_files"], &answer["requests"]), (&json!(6), &json!(7), &json!(3)));
    set_permissions(agents.join("workflows"), Permissions::from_mode(0o700)).unwrap();

    // The file of the session is the one that cannot be read, and its agents still worked.
    let place = Place::new();
    foreground(&place);
    let folder = place.project("shop");
    closed(&folder.join(format!("{FOREGROUND}.jsonl")));
    pipe(&folder.join("6a.jsonl"));
    create_dir_all(folder.join("6b.jsonl")).unwrap();
    let past = open(&place);
    let session = past.read(found(&past, FOREGROUND));
    assert_eq!((session.agents.len(), session.agents[0].unread, session.project.as_deref()), (3, true, Some("shop")));
    assert_eq!(unread(&session), ["session 1f0e4c1d cannot be read: permission denied"]);
    assert_eq!((&session.unread[0].what, session.agents[0].kind.as_deref()), (&Which::Main, Some(MAIN)));
    for id in ["6a", "6b"] {
        assert_eq!(unread(&past.read(found(&past, id))), [format!("session {id} cannot be read: it is not a file")]);
    }

    // What nobody can look into is counted, and not named.
    for name in ["-one", "-two"] {
        create_dir_all(place.projects().join(name)).unwrap();
        closed(&place.projects().join(name));
    }
    symlink(place.project("shop"), place.projects().join("-three")).unwrap();
    symlink(folder.join("6b.jsonl"), folder.join("6c.jsonl")).unwrap();
    write(folder.join("what is this.jsonl"), "").unwrap();
    let past = open(&place);
    assert_eq!(past.sessions().len(), 3);
    let notes = [
        "2 folders cannot be read: permission denied",
        "2 links are not followed",
        "1 file is not called as a session, and is not counted",
    ];
    assert_eq!(past.notes(), notes);
    for name in ["-one", "-two"] {
        set_permissions(place.projects().join(name), Permissions::from_mode(0o700)).unwrap();
    }
}

#[test]
fn a_file_that_goes_away_or_grows_meanwhile_is_read_as_far_as_it_was() {
    let place = Place::new();
    foreground(&place);
    let past = open(&place);
    let one = found(&past, FOREGROUND);
    std::fs::remove_file(place.project("shop").join(format!("{FOREGROUND}.jsonl"))).unwrap();
    std::fs::remove_dir_all(place.project("shop").join(FOREGROUND)).unwrap();
    let session = past.read(one);
    assert_eq!((session.agents.len(), session.agents[0].unread), (1, true));
    assert_eq!(unread(&session), ["session 1f0e4c1d cannot be read: no such file or directory"]);

    // Somebody writes faster than anybody reads, and we do not go after them.
    let place = Place::new();
    let mut writer = place.session("shop", ID);
    writer.person(0.0);
    let stop = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for at in 0..20_000 {
                if stop.load(std::sync::atomic::Ordering::Relaxed) {
                    break;
                }
                writer.says(f64::from(at), "m1");
            }
        });
        for _ in 0..10 {
            assert_eq!(read(&place).broken, 0);
        }
        stop.store(true, std::sync::atomic::Ordering::Relaxed);
    });
}

#[test]
fn names_lose_what_looks_like_a_secret_and_what_a_terminal_obeys() {
    // Put together here, so that nobody who looks for secrets in this repository finds one.
    let key = format!("sk-ant-{}", "a1B2".repeat(8));
    let long = "word ".repeat(2_000);
    let cases = [
        ("Check basic functionality", "Check basic functionality"),
        ("Bearer documentation and Basic end-to-end tests", "Bearer documentation and Basic end-to-end tests"),
        ("curl -H 'Authorization: Basic abcdefghijkl'", "curl -H 'Authorization: Basic <token>'"),
        ("Try with bearer abcdefgh.12345678", "Try with bearer <token>"),
        ("Write to ana@example.com", "Write to <email>"),
        ("Look in /home/ana/shop", "Look in ~/shop"),
        ("\u{1b}[31mred\u{7}\u{202e}", "[31mred"),
        ("  two\nlines \t", "two lines"),
    ];
    for (before, after) in cases {
        assert_eq!(clean(before), after);
    }
    assert_eq!(clean(&format!("Use {key} here")), "Use <key> here");
    let cut = clean(&long);
    assert_eq!((cut.chars().count() <= 200, cut.ends_with("word…")), (true, true));
    assert_eq!(clean(&"é".repeat(1 << 20)), format!("{}…", "é".repeat(199)));
    // What is left of a secret after a cut is not one that anybody recognises.
    let much = format!("sk-ant-{} password=hunter2hunter2", "k".repeat(3_979));
    assert_eq!(clean(&much), "<key>");

    // In each of the names that a session has.
    let bad = format!("{key} \u{1b}[2J{}", "x".repeat(300));
    let good = clean(&bad);
    assert!(good.starts_with("<key>") && good.chars().count() == 200 && !good.contains('\u{1b}'), "{good}");
    let place = Place::new();
    let mut main = place.session("shop", ID);
    main.line(json!({"type": "summary", "cwd": format!("/home/ana/{bad}")})).person(0.0).uses(&bad, TOKENS);
    main.calls(1.0, "m1", &bad, "call-1").put(2.0, "assistant", json!({"effort": bad}));
    let mut beside = about(&bad, &bad, "call-1");
    beside["parentAgentId"] = json!(bad);
    beside["effort"] = json!(bad);
    place.agent("shop", ID, "a1", Some(beside)).order(3.0);
    place.session("shop", &key).person(0.0).says(1.0, "m1");
    place.agent("shop", ID, &key, None).order(4.0);
    let session = read(&place);
    let (main, one) = (&session.agents[0], &session.agents[1]);
    let names = [
        session.project.as_deref(),
        main.effort.as_deref(),
        Some(&*main.calls[0].tool),
        Some(&*main.requests[0].model),
        one.name.as_deref(),
        one.kind.as_deref(),
        one.parent.as_deref(),
        one.effort.as_deref(),
    ];
    assert_eq!(names, [Some(good.as_str()); 8]);
    assert_eq!(session.agents[2].id, "<key>");
    let past = open(&place);
    assert_eq!(past.sessions().iter().map(|one| one.id.as_str()).collect::<Vec<_>>(), [ID, "<key>"]);

    // An id that is a text is not kept as it came, and is still the same one twice.
    let place = Place::new();
    let mut main = place.session("shop", ID);
    main.person(0.0).says(1.0, SAID).says(2.0, "two words of somebody").says(3.0, "two words of somebody");
    main.says(4.0, &"m".repeat(1 << 20))
        .calls(5.0, "m1", "Bash", "a call of somebody")
        .result(6.0, "a call of somebody");
    let main = &read(&place).agents[0];
    assert_eq!((main.requests.len(), main.calls[0].done), (4, Some(at(6.0).0)));
    assert!(main.requests[1..].iter().all(|one| one.id.len() <= 100 && !one.id.contains(' ')));
    // An agent cannot pass for the main one.
    place.agent("shop", ID, MAIN, None).order(7.0);
    place.agent("shop", ID, "", None).order(8.0);
    let ids: Vec<String> = read(&place).agents.into_iter().map(|one| one.id).collect();
    assert_eq!(ids, [MAIN, "agent-main"]);
}

#[test]
fn several_at_once_say_the_same_as_one_after_another() {
    let place = Place::new();
    foreground(&place);
    background(&place);
    nested(&place);
    for session in 0..30 {
        let id = format!("a{session:02}");
        let mut main = place.session("shop", &id);
        main.person(0.0);
        for agent in 0..session % 7 {
            let call = format!("call-{agent}");
            main.calls(f64::from(agent), "m1", "Agent", &call);
            let mut one = place.agent("shop", &id, &format!("b{agent}"), Some(about("Look", "Explore", &call)));
            for line in 0..(session * agent) % 40 {
                one.order(f64::from(line)).says(f64::from(line), &format!("s{line}")).raw("{\n");
            }
        }
        if session % 5 == 1 {
            let agents = place.project("shop").join(&id).join("subagents");
            create_dir_all(&agents).unwrap();
            pipe(&agents.join("agent-c1.jsonl"));
            pipe(&agents.join("agent-c2.jsonl"));
        }
    }
    let past = open(&place);
    let mut some: Vec<&Found> = past.sessions().iter().collect();
    let alone: Vec<Session> = some.iter().map(|one| past.read(one)).collect();
    assert_eq!(alone.len(), 33);
    for _ in 0..5 {
        assert_eq!(past.each(&some, |session| session), alone);
    }
    // In the order in which somebody asks for them, and the same one twice if they want.
    some.reverse();
    some.push(some[0]);
    let ids = past.each(&some, |session| session.id);
    assert_eq!(ids, some.iter().map(|one| one.id.clone()).collect::<Vec<_>>());
    assert!(past.each(&[], |session| session).is_empty());
}

/// Any value where a file has another one, with the words that mean something to us.
fn anything() -> impl Strategy<Value = Value> {
    let words = [
        "assistant",
        "user",
        "typed",
        "system",
        "peer",
        "task-notification",
        "tool_use",
        "tool_result",
        "text",
        "Agent",
        "call-1",
        "call-2",
        "m1",
        "main",
        "<synthetic>",
        "[Request interrupted",
        "<command-message>",
        "",
        "/",
        "\u{e000}\u{0}",
        "2026-12-01T10:00:00.000Z",
        "9999-12-31T23:59:59.999Z",
        "1969-12-31T23:59:59.999Z",
    ];
    let leaf = prop_oneof![
        5 => prop::sample::select(words.to_vec()).prop_map(Value::from),
        1 => Just(Value::Null),
        1 => any::<bool>().prop_map(Value::from),
        1 => any::<i64>().prop_map(Value::from),
        1 => any::<f64>().prop_map(Value::from),
        1 => Just(json!(u64::MAX)),
    ];
    leaf.prop_recursive(4, 40, 6, |inner| {
        let keys = [
            "type",
            "id",
            "name",
            "content",
            "message",
            "usage",
            "kind",
            "tool_use_id",
            "is_error",
            "model",
            "text",
            "input_tokens",
            "cache_creation",
            "cache_creation_input_tokens",
            "ephemeral_1h_input_tokens",
        ];
        prop_oneof![
            prop::collection::vec(inner.clone(), 0..6).prop_map(Value::from),
            prop::collection::btree_map(prop::sample::select(keys.to_vec()), inner, 0..8)
                .prop_map(|all| Value::Object(all.into_iter().map(|(key, value)| (key.to_owned(), value)).collect())),
        ]
    })
}

/// A line of a file: one that could be, one with anything in its fields, one that was cut, or whatever.
fn any_line() -> impl Strategy<Value = Vec<u8>> {
    let good = (0..100_000_u64, prop::sample::select(vec!["user", "assistant"]), 0..4_u8, 0..3_u8).prop_map(
        |(ms, kind, request, call)| {
            let call = format!("call-{call}");
            let content = if kind == "user" {
                json!([{"type": "tool_result", "tool_use_id": call, "content": SAID}])
            } else {
                json!([{"type": "tool_use", "id": call, "name": "Agent", "input": SAID}])
            };
            let at = cc_past::json::Utc(at(0.0).0 + ms).to_string();
            let usage = json!({"input_tokens": 5, "output_tokens": 7});
            let message = json!({"id": format!("m{request}"), "model": "one", "content": content, "usage": usage});
            json!({"type": kind, "timestamp": at, "promptSource": "typed", "cwd": "/home/ana/shop", "message": message})
        },
    );
    let keys = [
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
    ];
    let changes = prop::collection::btree_map(prop::sample::select(keys.to_vec()), anything(), 0..4);
    let line = (good, changes).prop_map(|(mut line, changes)| {
        for (key, value) in changes {
            line[key] = value;
        }
        line["gitBranch"] = json!(SAID);
        format!("{line}\n").into_bytes()
    });
    let line = line.boxed();
    prop_oneof![
        6 => line.clone(),
        1 => (line, any::<prop::sample::Index>()).prop_map(|(line, end)| line[..end.index(line.len())].to_vec()),
        1 => prop::collection::vec(any::<u8>(), 0..80),
        1 => Just(b"\n".to_vec()),
    ]
}

fn any_file() -> impl Strategy<Value = Vec<u8>> {
    prop::collection::vec(any_line(), 0..20).prop_map(|lines| lines.concat())
}

/// A session with these files and whatever beside them.
fn whatever(main: &[u8], agents: &[(Vec<u8>, Value)]) -> Place {
    let place = Place::new();
    create_dir_all(agents_of(&place)).unwrap();
    write(main_of(&place), main).unwrap();
    for (number, (lines, about)) in agents.iter().enumerate() {
        write(agents_of(&place).join(format!("agent-a{number}.jsonl")), lines).unwrap();
        write(agents_of(&place).join(format!("agent-a{number}.meta.json")), about.to_string()).unwrap();
    }
    place
}

fn any_agents() -> impl Strategy<Value = Vec<(Vec<u8>, Value)>> {
    let about = (anything(), anything(), prop::sample::select(vec!["call-0", "call-1", "call-2", "none"])).prop_map(
        |(name, parent, call)| json!({"description": name, "parentAgentId": parent, "toolUseId": call, "prompt": SAID}),
    );
    prop::collection::vec((any_file(), about), 0..4)
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 300, ..ProptestConfig::default() })]
    #[test]
    fn no_file_makes_it_fail(main in any_file(), agents in any_agents()) {
        let place = whatever(&main, &agents);
        let past = open(&place);
        let one = found(&past, ID);
        let session = past.read(one);
        prop_assert_eq!(past.project(one), session.project.clone());
        prop_assert_eq!(session.agents.len(), agents.len() + 1);
        prop_assert!(session.unread.is_empty());
        // Every line is good, broken or of nobody, and no more than there are.
        let files = agents.iter().map(|(lines, _)| lines).chain([&main]);
        let lines: usize = files.map(|lines| lines.iter().filter(|byte| **byte == b'\n').count() + 1).sum();
        prop_assert!(session.broken <= lines as u64);
        let all = format!("{session:?}");
        prop_assert!(!common::tells(&all));
        for agent in &session.agents {
            if let Some(launch) = agent.launch {
                prop_assert!(launch.call < session.agents[launch.agent].calls.len());
            }
        }
    }
}

proptest! {
    // The whole program, and `run` looks into what it says.
    #![proptest_config(ProptestConfig { cases: 24, ..ProptestConfig::default() })]
    #[test]
    fn no_file_makes_the_program_fail(main in any_file(), agents in any_agents()) {
        let place = whatever(&main, &agents);
        foreground(&place);
        let page = place.home().join("page.html");
        for words in [
            &["list"][..],
            &["show", ID],
            &["cost", "--by", "model"],
            &["compare", ID, FOREGROUND],
            &["page", ID, "--out", page.to_str().unwrap()],
        ] {
            let output = place.run(words);
            let said = String::from_utf8(output.stderr).unwrap();
            prop_assert!(!said.contains("a mistake of ours"), "{words:?}: {said}");
            let empty = said.contains("nobody said or did anything") || said.contains("there is nothing in session");
            prop_assert_eq!(output.status.code(), Some(if empty { 2 } else { 0 }), "{:?}: {}", words, said);
        }
    }
}
