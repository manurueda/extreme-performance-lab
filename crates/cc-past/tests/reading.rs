//! What the library understands of the files, and what it does with those that are broken, or are not there.

mod common;

use cc_past::prices::Prices;
use cc_past::{Filter, Past, Trouble};
use common::*;
use serde_json::{Value, json};

type Row<'a> = &'a dyn Fn(&mut Lines, i64);

/// An answer before this line, another one after it, and the line once more at the end. A message is then the beginning
/// of the second stretch and ends nothing, work goes on to the end, and what is for nobody changes nothing.
fn around(mut lines: Lines, row: Row<'_>) -> (Vec<(i64, i64)>, u64) {
    let begun = if lines.is_main() { lines.person(0) } else { lines.errand(0) };
    begun.answer(1_000);
    row(&mut lines, 10_000);
    lines.answer(20_000);
    row(&mut lines, 30_000);
    let show = Folder::with(&[&lines]).show("s1");
    (stretches(show.by_agent.last().unwrap()), show.summary.rounds)
}

/// When each stretch begins and ends.
type Stretches = &'static [(i64, i64)];

const MESSAGE: Stretches = &[(0, 1_000), (10_000, 20_000)];
const WORK: Stretches = &[(0, 30_000)];
const NOTHING: Stretches = &[(0, 20_000)];

fn text(says: &str, more: Value) -> impl Fn(&mut Lines, i64) {
    let says = Value::from(format!("{says} SECRET"));
    move |lines: &mut Lines, ms| {
        lines.user(ms, says.clone(), more.clone());
    }
}

fn list(says: &str, more: Value) -> impl Fn(&mut Lines, i64) {
    let blocks =
        json!([{"type": "image", "source": {"data": "SECRET"}}, {"type": "text", "text": format!("{says} SECRET")}]);
    move |lines: &mut Lines, ms| {
        lines.user(ms, blocks.clone(), more.clone());
    }
}

#[test]
fn each_line_that_comes_in_is_for_whom_the_format_says() {
    let by = |source: &str| json!({"promptSource": source});
    let result = |lines: &mut Lines, ms| {
        lines.results(ms, &[("toolu_1", false), ("toolu_2", true)]);
    };
    let notice = |lines: &mut Lines, ms| {
        lines.notice(ms);
    };
    let peer = |lines: &mut Lines, ms| {
        lines.peer(ms);
    };
    let summary = |lines: &mut Lines, ms| {
        lines.raw(r#"{"type":"system","subtype":"compact_boundary","content":"SECRET"}"#);
        lines.user(ms, json!("SECRET summary"), json!({"isCompactSummary": true}));
    };
    let others = |lines: &mut Lines, ms| {
        for kind in ["system", "attachment", "queue-operation", "ai-title", "of-tomorrow"] {
            lines.raw(json!({"type": kind, "timestamp": at(ms).to_string(), "content": "SECRET"}).to_string());
        }
        lines.raw(r#"{"type":"summary","summary":"SECRET"}"#).raw(r#"{"nothing":"SECRET"}"#);
    };
    let rows: [(&str, Row<'_>, Stretches, u64); 18] = [
        ("a result", &result, WORK, 1),
        ("typed", &text("hello", by("typed")), MESSAGE, 3),
        ("queued", &text("hello", by("queued")), MESSAGE, 3),
        ("sdk", &text("hello", by("sdk")), MESSAGE, 3),
        ("typed, with a picture", &list("hello", by("typed")), MESSAGE, 3),
        ("typed, about a command", &text("<command-name> is a mark", by("typed")), MESSAGE, 3),
        ("a notice", &notice, MESSAGE, 1),
        ("of the program, and not a notice", &text("hello", by("system")), NOTHING, 1),
        ("of another session", &peer, MESSAGE, 1),
        ("a summary", &summary, NOTHING, 1),
        ("a reminder", &text("hello", json!({"isMeta": true})), NOTHING, 1),
        (
            "a reminder that says who wrote it",
            &text("hello", json!({"isMeta": true, "promptSource": "typed"})),
            NOTHING,
            1,
        ),
        ("a command", &text("<command-name>/clear</command-name>", json!({})), NOTHING, 1),
        ("what a command prints", &text("<local-command-stdout>", json!({})), NOTHING, 1),
        ("a warning about commands", &text("<local-command-caveat>", json!({})), NOTHING, 1),
        ("an interruption", &list("[Request interrupted by user]", json!({})), NOTHING, 1),
        ("a text that nobody signs", &text("hello", json!({})), NOTHING, 1),
        ("other types", &others, NOTHING, 1),
    ];
    for (what, row, expected, rounds) in rows {
        assert_eq!(around(Lines::main("s1"), row), (expected.to_vec(), rounds), "{what}");
    }
}

#[test]
fn every_text_is_for_a_subagent_but_for_what_the_program_writes() {
    let result = |lines: &mut Lines, ms| {
        lines.result(ms, "toolu_1");
    };
    let notice = |lines: &mut Lines, ms| {
        lines.notice(ms);
    };
    let rows: [(&str, Row<'_>, Stretches); 8] = [
        ("a result", &result, WORK),
        ("a later message", &text("and this", json!({"isMeta": true})), MESSAGE),
        ("a list", &list("and this", json!({"isMeta": true})), MESSAGE),
        ("a notice", &notice, MESSAGE),
        ("a summary", &text("so far", json!({"isCompactSummary": true})), NOTHING),
        ("a command", &text("<command-name>/clear</command-name>", json!({"isMeta": true})), NOTHING),
        ("what a command prints", &text("<local-command-stdout>", json!({})), NOTHING),
        ("an interruption", &list("[Request interrupted by user]", json!({})), NOTHING),
    ];
    for (what, row, expected) in rows {
        assert_eq!(around(Lines::agent("s1", "a1"), row), (expected.to_vec(), 0), "{what}");
    }
}

#[test]
fn in_an_older_file_the_text_says_who_wrote_it() {
    let mut main = Lines::main("s1");
    for (nth, says) in [
        "a question",
        "<command-name>/clear</command-name>",
        "<local-command-stdout>",
        "<local-command-caveat>",
        "[Request interrupted by user]",
    ]
    .into_iter()
    .enumerate()
    {
        let ms = nth as i64 * 10_000;
        main.user(ms, format!("{says} SECRET").into(), json!({})).answer(ms + 1_000);
    }
    main.user(60_000, "a reminder SECRET".into(), json!({"isMeta": true})).answer(61_000);
    main.user(70_000, "a summary SECRET".into(), json!({"isCompactSummary": true})).answer(71_000);
    main.user(80_000, "<task-notification>SECRET".into(), json!({})).answer(81_000);
    main.user(90_000, json!([{"type": "text", "text": "another question SECRET"}]), json!({})).answer(91_000);
    // From here on the file says who writes, so what nobody signs is of nobody.
    main.person(100_000).answer(101_000);
    main.user(110_000, "a text SECRET".into(), json!({})).answer(111_000);
    let show = Folder::with(&[&main]).show("s1");
    let expected = [(0, 71_000), (80_000, 81_000), (90_000, 91_000), (100_000, 111_000)];
    assert_eq!(stretches(&show.by_agent[0]), expected);
    let rounds: Vec<i64> = show.by_round.iter().map(|round| since_begin(round.started)).collect();
    assert_eq!(rounds, [0, 90_000, 100_000]);
}

#[test]
fn a_message_that_nobody_answers_begins_nothing() {
    let mut main = Lines::main("s1");
    main.person(0).person(5_000).answer(7_000).person(9_000);
    let show = Folder::with(&[&main]).show("s1");
    assert_eq!(stretches(&show.by_agent[0]), [(5_000, 7_000)]);
    assert_eq!((show.summary.elapsed_ms, show.summary.rounds), (2_000, 3));
}

#[test]
fn work_without_its_message_begins_with_its_first_line() {
    let mut main = Lines::main("s1");
    main.raw("half of a SECRET").answer(5_000).answer(8_000).person(10_000).answer(12_000);
    let show = Folder::with(&[&main]).show("s1");
    assert_eq!(stretches(&show.by_agent[0]), [(5_000, 8_000), (10_000, 12_000)]);
    assert_eq!((show.summary.broken_lines, show.summary.rounds), (1, 1));
    // What was asked before that round is of none.
    assert_eq!((show.summary.requests, show.by_round[0].requests), (3, 1));
}

#[test]
fn a_clock_that_jumps_back_gives_no_negative_time() {
    let mut main = Lines::main("s1");
    main.person(20_000).answer(30_000).person(25_000).uses(26_000, &[("toolu_1", "Bash")]).result(24_000, "toolu_1");
    main.person(40_000).answer(35_000);
    let show = Folder::with(&[&main]).show("s1");
    assert_eq!(stretches(&show.by_agent[0]), [(20_000, 30_000), (25_000, 26_000), (40_000, 40_000)]);
    assert_eq!((show.summary.elapsed_ms, show.summary.working_ms, show.summary.waiting_ms), (20_000, 10_000, 10_000));
    assert_eq!((show.by_tool[0].calls, show.by_tool[0].total_ms, show.by_tool[0].unfinished), (1, 0, 0));
    let rounds: Vec<(i64, i64)> =
        show.by_round.iter().map(|round| (since_begin(round.started), since_begin(round.ended))).collect();
    assert_eq!(rounds, [(20_000, 25_000), (25_000, 40_000), (40_000, 40_000)]);
}

#[test]
fn a_line_that_is_being_written_is_not_broken() {
    for part in ["{\"type\":\"assistant\",\"timest".as_bytes(), b"{", &"{\"type\":\"\u{f1}".as_bytes()[..10]] {
        let mut main = Lines::main("s1");
        main.person(0).answer(1_000).cut(part);
        let summary = Folder::with(&[&main]).show("s1").summary;
        assert_eq!((summary.broken_lines, summary.working_ms), (0, 1_000));
    }
    // It is whole, and only its line break is missing.
    let (mut main, mut last) = (Lines::main("s1"), Lines::main("s2"));
    last.answer(2_000);
    main.person(0).answer(1_000).cut(last.without_break());
    let summary = Folder::with(&[&main]).show("s1").summary;
    assert_eq!((summary.broken_lines, summary.working_ms, summary.requests), (0, 2_000, 2));
}

#[test]
fn a_broken_line_is_counted_and_the_rest_goes_on() {
    let broken: [&[u8]; 8] = [
        b"{\"type\":\"user\",\"message\":\"SECRET",
        b"SECRET",
        b"[]",
        b"5",
        b"{} {}",
        b"{\"type\":\"assistant\",\"message\":{\"content\":\"\xff SECRET\"}}",
        br#"{"type":"assistant","uuid":"u1","message":{"content":"SECRET"}}"#,
        br#"{"type":"user","timestamp":"SECRET","message":{"content":"SECRET"}}"#,
    ];
    let mut main = Lines::main("s1");
    main.person(0).answer(1_000);
    for line in broken {
        main.raw(line);
    }
    // These are nothing, or are of nobody, and need no time.
    main.raw("").raw(" \t\r").raw(r#"{"type":"ai-title","title":"SECRET"}"#).raw("{}").answer(3_000);
    let mut agent = Lines::agent("s1", "a1");
    agent.errand(500).raw("SECRET").answer(2_000);
    let summary = Folder::with(&[&main, &agent]).past().show("s1", &Prices::default()).unwrap().answer.summary;
    assert_eq!((summary.broken_lines, summary.requests, summary.working_ms), (broken.len() as u64 + 1, 3, 3_000));
}

#[test]
fn a_line_without_an_end_is_skipped_and_a_long_one_is_read() {
    let mut main = Lines::main("s1");
    main.person(0).uses(1_000, &[("toolu_1", "Read")]);
    let long = json!([{"type": "tool_result", "tool_use_id": "toolu_1", "content": "SECRET ".repeat(1 << 20)}]);
    main.user(3_000, long, json!({})).raw(vec![b'x'; (64 << 20) + 1]).answer(5_000);
    let show = Folder::with(&[&main]).show("s1");
    assert_eq!((show.summary.broken_lines, show.summary.working_ms), (1, 5_000));
    assert_eq!((show.by_tool[0].total_ms, show.by_tool[0].unfinished), (2_000, 0));
}

#[test]
fn a_field_of_another_shape_is_as_if_it_were_not_there() {
    let mut main = Lines::main("s1");
    main.person(0);
    let odd = [
        json!({"message": {"id": 7, "model": {}, "content": "SECRET", "usage": "many"}, "effort": 3, "cwd": ["SECRET"]}),
        json!({"message": {"id": "m1", "model": OPUS, "content": {"a": 1}, "usage": {"input_tokens": -4, "output_tokens": "5"}}}),
        json!({"message": {"id": "m2", "model": OPUS, "content": [7, "SECRET", {"type": 1}, {"type": "tool_use", "id": 5}], "usage": {"output_tokens": 5}}}),
        json!({"message": "SECRET", "isSidechain": "no", "uuid": null}),
    ];
    for (nth, more) in odd.into_iter().enumerate() {
        main.user(1_000 + nth as i64, "SECRET".into(), json!({"type": "assistant"}));
        main.change_last(&more);
    }
    let odd = json!({"promptSource": {"typed": "SECRET"}, "origin": "peer", "isMeta": "true", "isCompactSummary": 1});
    main.user(9_000, "SECRET".into(), odd).answer(10_000);
    let show = Folder::with(&[&main]).show("s1");
    assert_eq!((show.summary.broken_lines, show.summary.requests), (0, 5));
    assert_eq!((show.summary.tokens.input, show.summary.tokens.output), (10, 205));
    assert_eq!(show.by_agent[0].models, [OPUS]);
    assert!(show.by_tool.is_empty());
    assert_eq!(stretches(&show.by_agent[0]), [(0, 10_000)]);
}

#[test]
fn an_error_of_the_program_is_work_and_not_a_request() {
    let mut main = Lines::main("s1");
    main.person(0).answer(1_000).error(4_000);
    let show = Folder::with(&[&main]).show("s1");
    assert_eq!((show.summary.working_ms, show.summary.requests), (4_000, 1));
    assert_eq!(show.by_agent[0].models, [OPUS]);
}

#[test]
fn what_a_meta_file_does_not_say_is_not_known() {
    let mut main = Lines::main("s1");
    main.person(0).answer(9_000);
    let folder = Folder::with(&[&main]);
    let mut agents = Vec::new();
    for (nth, says) in [
        None,
        Some("SECRET, and not JSON"),
        Some(r#"{"agentType":"Explore"}"#),
        Some(r#"{"agentType":5,"description":["SECRET"],"parentAgentId":{},"effort":null}"#),
        Some(r#"{"description":" two\n lines\u202e ","parentAgentId":"a1","effort":"low"}"#),
        Some(r#"{"parentAgentId":"/home/SECRET"}"#),
        Some(r#"{"parentAgentId":"gone"}"#),
    ]
    .into_iter()
    .enumerate()
    {
        let mut agent = Lines::agent("s1", &format!("a{nth}"));
        agent.errand(1_000 + nth as i64).answer(5_000);
        folder.write(&agent);
        says.into_iter().for_each(|says| folder.meta(&agent, says));
        agents.push(agent);
    }
    let told = folder.past().show("s1", &Prices::default()).unwrap();
    assert_eq!(
        told.remarks,
        ["the name of the agent a1 of the session s1 could not be read: it does not say what it should"]
    );
    assert_eq!((told.answer.summary.agents, told.answer.summary.unread_files), (7, 1));
    let found: Vec<[Option<&str>; 4]> = told.answer.by_agent[1..]
        .iter()
        .map(|one| [&one.kind, &one.name, &one.parent, &one.effort].map(|said| said.as_deref()))
        .collect();
    let expected = [
        [None, None, None, Some("high")],
        [None, None, None, Some("high")],
        [Some("Explore"), None, Some("main"), Some("high")],
        [None, None, Some("main"), Some("high")],
        [None, Some("two lines"), Some("a1"), Some("low")],
        [None, None, None, Some("high")],
        [None, None, Some("gone"), Some("high")],
    ];
    assert_eq!(found, expected);
}

/// Takes all permissions from a file or a folder, and gives them back at the end so that it can be deleted.
#[cfg(unix)]
struct Closed(std::path::PathBuf, std::fs::Permissions);

#[cfg(unix)]
impl Closed {
    /// Nothing if whoever runs this can read it all the same, as root can.
    fn new(path: std::path::PathBuf) -> Option<Self> {
        use std::os::unix::fs::PermissionsExt;
        let before = std::fs::metadata(&path).unwrap().permissions();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
        let closed = Self(path, before);
        let open = std::fs::read(&closed.0).is_ok() || std::fs::read_dir(&closed.0).is_ok();
        (!open).then_some(closed)
    }
}

#[cfg(unix)]
impl Drop for Closed {
    fn drop(&mut self) {
        let _ = std::fs::set_permissions(&self.0, self.1.clone());
    }
}

#[cfg(unix)]
#[test]
fn a_file_that_nobody_lets_us_read_is_said_and_the_rest_goes_on() {
    let folder = Folder::new();
    team(&folder, "s1");
    let mut other = Lines::main("s2");
    other.person(0).answer(1_000);
    folder.write(&other);
    let mut far = Lines::main("s3").working_in("/home/SECRET-ana/far");
    far.person(0).answer(1_000);
    folder.write(&far);

    let agent = folder.file(&Lines::agent("s1", "a1"));
    let Some(_agent) = Closed::new(agent.clone()) else { return };
    let _meta = Closed::new(folder.file(&Lines::agent("s1", "b2")).with_extension("meta.json"));
    let _main = Closed::new(folder.file(&other));
    let _far = Closed::new(folder.file(&far).parent().unwrap().to_owned());
    let past = folder.past();
    let told = past.list(&Filter::default(), &Prices::default()).unwrap();
    assert_eq!(told.answer.len(), 1);
    assert_eq!((told.answer[0].session.as_str(), told.answer[0].agents, told.answer[0].unread_files), ("s1", 2, 2));
    assert_eq!(
        told.remarks,
        [
            "the folder of a project could not be read: the system does not allow it",
            "the file of the agent a1 of the session s1 could not be read: the system does not allow it",
            "the name of the agent b2 of the session s1 could not be read: the system does not allow it",
            "the file of the session s2 could not be read: the system does not allow it",
        ]
    );
    assert_eq!(past.show("s2", &Prices::default()).unwrap_err(), Trouble::Unread("s2".into()));

    let _agents = Closed::new(agent.parent().unwrap().to_owned());
    let told = folder.past().show("s1", &Prices::default()).unwrap();
    assert_eq!((told.answer.summary.agents, told.answer.summary.unread_files), (0, 1));
    assert_eq!(told.remarks, ["the folder of the subagents of the session s1 could not be read"]);
}

#[test]
fn a_session_in_which_nobody_worked_is_in_no_answer() {
    let mut empty = Lines::main("s1");
    empty.person(0);
    let folder = Folder::with(&[&empty, &Lines::main("s2")]);
    // These are not sessions, whatever they are.
    for other in ["memory/notes.md", "s3/tool-results/SECRET.txt", "SECRET notes.jsonl"] {
        let path = folder.file(&empty).with_file_name(other);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "SECRET").unwrap();
    }
    let past = folder.past();
    let told = past.list(&Filter::default(), &Prices::default()).unwrap();
    assert_eq!((told.answer.len(), told.remarks.len()), (0, 0));
    for id in ["s1", "s2"] {
        assert_eq!(past.show(id, &Prices::default()).unwrap_err(), Trouble::Nothing(id.into()));
    }
    assert_eq!(past.show("s3", &Prices::default()).unwrap_err(), Trouble::NoSession("s3".into()));
}

#[test]
fn a_session_of_which_only_the_subagents_are_left_counts_too() {
    let mut agent = Lines::agent("s1", "a1");
    agent.errand(0).answer(4_000);
    let mut silent = Lines::agent("s1", "b2");
    silent.errand(1_000);
    let show = Folder::with(&[&agent, &silent]).show("s1");
    let summary = &show.summary;
    assert_eq!(
        (summary.project.as_deref(), summary.agents, summary.rounds, summary.working_ms),
        (Some("shop"), 2, 0, 4_000)
    );
    let main = &show.by_agent[0];
    assert_eq!(
        (main.agent.as_str(), main.kind.as_deref(), main.started, main.stretches),
        ("main", Some("main"), None, 0)
    );
    assert_eq!((show.by_agent[2].agent.as_str(), show.by_agent[2].started), ("b2", None));
}

#[test]
fn a_session_is_said_with_the_beginning_of_its_id() {
    let sessions: Vec<Lines> = ["5f3", "5f3c-a", "5f3c-b", "7a"].map(Lines::main).into();
    let past = Folder::with(&sessions.iter().collect::<Vec<_>>()).past();
    assert_eq!(past.find("7"), Ok("7a".into()));
    assert_eq!(past.find("5f3c-a"), Ok("5f3c-a".into()));
    // A whole id is that session, also if others go on after it.
    assert_eq!(past.find("5f3"), Ok("5f3".into()));
    let several = Trouble::Several { said: "5f3c".into(), ids: vec!["5f3c-a".into(), "5f3c-b".into()] };
    assert_eq!(past.find("5f3c"), Err(several.clone()));
    assert_eq!(several.to_string(), "2 sessions have an id that begins with 5f3c: 5f3c-a, 5f3c-b");
    assert_eq!(past.find("9"), Err(Trouble::NoSession("9".into())));
    for path in ["", "/home/SECRET/5f3.jsonl", "SECRET text"] {
        let trouble = past.find(path).unwrap_err();
        assert_eq!(trouble, Trouble::NotAnId);
        assert!(!trouble.to_string().contains(SECRET));
    }
}

#[test]
fn of_a_session_in_two_folders_the_one_written_last_is_meant() {
    let mut one = Lines::main("s1");
    one.person(0).answer(1_000);
    let mut other = Lines::main("s1").working_in("/home/SECRET-ana/web");
    other.person(0).answer(2_000);
    let folder = Folder::with(&[&one, &other]);
    let old = std::time::SystemTime::now() - std::time::Duration::from_secs(1_000);
    for (late, early, project) in [(&one, &other, "shop"), (&other, &one, "web")] {
        let open = |lines: &Lines| std::fs::File::options().write(true).open(folder.file(lines)).unwrap();
        open(early).set_modified(old).unwrap();
        open(late).set_modified(std::time::SystemTime::now()).unwrap();
        let past = folder.past();
        assert_eq!(past.find("s"), Ok("s1".into()));
        let told = past.show("s1", &Prices::default()).unwrap();
        assert_eq!(told.answer.summary.project.as_deref(), Some(project));
        assert_eq!(told.remarks, ["the session s1 is in 2 folders, and this is the one written last"]);
    }
    let told = folder.past().list(&Filter::default(), &Prices::default()).unwrap();
    assert_eq!((told.answer.len(), told.remarks), (2, vec!["the session s1 is in 2 folders".to_owned()]));
}

#[test]
fn the_project_is_the_place_that_gives_its_name_to_the_folder() {
    let in_place = |cwd: &str| json!({"promptSource": "typed", "cwd": cwd});
    let mut main = Lines::main("s1");
    main.user(0, "SECRET".into(), in_place("/tmp/SECRET/before")).answer(1_000);
    assert_eq!(Folder::with(&[&main]).show("s1").summary.project.as_deref(), Some("shop"));

    // None of them fits, so it is the first one of the main agent, and not that of an agent that began before.
    let mut main = Lines::main("s1").working_in("/SECRET/gone");
    main.user(10, "SECRET".into(), in_place("/tmp/SECRET/first"));
    main.answer(1_000).change_last(&json!({"cwd": "/tmp/SECRET/second"}));
    let mut agent = Lines::agent("s1", "a1").working_in("/SECRET/gone");
    agent.errand(0).change_last(&json!({"cwd": "/tmp/third"})).answer(5).change_last(&json!({"cwd": null}));
    assert_eq!(Folder::with(&[&main, &agent]).show("s1").summary.project.as_deref(), Some("first"));
    assert_eq!(Folder::with(&[&agent]).show("s1").summary.project.as_deref(), Some("third"));

    let mut main = Lines::main("s1");
    main.person(0).change_last(&json!({"cwd": 5})).answer(1_000).change_last(&json!({"cwd": "/"}));
    assert_eq!(Folder::with(&[&main]).show("s1").summary.project, None);
}

#[test]
fn a_folder_that_is_not_there_is_said_without_its_name() {
    let folder = Folder::new();
    let gone = Past::open(&folder.path().join(SECRET)).unwrap_err();
    assert_eq!(gone, Trouble::Folder("it is not there"));
    let file = folder.path().join("SECRET.jsonl");
    std::fs::write(&file, "").unwrap();
    assert_eq!(Past::open(&file).unwrap_err(), Trouble::Folder("it is not a folder"));
    assert!(!gone.to_string().contains(SECRET));
}
