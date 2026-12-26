//! From files that nobody but a test has written to the facts.

mod common;

use cc_past::example::{self, HAIKU, OPUS, RESUMED, SESSION, at};
use cc_past::facts::What::{self, Answered, Wrote};
use cc_past::facts::{Agent, Parent, Session, Tokens};
use cc_past::problem::{Problem, Why};
use cc_past::read::{self, Conversations};
use common::{
    BROKEN, CWD, HALF, SAID, SLUG, World, answered, later, meta, nobodys, notice, others, peer, person, queued, says,
    summed, synthetic, task, text, user, uses, with, without, wrote,
};
use proptest::prelude::*;
use serde_json::{Value, json};
use std::ffi::OsString;
use std::io::ErrorKind;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::process::Command;

const PERSON: What = What::Message { person: true };
const OTHER: What = What::Message { person: false };

/// What comes out of the files of a session.
#[track_caller]
fn read(world: &World, session: &str) -> (Session, Vec<Problem>) {
    let all = Conversations::open(&world.claude()).unwrap();
    let (places, problems) = all.places();
    assert_eq!(problems, []);
    all.read(read::find(&places, session).unwrap()).unwrap()
}

/// What comes out of a session that only has the file of the main agent.
#[track_caller]
fn alone(text: impl AsRef<[u8]>) -> Session {
    let world = World::empty();
    std::fs::write(world.project().join("s.jsonl"), text).unwrap();
    let (session, problems) = read(&world, "s");
    assert_eq!(problems, []);
    session
}

/// The main agent of a file with these lines, and none of them is broken.
#[track_caller]
fn main_of(lines: &[Value]) -> Agent {
    let mut session = alone(text(lines));
    assert_eq!(session.broken_lines, 0);
    session.agents.remove(0)
}

fn whats(agent: &Agent) -> Vec<What> {
    agent.marks.iter().map(|mark| mark.what).collect()
}

/// An answer that uses this tool, with tokens that do not matter.
fn asks(ms: i64, id: &str, call: &str) -> Value {
    wrote(ms, id, OPUS, [1, 2, 3, 4, 5], &[uses(call, "Bash")])
}

fn tokens([input, output, cache_read, cache_write_5m, cache_write_1h]: [i64; 5]) -> Tokens {
    Tokens { input, output, cache_read, cache_write_5m, cache_write_1h }
}

#[test]
fn the_files_of_the_example_give_its_facts() {
    let world = World::example();
    let before = world.everything();
    assert_eq!(read(&world, SESSION), (example::session(), vec![]));
    assert_eq!(read(&world, RESUMED), (example::resumed(), vec![]));
    assert!(world.everything() == before, "something changed where Claude Code has its files");
}

#[test]
fn each_kind_of_line_is_a_message_for_who_it_says() {
    let block = |text: &str| json!({ "type": "text", "text": text });
    let result = json!({ "type": "tool_result", "tool_use_id": "toolu_01", "content": SAID });
    let stopped = json!([block("[Request interrupted by user for tool use]")]);
    let typed = json!({ "promptSource": "typed" });
    let notification = json!({ "origin": { "kind": "task-notification" } });
    let plain = |more: Value| user(0, json!(SAID), more);

    // The line, what it is in the file of the main agent, and in the one of another after what it was launched with.
    let mut cases = vec![
        (answered(0, &[("toolu_01", false)]), Some(Answered), Some(Answered)),
        (user(0, json!([block(SAID), result]), typed.clone()), Some(Answered), Some(Answered)),
        (user(0, json!([result]), json!({ "isMeta": true, "isCompactSummary": true })), Some(Answered), Some(Answered)),
        (with(person(0), json!({ "isCompactSummary": true })), None, None),
        (peer(0), Some(OTHER), Some(OTHER)),
        (without(peer(0), "isMeta"), Some(OTHER), Some(OTHER)),
        (with(person(0), json!({ "isMeta": true })), None, Some(OTHER)),
        (later(0), None, Some(OTHER)),
        // What comes with a picture that an agent has read, or with a skill.
        (user(0, json!([{ "type": "image" }]), json!({ "isMeta": true })), None, None),
        (user(0, json!([block(SAID)]), json!({ "isMeta": true })), None, None),
        (user(0, stopped.clone(), json!({})), None, None),
        (user(0, stopped, typed.clone()), None, None),
        (user(0, json!([{ "type": "image" }, block("[Request interrupted by user]")]), typed.clone()), None, None),
        // Somebody can write that, and it is not the first thing that this one says.
        (user(0, json!("[Request interrupted by user]"), typed.clone()), Some(PERSON), Some(OTHER)),
        (user(0, json!([block(SAID), block("[Request interrupted")]), typed), Some(PERSON), Some(OTHER)),
        (person(0), Some(PERSON), Some(OTHER)),
        (queued(0), Some(PERSON), Some(OTHER)),
        (plain(json!({ "promptSource": "sdk" })), Some(PERSON), Some(OTHER)),
        (notice(0), Some(OTHER), Some(OTHER)),
        (plain(notification), None, Some(OTHER)),
        (plain(json!({ "promptSource": "system" })), None, None),
        (plain(json!({ "promptSource": "something-new" })), None, None),
        (plain(json!({ "origin": { "kind": "something-new" } })), None, None),
        (plain(json!({})), None, None),
        (synthetic(0), Some(Wrote), Some(Wrote)),
    ];
    cases.extend(others(0).into_iter().map(|line| (line, None, None)));
    for (line, main, aside) in cases {
        assert_eq!(whats(&main_of(std::slice::from_ref(&line))), Vec::from_iter(main), "{line}");
        let agent = agent_of(&[task(0), line.clone()]);
        assert_eq!(whats(&agent), [OTHER].into_iter().chain(aside).collect::<Vec<_>>(), "{line}");
    }
    assert_eq!(main_of(&nobodys(0)).marks, []);

    // What an agent is launched with is the first line that can be a message, whatever else it says.
    let stopped = user(0, json!([block("[Request interrupted by user]")]), json!({}));
    let summary = user(0, json!(SAID), json!({ "isCompactSummary": true }));
    assert_eq!(whats(&agent_of(&[stopped, summary, later(1), task(2)])), [OTHER]);
    // Also if it comes next to the result of a tool that nobody knows.
    let both = user(1, json!([result, block(SAID)]), json!({}));
    assert_eq!(whats(&agent_of(&[asks(0, "msg_01", "toolu_01"), both.clone(), both])), [Wrote, OTHER, Answered]);
    // The file says whose a line is, and not the line.
    let line = with(person(0), json!({ "isSidechain": true, "agentId": "a1" }));
    assert_eq!(whats(&main_of(&[line])), [PERSON]);
}

#[test]
fn a_fork_begins_with_the_call_that_launched_it() {
    let world = World::empty();
    let before = [person(0), asks(5, "msg_01", "toolu_01"), answered(6, &[("toolu_01", false)])];
    let launches = wrote(10, "msg_02", OPUS, [1; 5], &[uses("toolu_02", "Agent")]);
    world.session("s", &text(&[&before[..], &[launches.clone(), answered(12, &[("toolu_02", false)])]].concat()));
    let result = json!({ "type": "tool_result", "tool_use_id": "toolu_02", "content": SAID });
    let own = [
        user(11, json!([result, { "type": "text", "text": SAID }]), json!({})),
        with(asks(20, "msg_f1", "toolu_f1"), json!({ "effort": "low" })),
        // Only the first time is its beginning.
        answered(25, &[("toolu_f1", false), ("toolu_02", false)]),
    ];
    let link = json!({ "type": "fork-context-ref", "agentId": "f1" });
    let about = with(meta("fork", "Try the other way", "toolu_02", "high"), json!({ "isFork": true }));
    // It can have the last call of who launched it, or all that this one did before.
    world.agent("s", "f1", Some(&about), &text(&[&[link, launches.clone()][..], &own].concat()));
    world.agent("s", "f2", Some(&about), &text(&[&before[..], &[launches], &own].concat()));

    let (session, problems) = read(&world, "s");
    assert_eq!((problems, session.agents.len()), (vec![], 3));
    for agent in &session.agents[1..] {
        let marks: Vec<_> = agent.marks.iter().map(|mark| (mark.at, mark.what)).collect();
        assert_eq!(marks, [(at(11), OTHER), (at(20), Wrote), (at(25), Answered)], "{}", agent.called());
        assert_eq!((agent.kind.as_deref(), agent.effort.as_deref()), (Some("fork"), Some("low")));
    }
    let ids = |agent: &Agent| agent.requests.iter().map(|request| request.id.clone()).collect::<Vec<_>>();
    assert_eq!(ids(&session.agents[0]), ["msg_01", "msg_02"]);
    assert_eq!(ids(&session.agents[1]), ["msg_f1"]);
    let calls: Vec<_> = session.agents[1].calls.iter().map(|call| (call.id.as_str(), call.ended)).collect();
    assert_eq!(calls, [("toolu_f1", Some(at(25)))]);
}

#[test]
fn the_agents_of_a_workflow_have_a_folder_for_them() {
    let world = World::empty();
    world.session("s", "");
    let lines = |ms| text(&[task(ms), asks(ms + 1, "msg_01", "toolu_01")]);
    world.agent("s", "a1", None, &lines(3));
    let about = json!({ "agentType": "workflow-subagent" });
    world.agent_in("workflows/wf_1", "s", "w1", Some(&about), &format!("{}{BROKEN}", lines(1)));
    world.agent_in("workflows/wf_1", "s", "w2", Some(&about), &lines(2));
    // Whoever goes on with a workflow has a copy of what it did.
    world.agent_in("workflows/wf_2", "s", "w1", Some(&about), &lines(1));
    let folder = world.project().join("s/subagents/workflows");
    std::fs::write(folder.join("wf_1/journal.jsonl"), BROKEN).unwrap();

    let (session, problems) = read(&world, "s");
    let who: Vec<_> = session.agents.iter().map(|agent| (agent.called(), agent.kind.as_deref())).collect();
    let workflow = Some("workflow-subagent");
    assert_eq!(who, [("main", None), ("w1", workflow), ("w2", workflow), ("a1", None)]);
    assert_eq!((problems, session.broken_lines, &session.agents[1].parent), (vec![], 1, &Parent::Main));

    // What is there and nobody reads is said: one that is somewhere else, and names that are not of Claude Code.
    symlink(folder.join("wf_1"), folder.join("wf_3")).unwrap();
    for id in ["main", "ana@shop", "xyzzy-said it", "", &"a".repeat(129)] {
        world.agent("s", id, None, &lines(4));
    }
    let deep = ["d"; 130].join("/");
    std::fs::create_dir_all(folder.join(deep)).unwrap();
    let (session, problems) = read(&world, "s");
    assert_eq!((session.agents.len(), session.unread_files), (4, 7));
    let (whose, stranger) = (|why| Problem::Agents { session: "s".into(), why }, Problem::Stranger("s".into()));
    assert_eq!(problems[..5], vec![stranger; 5]);
    assert_eq!(problems[5..], [whose(Why::Deep), whose(Why::Link)]);
}

/// An agent whose file has these lines, of a session where the main one did nothing.
#[track_caller]
fn agent_of(lines: &[Value]) -> Agent {
    let world = World::empty();
    world.session("s", "");
    world.agent("s", "a1", None, &text(lines));
    let (mut session, problems) = read(&world, "s");
    assert_eq!((problems, session.broken_lines), (vec![], 0));
    session.agents.remove(1)
}

#[test]
fn a_broken_line_is_counted_and_one_that_is_being_written_is_not() {
    let (one, two) = (text(&[person(0)]), text(&[asks(5, "msg_01", "toolu_01")]));
    let whole = two.trim_end();
    for (file, broken, marks) in [
        (format!("{one}{BROKEN}{two}"), 1, 2),
        (format!("{one}{two}{BROKEN}"), 1, 2),
        (format!("{one}{two}{HALF}"), 0, 2),
        (format!("{one}{whole}"), 0, 2),
        (format!("{one}{two}{}", &whole[..whole.len() - 1]), 0, 2),
        (format!("\n{one}\n\r\n  \n{two}\n"), 0, 2),
        // Two that got into one line, and what a computer without power leaves.
        (format!("{one}{whole}{two}"), 1, 1),
        (format!("{one}\0\0\0\n{two}"), 1, 2),
        (String::new(), 0, 0),
    ] {
        let session = alone(&file);
        assert_eq!((session.broken_lines, session.agents[0].marks.len()), (broken, marks), "{file}");
    }

    // The bytes of a letter that is cut are not a text.
    let mut cut = one.clone().into_bytes();
    let said = one.find(SAID).unwrap();
    cut[said] = 0xC3;
    let session = alone([&cut[..], two.as_bytes()].concat());
    assert_eq!((session.broken_lines, session.agents[0].marks.len()), (1, 1));

    // One that is too long, also if nobody has ended it yet.
    let long = with(person(1), json!({ "more": "x".repeat(64 << 20) })).to_string();
    let session = alone(format!("{one}{long}\n{two}"));
    assert_eq!((session.broken_lines, session.agents[0].marks.len()), (1, 2));
    let session = alone(format!("{one}{two}{long}"));
    assert_eq!((session.broken_lines, session.agents[0].marks.len()), (0, 2));
}

#[test]
fn a_file_that_is_cut_anywhere_is_read() {
    let world = World::example();
    let whole = std::fs::read(world.project().join(format!("{SESSION}.jsonl"))).unwrap();
    let facts = example::session().agents.remove(0);
    let all = Conversations::open(&world.claude()).unwrap();
    proptest!(|(length in 0..=whole.len())| {
        std::fs::write(world.project().join("cut.jsonl"), &whole[..length]).unwrap();
        let (session, problems) = all.read(read::find(&all.places().0, "cut").unwrap()).unwrap();
        prop_assert_eq!(problems, vec![]);
        prop_assert!(session.broken_lines <= 1);
        prop_assert!(facts.marks.starts_with(&session.agents[0].marks));
        prop_assert!(session.agents[0].requests.len() <= facts.requests.len());
    });
}

#[test]
fn what_has_another_shape_costs_only_itself() {
    let blocks = json!([7, null, "xyzzy-said", [], { "type": 7 }, { "type": "tool_use" }, uses("toolu_02", "Read")]);
    let mut strange = asks(4, "msg_03", "toolu_03");
    strange["message"]["content"] = blocks;
    let mut nothing = asks(3, "msg_02", "toolu_01");
    nothing["message"]["usage"] = Value::Null;
    let lines = [
        // Before any line that says when it was, nobody knows when this one was.
        with(person(0), json!({ "timestamp": 7 })),
        json!([1, 2]),
        json!("xyzzy-said"),
        Value::Null,
        with(person(1), json!({ "cwd": 7, "origin": "xyzzy-said", "isMeta": "xyzzy-said" })),
        with(asks(2, "msg_01", "toolu_01"), json!({ "message": SAID })),
        nothing,
        with(strange, json!({ "timestamp": 1_796_119_200, "effort": ["high"] })),
        with(asks(5, "msg_04", "toolu_04"), json!({ "timestamp": "xyzzy-said" })),
        user(6, json!(7), json!({ "promptSource": "typed" })),
    ];
    let session = alone(text(&lines));
    let agent = &session.agents[0];
    assert_eq!((session.broken_lines, session.project.as_deref()), (0, Some("shop")));
    assert_eq!(whats(agent), [PERSON, Wrote, Wrote, Wrote, Wrote, PERSON]);
    assert_eq!(agent.marks.iter().map(|mark| mark.at).collect::<Vec<_>>(), [1, 2, 3, 3, 3, 6].map(at));
    let requests: Vec<_> = agent.requests.iter().map(|request| (request.id.as_str(), request.tokens)).collect();
    let some = tokens([1, 2, 3, 4, 5]);
    assert_eq!(requests, [("msg_02", Tokens::default()), ("msg_03", some), ("msg_04", some)]);
    let calls: Vec<_> = agent.calls.iter().map(|call| (call.id.as_str(), &*call.tool)).collect();
    assert_eq!(calls, [("toolu_01", "Bash"), ("toolu_02", "Read"), ("toolu_04", "Bash")]);

    // A name that is there twice, where the last one counts, lines that end as in Windows, and half of a letter.
    let twice =
        asks(2, "msg_01", "toolu_01").to_string().replacen('{', r#"{"type":"user","message":7,"message":8,"#, 1);
    let half = person(1).to_string().replace(SAID, r"\ud83d");
    // Whoever reads by calling itself has no room for this.
    let deep = format!("{}{}", "[".repeat(100_000), "]".repeat(100_000));
    let deep = person(3)
        .to_string()
        .replacen('{', &format!(r#"{{"more":{deep},"#), 1)
        .replace("\"role\":\"user\"", &format!(r#""role":{deep}"#));
    let session = alone(format!("{half}\r\n{twice}\r\n{deep}\r\n"));
    assert_eq!((session.broken_lines, whats(&session.agents[0])), (0, vec![PERSON, Wrote, PERSON]));
    assert_eq!(session.project.as_deref(), Some("shop"));
    assert_eq!(session.agents[0].requests.len(), 1);
}

#[test]
fn a_request_counts_once_with_its_last_usage() {
    let world = World::empty();
    let short = |ms, id: &str, model: &str, all| wrote(ms, id, model, all, &[says()]);
    let nameless = |mut line: Value| {
        line["message"].as_object_mut().unwrap().remove("id");
        line
    };
    let mut silent = short(4, "msg_01", OPUS, [0; 5]);
    silent["message"].as_object_mut().unwrap().remove("usage");
    let mut senseless = short(9, "msg_05", OPUS, [-5, 7_000_000_000, 0, 0, 0]);
    senseless["message"]["usage"]["cache_read_input_tokens"] = json!(1e300);
    senseless["message"]["usage"]["cache_creation"] = json!({ "ephemeral_1h_input_tokens": 9 });
    let mut partly = short(8, "msg_04", OPUS, [1, 1, 1, 30, 12]);
    partly["message"]["usage"]["cache_creation"].as_object_mut().unwrap().remove("ephemeral_5m_input_tokens");
    let main = [
        short(1, "msg_01", HAIKU, [1, 2, 3, 4, 5]),
        short(2, "msg_02", OPUS, [1, 1, 1, 1, 1]),
        short(3, "msg_01", OPUS, [10, 20, 30, 40, 50]),
        silent,
        synthetic(5),
        nameless(short(6, "", OPUS, [9; 5])),
        summed(short(7, "msg_03", OPUS, [1, 1, 1, 30, 12])),
        partly,
        senseless,
        short(10, "msg_06", "a model with spaces", [1; 5]),
    ];
    world.session("s", &text(&main));
    // The second one began before the first one, so what both have is of it.
    let first = [task(20), short(21, "msg_02", OPUS, [7; 5]), short(22, "msg_a", OPUS, [3; 5])];
    let second = [task(10), short(23, "msg_a", OPUS, [4; 5])];
    world.agent("s", "a1", None, &text(&first));
    world.agent("s", "b2", None, &text(&second));
    world.agent("s", "c3", None, "");
    world.agent("s", "a0", None, &text(&second[..1]));

    let (session, _) = read(&world, "s");
    let agents: Vec<_> = session.agents.iter().map(Agent::called).collect();
    assert_eq!(agents, ["main", "a0", "b2", "a1", "c3"]);
    let requests = |agent: usize| {
        let all = session.agents[agent].requests.iter();
        all.map(|one| (one.id.as_str(), one.at, &*one.model, one.tokens)).collect::<Vec<_>>()
    };
    let most = 1_000_000_000;
    assert_eq!(
        requests(0),
        [
            ("msg_01", at(1), OPUS, tokens([10, 20, 30, 40, 50])),
            ("msg_02", at(2), OPUS, tokens([1; 5])),
            ("msg_03", at(7), OPUS, tokens([1, 1, 1, 42, 0])),
            ("msg_04", at(8), OPUS, tokens([1, 1, 1, 30, 12])),
            ("msg_05", at(9), OPUS, tokens([0, most, most, 0, 9])),
            ("msg_06", at(10), "?", tokens([1; 5])),
        ]
    );
    assert_eq!(requests(2), [("msg_a", at(23), OPUS, tokens([4; 5]))]);
    assert_eq!(requests(3), []);
    // Whoever asked for nothing new has worked all the same.
    assert_eq!(session.agents[0].marks.len(), main.len());
    assert_eq!(session.agents[3].marks.len(), first.len());
}

#[test]
fn an_id_that_nobody_expects_is_not_lost() {
    let long = "m".repeat(129);
    let ids = ["xyzzy-said/1+a=", "msg 2", &long];
    let mut lines = vec![person(0)];
    for (at, id) in (1..).zip(ids) {
        lines.push(asks(at, id, id));
        lines.push(asks(at, id, id));
        lines.push(answered(9, &[(id, true)]));
    }
    let agent = main_of(&lines);
    assert_eq!(agent.requests.iter().map(|request| request.at).collect::<Vec<_>>(), [1, 2, 3].map(at));
    let calls: Vec<_> = agent.calls.iter().map(|call| (call.at, call.ended, call.failed)).collect();
    assert_eq!(calls, [1, 2, 3].map(|ms| (at(ms), Some(at(9)), true)));
    // It can be anything, so it is not kept as it is.
    let mut kept = agent.requests.iter().map(|request| &request.id).chain(agent.calls.iter().map(|call| &call.id));
    assert!(kept.all(|id| id.len() == 64 && !id.contains(SAID)), "{agent:?}");
    assert_eq!(main_of(&[asks(1, "", "")]).requests, []);
}

#[test]
fn a_tool_ends_with_its_first_result() {
    let agent = main_of(&[
        asks(1, "msg_01", "toolu_01"),
        asks(2, "msg_01", "toolu_01"),
        wrote(3, "msg_02", OPUS, [0; 5], &[uses("toolu_02", "/home/ana"), uses("toolu_03", "mcp__shop__find")]),
        answered(4, &[("toolu_01", true), ("toolu_03", false), ("toolu_99", true)]),
        answered(5, &[("toolu_01", false)]),
    ]);
    let calls = agent.calls.iter().map(|call| (call.id.as_str(), &*call.tool, call.at, call.ended, call.failed));
    assert_eq!(
        calls.collect::<Vec<_>>(),
        [
            ("toolu_01", "Bash", at(1), Some(at(4)), true),
            ("toolu_02", "?", at(3), None, false),
            ("toolu_03", "mcp__shop__find", at(3), Some(at(4)), false),
        ]
    );
}

#[test]
fn a_call_that_two_files_have_is_of_the_first_agent() {
    let world = World::empty();
    world.session("s", &text(&[asks(1, "msg_01", "toolu_01"), answered(3, &[("toolu_01", false)])]));
    let copied = [task(2), asks(4, "msg_01", "toolu_01"), asks(5, "msg_02", "toolu_02")];
    world.agent("s", "a1", None, &text(&copied));
    let (session, _) = read(&world, "s");
    let calls = |agent: usize| {
        let all = session.agents[agent].calls.iter();
        all.map(|call| (call.id.as_str(), call.at, call.ended)).collect::<Vec<_>>()
    };
    assert_eq!(calls(0), [("toolu_01", at(1), Some(at(3)))]);
    assert_eq!(calls(1), [("toolu_02", at(5), None)]);
}

#[test]
fn who_launched_an_agent_and_what_it_is_called() {
    let world = World::empty();
    world.session("s", "");
    let silent = [task(1), without(asks(2, "msg_01", "toolu_01"), "effort")];
    let whole = meta("Explore", "Read the tests", "toolu_09", "high");
    let key = format!("sk-ant-{}", "a1B2".repeat(8));
    let mut strange = json!({ "agentType": CWD, "description": 7, "toolUseId": [], "effort": "very high" });
    strange["parentAgentId"] = json!(CWD);
    let all = [
        ("whole", Some(whole.clone())),
        ("nobody", None),
        ("empty", Some(json!({}))),
        ("child", Some(with(whole.clone(), json!({ "parentAgentId": "whole" })))),
        ("nameless", Some(with(whole.clone(), json!({ "description": "  ", "parentAgentId": null })))),
        ("long", Some(with(whole.clone(), json!({ "description": "ñ".repeat(300) })))),
        ("path", Some(with(whole.clone(), json!({ "description": "Look at /home/ana/shop" })))),
        ("key", Some(with(whole.clone(), json!({ "description": format!("Try {key}") })))),
        ("accent", Some(with(whole.clone(), json!({ "description": "Disen\u{303}o" })))),
        ("hidden", Some(with(whole.clone(), json!({ "description": "\u{200b} \u{feff}" })))),
        ("strange", Some(strange)),
    ];
    for (id, about) in &all {
        world.agent("s", id, about.as_ref(), &text(&silent));
    }
    let (session, problems) = read(&world, "s");
    assert_eq!((problems, session.unread_files), (vec![], 0));
    let of = |id: &str| session.agents.iter().find(|agent| agent.called() == id).unwrap();
    let said = |id: &str| {
        let agent = of(id);
        let others = [&agent.name, &agent.kind, &agent.launched_by, &agent.effort].map(|text| text.as_deref());
        (agent.parent.clone(), others)
    };
    let usual = |name| [name, Some("Explore"), Some("toolu_09"), Some("high")];
    assert_eq!(said("whole"), (Parent::Main, usual(Some("Read the tests"))));
    assert_eq!(said("nobody"), (Parent::Nobody, [None; 4]));
    assert_eq!(said("empty"), (Parent::Main, [None; 4]));
    assert_eq!(said("child"), (Parent::Agent("whole".to_owned()), usual(Some("Read the tests"))));
    assert_eq!(said("nameless"), (Parent::Main, usual(None)));
    assert_eq!(said("long").1[0], Some("ñ".repeat(200).as_str()));
    assert_eq!(said("path").1[0], Some("Look at ~/shop"));
    assert_eq!(said("key").1[0], Some("Try <key>"));
    assert_eq!((said("accent").1[0], said("hidden").1[0]), (Some("Dise\u{f1}o"), None));
    assert_eq!(said("strange"), (Parent::Nobody, [None, Some("?"), None, Some("?")]));

    // The last line that says its effort is right, and not the other file.
    let changed = with(asks(3, "msg_02", "toolu_02"), json!({ "effort": "low" }));
    world.agent("s", "whole", Some(&whole), &text(&[task(1), asks(2, "msg_01", "toolu_01"), changed]));
    let (session, _) = read(&world, "s");
    assert_eq!(session.agents.iter().find(|agent| agent.called() == "whole").unwrap().effort.as_deref(), Some("low"));

    // Claude Code can cut a letter in two, and the rest is there.
    let half = whole.to_string().replace("Read the tests", r"Read \ud83d");
    std::fs::write(world.project().join("s/subagents/agent-whole.meta.json"), half).unwrap();
    let (session, problems) = read(&world, "s");
    let agent = session.agents.iter().find(|agent| agent.called() == "whole").unwrap();
    assert_eq!((problems, agent.name.as_deref()), (vec![], Some("Read \u{FFFD}")));
    assert_eq!((agent.kind.as_deref(), &agent.parent), (Some("Explore"), &Parent::Main));

    // What cannot be understood is said, and the agent is there. So is what is too large.
    let large = json!({ "agentType": "Explore", "more": "x".repeat(1 << 20) }).to_string();
    let wrong = ErrorKind::InvalidData;
    let abouts = [("{\"description\":\"xyzzy-said", wrong), ("[]", wrong), ("", wrong)];
    for (about, why) in abouts.into_iter().chain([(large.as_str(), ErrorKind::FileTooLarge)]) {
        let file = world.project().join("s/subagents/agent-whole.meta.json");
        std::fs::write(file, about).unwrap();
        let (session, problems) = read(&world, "s");
        let (session_id, agent) = ("s".to_owned(), "whole".to_owned());
        assert_eq!(problems, [Problem::Name { session: session_id, agent, why: Why::System(why) }]);
        assert_eq!((session.unread_files, session.agents.len()), (1, all.len() + 1));
        let agent = session.agents.iter().find(|agent| agent.called() == "whole").unwrap();
        assert_eq!((&agent.kind, &agent.parent, agent.marks.len()), (&None, &Parent::Nobody, 3));
    }
}

#[test]
fn a_project_is_the_last_folder_of_where_it_began() {
    let project = |all: &[&str]| {
        let lines: Vec<_> = all.iter().map(|cwd| with(person(0), json!({ "cwd": cwd }))).collect();
        alone(text(&lines)).project
    };
    for (all, wanted) in [
        (&[CWD, "/home/ana/shop/deep"][..], Some("shop")),
        (&["/home/ana/shop/"], Some("shop")),
        (&[r"C:\Users\ana\shop"], Some("shop")),
        (&["/srv/cafe\u{301}"], Some("caf\u{e9}")),
        (&["/", CWD], None),
        (&["", CWD], Some("shop")),
        // The folder of a person has their name.
        (&["/home/ana"], Some("~")),
        (&[r"C:\Users\ana"], Some("C:~")),
    ] {
        assert_eq!(project(all).as_deref(), wanted, "{all:?}");
    }
    assert_eq!(project(&[&format!("/srv/{}", "ñ".repeat(300))]), Some("ñ".repeat(200)));
    assert_eq!(alone("").project, None);
}

#[test]
fn a_session_is_found_by_how_its_id_begins() {
    let world = World::empty();
    let other = world.claude().join("projects/-home-ana-aside");
    std::fs::create_dir_all(&other).unwrap();
    for id in ["abc", "abcd", "abce", "xyz", "agent-a1", "not an id"] {
        world.session(id, "");
    }
    std::fs::write(world.project().join("notes.txt"), SAID).unwrap();
    std::fs::write(world.claude().join("projects/notes.jsonl"), SAID).unwrap();
    std::fs::write(other.join("xyz.jsonl"), text(&[person(0)])).unwrap();

    let all = Conversations::open(&world.claude()).unwrap();
    let (places, problems) = all.places();
    assert_eq!(problems, []);
    let ids: Vec<_> = places.iter().map(|place| place.session()).collect();
    // One that is next to the projects does not hide them.
    assert_eq!(ids, ["notes", "xyz", "abc", "abcd", "abce", "xyz"]);
    assert_eq!(Conversations::open(&world.claude().join("projects")).unwrap().places().0, places);

    let found = |said: &str| read::find(&places, said).map(|place| place.session());
    assert_eq!(found("abc"), Ok("abc"));
    assert_eq!(found("abcd"), Ok("abcd"));
    let several = |said: &str, ids: &[&str]| {
        Err(Problem::Several { said: said.to_owned(), ids: ids.iter().map(|id| (*id).to_owned()).collect() })
    };
    assert_eq!(found("ab"), several("ab", &["abc", "abcd", "abce"]));
    assert_eq!(found("bc"), Err(Problem::Nobody("bc".to_owned())));
    assert_eq!(found(""), Err(Problem::Nobody(String::new())));
    // The same id in two folders is one answer: the first folder by its name.
    for said in ["xyz", "x"] {
        let (session, _) = all.read(read::find(&places, said).unwrap()).unwrap();
        assert_eq!(session.agents[0].marks.len(), 1, "{said}");
    }
}

#[test]
fn what_cannot_be_read_is_said_and_the_rest_is_there() {
    let world = World::empty();
    let projects = world.claude().join("projects");
    world.session("good", &text(&[person(0)]));
    for id in ["good", "bare"] {
        world.agent(id, "a1", None, &text(&[task(0)]));
    }
    let agents = world.project().join("good/subagents");
    let target = world.home().join("xyzzy-said.jsonl");
    std::fs::write(&target, text(&[person(0)])).unwrap();
    std::fs::create_dir(world.project().join("folder.jsonl")).unwrap();
    assert!(Command::new("mkfifo").arg(world.project().join("pipe.jsonl")).status().unwrap().success());
    symlink(&target, world.project().join("link.jsonl")).unwrap();
    std::fs::create_dir(agents.join("agent-folder.jsonl")).unwrap();
    symlink(&target, agents.join("agent-link.jsonl")).unwrap();
    symlink(&target, agents.join("agent-a1.meta.json")).unwrap();
    symlink(world.project(), projects.join("-xyzzy-said-link")).unwrap();
    world.session("aside", "");
    symlink(world.project().join("good"), world.project().join("aside")).unwrap();

    let all = Conversations::open(&world.claude()).unwrap();
    let (places, mut said) = all.places();
    assert_eq!(said, [Problem::Project(Why::Link)]);
    let ids: Vec<_> = places.iter().map(|place| place.session()).collect();
    assert_eq!(ids, ["aside", "folder", "good", "link", "pipe"]);

    let read = |id: &str| all.read(read::find(&places, id).unwrap());
    for (id, why) in [("folder", Why::Strange), ("link", Why::Link), ("pipe", Why::Strange)] {
        let problem = read(id).unwrap_err();
        assert_eq!(problem, Problem::Session { session: id.to_owned(), why });
        said.push(problem);
    }
    let (session, problems) = read("good").unwrap();
    assert_eq!(session.agents.iter().map(Agent::called).collect::<Vec<_>>(), ["main", "a1"]);
    assert_eq!((session.agents[1].marks.len(), session.unread_files), (1, 3));
    let whose: Vec<_> = problems
        .iter()
        .map(|problem| match problem {
            Problem::Agent { agent, why, .. } => ("agent", agent.as_str(), Some(*why)),
            Problem::Name { agent, why, .. } => ("name", agent.as_str(), Some(*why)),
            _ => ("", "", None),
        })
        .collect();
    let (link, strange) = (Some(Why::Link), Some(Why::Strange));
    assert_eq!(whose, [("name", "a1", link), ("agent", "folder", strange), ("agent", "link", link)]);
    said.extend(problems);
    let (session, problems) = read("aside").unwrap();
    assert_eq!(problems, [Problem::Agents { session: "aside".to_owned(), why: Why::Link }]);
    assert_eq!((session.agents.len(), session.unread_files), (1, 1));
    said.extend(problems);

    // Whoever is root can read everything.
    let closed = world.project().join("closed.jsonl");
    std::fs::write(&closed, SAID).unwrap();
    std::fs::set_permissions(&closed, PermissionsExt::from_mode(0o000)).unwrap();
    if std::fs::File::open(&closed).is_err() {
        let problem = all.read(read::find(&all.places().0, "closed").unwrap()).unwrap_err();
        let why = Why::System(ErrorKind::PermissionDenied);
        assert_eq!(problem, Problem::Session { session: "closed".to_owned(), why });
        said.push(problem);
    }
    // One that has gone since somebody looked.
    std::fs::remove_file(world.project().join("good.jsonl")).unwrap();
    said.push(read("good").unwrap_err());

    let home = world.home().display().to_string();
    for problem in said {
        let text = problem.to_string();
        assert!(!text.contains(SAID) && !text.contains(&home) && !text.contains(SLUG), "{text}");
    }
}

#[test]
fn either_folder_of_claude_code_will_do() {
    let world = World::example();
    let (claude, projects) = (world.claude(), world.claude().join("projects"));
    let ids = |from: &Path| {
        let all = Conversations::open(from).unwrap();
        let (places, problems) = all.places();
        assert_eq!(problems, []);
        for place in &places {
            assert_eq!(all.read(place).unwrap().0.id, place.session());
        }
        places.iter().map(|place| place.session().to_owned()).collect::<Vec<_>>()
    };
    for from in [&claude, &projects, &world.project()] {
        assert_eq!(ids(from), [SESSION, RESUMED], "{}", from.display());
    }
    // The agents are there too when it is a single project.
    let all = Conversations::open(&world.project()).unwrap();
    assert_eq!(all.read(&all.places().0[0]).unwrap().0, example::session());

    // Somebody can have them on another disk, and says so with a link.
    let elsewhere = world.home().join("elsewhere");
    std::fs::rename(&projects, &elsewhere).unwrap();
    symlink(&elsewhere, &projects).unwrap();
    assert_eq!(ids(&claude), [SESSION, RESUMED]);
    // A folder with nothing has no sessions, and one that is not there is a problem.
    assert_eq!(ids(&world.lab()), Vec::<String>::new());
    std::fs::rename(&elsewhere, world.home().join("gone")).unwrap();
    for from in [&claude, &elsewhere] {
        assert_eq!(Conversations::open(from).unwrap_err(), Problem::Folder(ErrorKind::NotFound));
    }

    let usual =
        |config: Option<&str>, home: Option<&str>| read::usual(config.map(OsString::from), home.map(OsString::from));
    assert_eq!(usual(Some("/c"), Some("/h")), Some(PathBuf::from("/c")));
    assert_eq!(usual(Some(""), Some("/h")), Some(PathBuf::from("/h/.claude")));
    assert_eq!(usual(None, Some("/h")), Some(PathBuf::from("/h/.claude")));
    assert_eq!(usual(None, Some("")), None);
    assert_eq!(usual(None, None), None);
}
