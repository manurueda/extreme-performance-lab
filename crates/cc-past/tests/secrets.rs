//! Another secret in every place where somebody says something, and every answer of the program. None of them gets out.

mod common;

use common::{Folder, Lines, OPUS, TOKENS, meta, meta_below};
use serde_json::{Value, json};
use std::cell::Cell;
use std::path::Path;
use std::process::Command;

const SESSION: &str = "5f3c0a1e-0000-4000-8000-0000000000e1";
const OTHER: &str = "77aa0b2f-0000-4000-8000-0000000000e2";

/// Gives another secret each time. What they have in common is what the test looks for.
#[derive(Default)]
struct Secrets(Cell<usize>);

impl Secrets {
    fn next(&self) -> String {
        self.0.set(self.0.get() + 1);
        format!("quiet-horse-{}-battery", self.0.get())
    }
}

/// An answer with these blocks.
fn answers(lines: &mut Lines, ms: i64, id: &str, blocks: Value) {
    lines.request(ms, id, OPUS, TOKENS);
    let usage = json!({"input_tokens": 10, "output_tokens": 200});
    let message = json!({"id": id, "role": "assistant", "model": OPUS, "content": blocks, "usage": usage});
    lines.change_last(&json!({"message": message}));
}

/// What the main agent of a session has in its file: all that the format knows, and a secret in each thing.
fn main_file(secret: &Secrets, place: &str) -> Lines {
    let next = || secret.next();
    let mut main = Lines::main(SESSION).working_in(place);
    main.raw(json!({"type": "summary", "summary": next(), "leafUuid": next()}).to_string());
    main.raw(json!({"type": "custom-title", "customTitle": next(), "sessionId": SESSION}).to_string());
    main.raw(json!({"type": "ai-title", "aiTitle": next()}).to_string());
    main.raw(json!({"type": "last-prompt", "lastPrompt": next()}).to_string());
    main.raw(json!({"type": "file-history-snapshot", "snapshot": {"files": {next(): next()}}}).to_string());
    main.raw(json!({"type": "queue-operation", "operation": "enqueue", "content": next()}).to_string());
    main.raw(json!({"type": "attachment", "attachment": {"filename": next(), "content": next()}}).to_string());
    main.raw(json!({"type": "nobody-knows-it", next(): next()}).to_string());

    main.user(0, next().into(), json!({"promptSource": "typed", "gitBranch": next(), "slug": next()}));
    let blocks = json!([
        {"type": "thinking", "thinking": next(), "signature": next()},
        {"type": "text", "text": next()},
        {"type": "tool_use", "id": "toolu_1", "name": "Bash", "input": {"command": next(), "description": next()}},
        {"type": "tool_use", "id": "toolu_2", "name": "Read", "input": {"file_path": format!("/home/{}/{}", next(), next())}},
        {"type": "tool_use", "id": "toolu_3", "name": "mcp__shop__find", "input": {next(): next()}},
        {"type": "tool_use", "id": "toolu_a", "name": "Agent", "input": {"prompt": next(), "description": next()}},
        {"type": next(), "text": next()},
    ]);
    answers(&mut main, 5_000, "msg_1", blocks);
    let results = json!([
        {"type": "tool_result", "tool_use_id": "toolu_1", "content": next(), "is_error": true},
        {"type": "tool_result", "tool_use_id": "toolu_2", "content": [{"type": "text", "text": next()}]},
    ]);
    let whole = json!({"stdout": next(), "stderr": next(), "file": {"filePath": next(), "content": next()}});
    main.user(8_000, results, json!({"toolUseResult": whole, "sourceToolAssistantUUID": next()}));
    main.raw(format!(r#"{{"type":"user","message":{{"content":"{}"#, next()));
    main.raw(next());
    main.raw(json!({"type": "user", "timestamp": next(), "message": {"content": next()}}).to_string());
    main.result(50_000, "toolu_a");
    main.request(51_000, "msg_2", "<synthetic>", [0; 5]);
    main.change_last(&json!({"isApiErrorMessage": true, "error": next(), "requestId": next()}));

    let list = json!([{"type": "image", "source": {"data": next()}}, {"type": "text", "text": next()}]);
    main.user(60_000, list, json!({"promptSource": "queued"}));
    main.user(60_500, format!("<command-name>{}</command-name>", next()).into(), json!({}));
    main.user(60_600, format!("<local-command-stdout>{}", next()).into(), json!({}));
    main.user(60_700, next().into(), json!({"isMeta": true}));
    main.raw(json!({"type": "system", "subtype": "compact_boundary", "content": next()}).to_string());
    main.user(60_800, next().into(), json!({"isCompactSummary": true}));
    answers(&mut main, 62_000, "msg_3", json!([{"type": "text", "text": next()}]));
    main.user(63_000, json!([{"type": "text", "text": format!("[Request interrupted {}", next())}]), json!({}));
    let notice = json!({"promptSource": "system", "origin": {"kind": "task-notification", "from": next()}});
    main.user(70_000, format!("<task-notification>{}", next()).into(), notice);
    answers(&mut main, 71_000, "msg_4", next().into());
    main.user(80_000, next().into(), json!({"isMeta": true, "origin": {"kind": "peer", "name": next()}}));
    answers(&mut main, 81_000, "msg_5", json!([{"type": "text", "text": next()}]));
    // Somebody is still writing this one.
    main.cut(format!(r#"{{"type":"assistant","message":{{"content":[{{"text":"{}"#, next()));
    main
}

/// A whole folder of sessions like that one.
fn write(folder: &Folder, secret: &Secrets) {
    let next = || secret.next();
    let place = format!("/home/{}/{}/shop", next(), next());
    let main = main_file(secret, &place);
    folder.write(&main);
    let agent = |id: &str| {
        let mut lines = Lines::agent(SESSION, id).working_in(&place);
        lines.user(6_000, next().into(), json!({}));
        answers(&mut lines, 20_000, &format!("msg_{id}"), json!([{"type": "text", "text": next()}]));
        lines.user(30_000, next().into(), json!({"isMeta": true})).raw(next());
        answers(&mut lines, 40_000, &format!("msg_{id}_2"), json!([{"type": "text", "text": next()}]));
        lines
    };
    let mut says = meta("general-purpose", "Mend the cart", "toolu_a");
    says["prompt"] = next().into();
    says["worktreePath"] = format!("/home/{}", next()).into();
    folder.agent(&agent("a1"), &says);
    folder.agent(&agent("b2"), &meta_below("shop-reviewer", "Weigh the parcels", "toolu_z", "a1"));
    // One is not JSON, and another one has other things where its names should be.
    let broken = agent("c3");
    folder.write(&broken);
    folder.meta(&broken, &format!("{{\"description\": \"{}\"", next()));
    folder.agent(
        &agent("d4"),
        &json!({"agentType": {next(): 1}, "description": [next()], "parentAgentId": next() + "/x"}),
    );

    let project = folder.file(&main).parent().unwrap().to_owned();
    std::fs::write(project.join(format!("{} notes.jsonl", next())), next()).unwrap();
    std::fs::create_dir_all(project.join(SESSION).join("tool-results")).unwrap();
    std::fs::write(project.join(SESSION).join("tool-results").join(next() + ".txt"), next()).unwrap();
    // A session with nothing but a question.
    let mut silent = Lines::main(OTHER).working_in(&place);
    silent.user(0, next().into(), json!({"promptSource": "sdk"}));
    folder.write(&silent);
}

/// All that the program says, on both sides, and how it ends.
fn run(home: &Path, arguments: &[&str]) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_cc-past"))
        .args(arguments)
        .env_clear()
        .env("TZ", "UTC")
        .env("HOME", home)
        .output()
        .unwrap();
    (output.status.code(), String::from_utf8([output.stdout, output.stderr].concat()).unwrap())
}

/// None of the secrets is in there. Those of the writer of the tests are others.
#[track_caller]
fn keeps(what: &str, says: &str) {
    for secret in ["quiet-horse", "SECRET"] {
        let at = says.find(secret).map(|at| says[at..].chars().take(40).collect::<String>());
        assert_eq!(at, None, "{what} says a secret: {says}");
    }
}

#[test]
fn nothing_that_was_said_gets_out_of_any_command() {
    let secret = Secrets::default();
    let folder = Folder::new();
    write(&folder, &secret);
    assert!(secret.0.get() > 80);
    let top = tempfile::tempdir().unwrap();
    let at = |name: &str| top.path().join(name).display().to_string();
    let from = folder.path().display().to_string();
    std::fs::write(at("prices.toml"), common::PRICES).unwrap();

    let mut answers = Vec::new();
    for names in [&[][..], &["--no-names"]] {
        for json in [&[][..], &["--json"]] {
            for command in [
                &["list"][..],
                &["show", "5f3c"],
                &["cost", "--by", "day"],
                &["cost", "--by", "project"],
                &["cost", "--by", "model"],
                &["cost", "--by", "agent"],
                &["compare", "5f3c", SESSION],
            ] {
                for prices in [&[][..], &["--prices", &at("prices.toml")]] {
                    let all = [command, &["--from", &from], json, names, prices].concat();
                    let (code, says) = run(top.path(), &all);
                    assert_eq!(code, Some(0), "{all:?}: {says}");
                    keeps(&format!("{command:?}"), &says);
                    answers.push((names.is_empty(), says));
                }
            }
        }
        let file = at("page.html");
        let page = [&["page", "5f3c", "--out", &file, "--from", &from][..], names].concat();
        let (code, says) = run(top.path(), &page);
        assert_eq!(code, Some(0), "{says}");
        let html = std::fs::read_to_string(&file).unwrap();
        keeps("page", &says);
        keeps("the page", &html);
        answers.extend([(names.is_empty(), says), (names.is_empty(), html)]);
    }

    // They were there to be found: what is around them is in the answers.
    let whole: String = answers.iter().filter(|(named, _)| *named).map(|(_, says)| says.as_str()).collect();
    for part in ["shop", "Mend the cart", "Weigh the parcels", "shop-reviewer", "mcp__shop__find", "\"broken_lines\":7"]
    {
        assert!(whole.contains(part), "{part} is not in the answers");
    }
    assert!(whole.contains("the name of the agent c3 of the session"), "{whole}");
    // And with numbers there is no name at all. What Claude Code brings itself is of nobody.
    for (_, says) in answers.iter().filter(|(named, _)| !named) {
        for name in ["shop", "Mend the", "Weigh the"] {
            assert!(!says.contains(name), "{name} is in {says}");
        }
    }
    let numbers: String = answers.iter().filter(|(named, _)| !named).map(|(_, says)| says.as_str()).collect();
    for part in ["project 1", "agent 1", "agent 2", "type 1", "mcp tool 1", "general-purpose", "Bash"] {
        assert!(numbers.contains(part), "{part} is not in the answers");
    }
}

#[test]
fn no_error_says_a_secret_or_a_path() {
    let secret = Secrets::default();
    let folder = Folder::new();
    write(&folder, &secret);
    let top = tempfile::tempdir().unwrap();
    let hidden = top.path().join(secret.next());
    std::fs::create_dir_all(hidden.join("lab")).unwrap();
    std::fs::write(hidden.join("lab/lab.toml"), format!("{} = \"{}\"\n", secret.next(), secret.next())).unwrap();
    std::fs::create_dir_all(hidden.join("prices")).unwrap();
    std::fs::write(hidden.join("prices/prices.toml"), format!("[m]\ninput = \"{}\"\n", secret.next())).unwrap();
    std::fs::write(hidden.join("file"), secret.next()).unwrap();
    let at = |name: &str| hidden.join(name).display().to_string();
    let from = folder.path().display().to_string();
    // A session where a table of prices should be.
    let project = std::fs::read_dir(folder.path()).unwrap().next().unwrap().unwrap().path();
    let session = project.join(format!("{SESSION}.jsonl")).display().to_string();
    let inside = folder.path().join(secret.next()).display().to_string();

    for wrong in [
        &["list", "--from", &at("gone")][..],
        &["list", "--from", &at("file")],
        &["list"],
        &["list", "--from", &from, "--prices", &session],
        &["list", "--from", &from, "--prices", &at("gone")],
        &["list", "--from", &from, "--prices", &at("lab")],
        &["cost", "--from", &from, "--lab", &at("lab")],
        &["cost", "--from", &from, "--lab", &at("prices")],
        &["show", &session, "--from", &from],
        &["show", OTHER, "--from", &from],
        &["show", "7", &at("gone"), "--from", &from],
        &["compare", "5f3c", &at("gone"), "--from", &from],
        &["list", "--from", &from, "--since", &at("gone")],
        &["list", "--from", &from, "--limit", &at("gone")],
        &["cost", "--from", &from, "--by", &at("gone")],
        &[&at("gone")],
        &["show", &format!("--zzz{}", at("gone")), SESSION, "--from", &from],
        &["page", "5f3c", "--from", &from, "--out", &at("lab")],
        &["page", "5f3c", "--from", &from, "--out", &at("file/page.html")],
        &["page", "5f3c", "--from", &from, "--out", &inside],
    ] {
        let (code, says) = run(&hidden, wrong);
        assert_eq!(code, Some(2), "{wrong:?}: {says}");
        keeps(&format!("{wrong:?}"), &says);
        for path in [&from, &hidden.display().to_string(), "/home", "/tmp"] {
            assert!(!says.contains(path), "{wrong:?} says a path: {says}");
        }
    }
}
