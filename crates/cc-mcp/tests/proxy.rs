//! That what is shared is shared, and nothing else.

mod common;

use cc_mcp::client::{Client, Options, Problem};
use cc_mcp::process::Start;
use cc_mcp::protocol::Era;
use cc_mcp::proxy;
use common::{LIMIT, Lab, Raw, tool, until};
use serde_json::{Value, json};
use std::time::Duration;

fn only(era: Era) -> Options {
    Options { era: Some(era), ..Options::default() }
}

async fn say(client: &Client, name: &str, arguments: Value) -> Value {
    let answer = client.call(&tool(name), &arguments, LIMIT).await.unwrap();
    assert!(!answer.is_error, "{answer:?}");
    answer.structured.unwrap()
}

const ERAS: [Era; 2] = [Era::Modern, Era::Legacy];

#[tokio::test]
async fn the_same_identity_shares_and_another_does_not() {
    let mut lab = Lab::new(&[("docs", &[], "env = ['DOCS_TOKEN']")]);
    lab.daemon().await;
    for era in ERAS {
        let connect = async |env: &[(&str, &str)], folder: Option<&str>| {
            let start = Start { folder: folder.map(Into::into), ..lab.shim("docs", env) };
            Client::start(&start, &only(era)).await.unwrap()
        };
        let ada = connect(&[("DOCS_TOKEN", "ada")], None).await;
        let same = connect(&[("DOCS_TOKEN", "ada"), ("OTHER_SECRET", "x")], None).await;
        let bob = connect(&[("DOCS_TOKEN", "bob")], None).await;
        let nobody = connect(&[], None).await;
        let elsewhere = connect(&[("DOCS_TOKEN", "ada")], Some("/")).await;

        let who = say(&ada, "whoami", json!({})).await;
        assert_eq!(who["variables"]["DOCS_TOKEN"], "ada");
        assert_eq!(say(&same, "whoami", json!({})).await, who, "{era:?}");
        assert_eq!(who["variables"].get("OTHER_SECRET"), None);
        let bobs = say(&bob, "whoami", json!({})).await;
        assert_eq!(bobs["variables"]["DOCS_TOKEN"], "bob");
        assert_eq!(say(&nobody, "whoami", json!({})).await["variables"].get("DOCS_TOKEN"), None);
        let there = say(&elsewhere, "whoami", json!({})).await;
        assert_eq!(there["folder"], "/");
        let processes = [&who, &bobs, &there].map(|one| one["process"].as_u64().unwrap());
        assert!(processes[0] != processes[1] && processes[1] != processes[2] && processes[0] != processes[2]);

        // The state of one is not the state of the other.
        assert_eq!(say(&ada, "count", json!({})).await["count"], 1);
        assert_eq!(say(&same, "count", json!({})).await["count"], 2);
        assert_eq!(say(&bob, "count", json!({})).await["count"], 1);
    }
    let status = lab.status().await;
    assert_eq!(status.servers.len(), 8, "{status:?}");
    let text = serde_json::to_string(&status).unwrap();
    assert!(!text.contains("ada") && !text.contains("bob"), "{text}");
}

#[tokio::test]
async fn many_sessions_at_once_get_their_own_answers() {
    let mut lab = Lab::new(&[("docs", &[], "")]);
    lab.daemon().await;
    for era in ERAS {
        let sessions = (0..12).map(|session| {
            let shim = lab.shim("docs", &[]);
            async move {
                let client = Client::start(&shim, &only(era)).await.unwrap();
                let calls = (0..40).map(|call| {
                    let (client, text) = (&client, format!("{session}-{call}"));
                    async move { assert_eq!(say(client, "echo", json!({"text": text})).await["text"], text) }
                });
                futures_util::future::join_all(calls).await;
                client.close().await
            }
        });
        futures_util::future::join_all(sessions).await;
    }
    let status = lab.status().await;
    assert_eq!(status.servers.iter().map(|one| one.starts).collect::<Vec<_>>(), [1, 1]);
    assert!(status.servers.iter().all(|one| one.waiting == 0 && one.for_nobody == 0), "{status:?}");
    let socket = lab.socket();
    until("everybody has gone", || proxy::status(&socket).unwrap().sessions == 0).await;
}

#[tokio::test]
async fn progress_goes_to_whoever_asked_with_their_own_name() {
    let mut lab = Lab::new(&[("docs", &[], "")]);
    lab.daemon().await;
    let mut both = [Raw::new(&lab.shim("docs", &[])), Raw::new(&lab.shim("docs", &[]))];
    for one in &mut both {
        assert_eq!(one.begin(json!({})).await["result"]["serverInfo"]["name"], "test-server");
    }
    // The same names on purpose, and different things.
    for (n, one) in both.iter().enumerate() {
        let params = json!({"name": "steps", "arguments": {"n": n + 3}, "_meta": {"progressToken": "t", "mine": n}});
        one.send(json!({"jsonrpc": "2.0", "id": "x", "method": "tools/call", "params": params})).await;
    }
    for (n, one) in both.iter_mut().enumerate() {
        let (answer, before) = one.answer().await;
        assert_eq!((&answer["id"], &answer["result"]["structuredContent"]["steps"]), (&json!("x"), &json!(n + 3)));
        let steps: Vec<_> =
            before.iter().map(|one| (&one["params"]["progressToken"], one["params"]["progress"].as_u64())).collect();
        let expected: Vec<_> = (1..=n as u64 + 3).map(|step| (json!("t"), Some(step))).collect();
        assert_eq!(steps, expected.iter().map(|(token, step)| (token, *step)).collect::<Vec<_>>());
    }
}

#[tokio::test]
async fn whoever_goes_takes_only_what_is_theirs() {
    for era in ERAS {
        let home = tempfile::tempdir().unwrap();
        let file = home.path().join("log");
        let mut lab = Lab::new(&[("docs", &["--writes-to", file.to_str().unwrap()], "")]);
        lab.daemon().await;
        let mut goes = Raw::new(&lab.shim("docs", &[]));
        let stays = Client::start(&lab.shim("docs", &[]), &only(era)).await.unwrap();
        match era {
            Era::Modern => goes.modern(1, "tools/call", json!({"name": "sleep", "arguments": {"ms": 1500}})).await,
            Era::Legacy => {
                goes.begin(json!({})).await;
                goes.call(1, "sleep", json!({"ms": 1500})).await;
            }
        }
        until("it has begun", || std::fs::read_to_string(&file).unwrap_or_default().contains("sleep begins")).await;
        drop(goes);
        // This one ends after the other one would have.
        say(&stays, "sleep", json!({"ms": 2000})).await;
        let log = std::fs::read_to_string(&file).unwrap();
        assert_eq!(log.matches("sleep ends").count(), 1, "{era:?}: {log}");
        assert_eq!(log.matches("started").count(), 1, "{era:?}: {log}");
    }
}

#[tokio::test]
async fn a_server_that_dies_comes_back() {
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("log");
    let mut lab = Lab::new(&[("docs", &["--writes-to", file.to_str().unwrap()], "")]);
    lab.daemon().await;
    for (n, era) in ERAS.into_iter().enumerate() {
        let one = Client::start(&lab.shim("docs", &[]), &only(era)).await.unwrap();
        let other = Client::start(&lab.shim("docs", &[]), &only(era)).await.unwrap();
        let (sleep, die, nothing) = (tool("sleep"), tool("die"), json!({}));
        let minute = json!({"ms": 60_000});
        let begun = || std::fs::read_to_string(&file).unwrap_or_default().matches("sleep begins").count() > n;
        let dies = async {
            until("it has begun", begun).await;
            other.call(&die, &nothing, LIMIT).await
        };
        let (waited, asked) = tokio::join!(one.call(&sleep, &minute, LIMIT), dies);
        for lost in [waited, asked] {
            let Err(Problem::Refused(failure)) = lost else { panic!("{lost:?}") };
            assert_eq!(failure.code, -31001);
            assert_eq!(failure.data, Some(json!({"outcome": "unknown"})));
        }
        // Nobody had to begin again.
        assert_eq!(say(&one, "echo", json!({"text": "a"})).await["text"], "a");
        assert_eq!(other.tools().await.unwrap().tools.len(), 13);
    }
    let status = lab.status().await;
    assert_eq!(status.servers.iter().map(|one| one.starts).collect::<Vec<_>>(), [2, 2]);

    // One that always dies is not started for ever.
    let client = Client::start(&lab.shim("docs", &[]), &only(Era::Legacy)).await.unwrap();
    let mut codes = Vec::new();
    for _ in 0..5 {
        let Err(Problem::Refused(failure)) = client.call(&tool("die"), &json!({}), LIMIT).await else { panic!() };
        codes.push(failure.code);
    }
    assert_eq!(codes[0], -31001);
    assert_eq!(codes[4], -31002);
}

#[tokio::test]
async fn only_what_somebody_says_is_kept() {
    let more = "env = ['WHO']\ncache = { count = 60, fails = 60 }";
    let mut lab = Lab::new(&[("docs", &[], more)]);
    lab.daemon().await;
    for era in ERAS {
        let ada = Client::start(&lab.shim("docs", &[("WHO", "ada")]), &only(era)).await.unwrap();
        let same = Client::start(&lab.shim("docs", &[("WHO", "ada")]), &only(era)).await.unwrap();
        let bob = Client::start(&lab.shim("docs", &[("WHO", "bob")]), &only(era)).await.unwrap();
        let count =
            async |client: &Client, arguments: Value| say(client, "count", arguments).await["count"].as_u64().unwrap();
        assert_eq!(count(&ada, json!({"a": 1, "b": 2})).await, 1);
        assert_eq!(count(&same, json!({"b": 2, "a": 1})).await, 1);
        assert_eq!(count(&ada, json!({"a": 2})).await, 2);
        assert_eq!(count(&bob, json!({"a": 2})).await, 1);
        assert_eq!(count(&ada, json!({"a": 2})).await, 2);
        // A failure is not an answer.
        for _ in 0..2 {
            assert!(ada.call(&tool("fails"), &json!({"how": "tool"}), LIMIT).await.unwrap().is_error);
        }
        // Its tools are others now, and perhaps its answers too.
        if era == Era::Legacy {
            say(&same, "change", json!({})).await;
            assert_eq!(count(&ada, json!({"a": 2})).await, 3);
        }
    }
    let kept: u64 = lab.status().await.servers.iter().map(|one| one.cached).sum();
    assert_eq!(kept, 4);
}

#[tokio::test]
async fn what_a_server_asks_goes_to_the_right_client_or_to_nobody() {
    let mut lab = Lab::new(&[("shared", &[], ""), ("mine", &[], "private = true")]);
    lab.daemon().await;
    // One that is shared cannot know whom to ask, so nobody is asked, although this client could answer.
    let mut raw = Raw::new(&lab.shim("shared", &[]));
    raw.begin(json!({"roots": {}})).await;
    raw.call(1, "ask", json!({})).await;
    let (answer, before) = raw.answer().await;
    assert_eq!((before, &answer["result"]["isError"]), (vec![], &json!(true)));

    let mut both = [Raw::new(&lab.shim("mine", &[])), Raw::new(&lab.shim("mine", &[]))];
    for one in &mut both {
        one.begin(json!({"roots": {}})).await;
        one.call(1, "ask", json!({})).await;
    }
    for (n, one) in both.iter_mut().enumerate() {
        let asked = one.next().await;
        assert_eq!(asked["method"], "roots/list");
        let roots = json!({"roots": [{"uri": format!("file:///{n}")}]});
        one.send(json!({"jsonrpc": "2.0", "id": asked["id"], "result": roots})).await;
        let (answer, _) = one.answer().await;
        assert_eq!(answer["result"]["structuredContent"]["roots"], roots);
    }
    // In the new age a question is an answer, so it always goes back to whoever asked.
    let modern = Raw::new(&lab.shim("shared", &[]));
    let mut modern = modern;
    modern.modern(7, "tools/call", json!({"name": "ask", "arguments": {}})).await;
    let (answer, _) = modern.answer().await;
    assert_eq!((&answer["id"], &answer["result"]["resultType"]), (&json!(7), &json!("input_required")));

    drop(both);
    let socket = lab.socket();
    until("the private ones end with their session", || {
        proxy::status(&socket).unwrap().servers.iter().all(|one| !one.private)
    })
    .await;
}

#[tokio::test]
async fn changes_are_for_all_and_the_log_is_for_nobody() {
    let mut lab = Lab::new(&[("docs", &[], "")]);
    lab.daemon().await;
    let mut both = [Raw::new(&lab.shim("docs", &[])), Raw::new(&lab.shim("docs", &[]))];
    for one in &mut both {
        one.begin(json!({})).await;
        // So that it is there for sure before the other one does anything.
        one.call(1, "echo", json!({"text": "here"})).await;
        one.answer().await;
    }
    both[0].call(2, "log", json!({})).await;
    let (_, before) = both[0].answer().await;
    assert!(before.is_empty(), "nobody knows whose it is: {before:?}");
    both[0].call(3, "change", json!({})).await;
    for one in &mut both {
        assert_eq!(one.next().await["method"], "notifications/tools/list_changed");
    }
    both[0].answer().await;
    let [mut alone, gone] = both;
    drop(gone);
    let socket = lab.socket();
    until("there is only one", || proxy::status(&socket).unwrap().sessions == 1).await;
    alone.call(4, "log", json!({})).await;
    let (_, before) = alone.answer().await;
    assert_eq!(before[0]["method"], "notifications/message");

    // In the new age only who has asked for it hears it, with their own name for it.
    let mut listens = Raw::new(&lab.shim("docs", &[]));
    listens.modern("mine", "subscriptions/listen", json!({"notifications": {"toolsListChanged": true}})).await;
    let name = |one: &Value| one["params"]["_meta"]["io.modelcontextprotocol/subscriptionId"].clone();
    let first = listens.next().await;
    assert_eq!((&first["method"], name(&first)), (&json!("notifications/subscriptions/acknowledged"), json!("mine")));
    let mut other = Raw::new(&lab.shim("docs", &[]));
    other.modern(1, "tools/call", json!({"name": "change", "arguments": {}})).await;
    let (answer, before) = other.answer().await;
    assert!(before.is_empty() && answer.get("error").is_none(), "{answer}");
    let changed = listens.next().await;
    assert_eq!((&changed["method"], name(&changed)), (&json!("notifications/tools/list_changed"), json!("mine")));
}

#[tokio::test]
async fn servers_of_the_old_age_work_with_clients_that_ask_first() {
    let mut lab = Lab::new(&[("shy", &["--era", "legacy", "--shy"], ""), ("old", &["--era", "legacy"], "")]);
    lab.daemon().await;
    for name in ["shy", "old"] {
        for _ in 0..2 {
            let client = Client::start(&lab.shim(name, &[]), &Options::default()).await.unwrap();
            assert_eq!(client.hello.era, Era::Legacy, "{name}");
            assert_eq!(say(&client, "echo", json!({"text": name})).await["text"], name);
            client.close().await;
        }
    }
    // What it says to the first question is remembered, so it is only started once for that.
    let status = lab.status().await;
    assert!(status.servers.iter().all(|one| one.starts == 1), "{status:?}");
}

#[tokio::test]
async fn a_shim_starts_a_daemon_and_survives_it() {
    let lab = Lab::new(&[("docs", &[], "")]);
    let args = lab.args(&["shim", "docs"]);
    let shim = common::start(&args.iter().map(String::as_str).collect::<Vec<_>>(), &[]);
    // Several at once, and there is only one daemon.
    let options = only(Era::Legacy);
    let many = futures_util::future::join_all((0..6).map(|_| Client::start(&shim, &options))).await;
    let mut processes = Vec::new();
    for one in &many {
        processes.push(say(one.as_ref().unwrap(), "whoami", json!({})).await["process"].clone());
    }
    processes.dedup();
    assert_eq!(processes.len(), 1);

    let client = many[0].as_ref().unwrap();
    let before = lab.status().await.process;
    let (sleep, minute) = (tool("sleep"), json!({"ms": 60_000}));
    let kill = async {
        let socket = lab.socket();
        until("it waits", || proxy::status(&socket).unwrap().servers.iter().any(|one| one.waiting == 1)).await;
        let pid = rustix::process::Pid::from_raw(i32::try_from(before).unwrap()).unwrap();
        rustix::process::kill_process(pid, rustix::process::Signal::KILL).unwrap();
    };
    let (lost, ()) = tokio::join!(client.call(&sleep, &minute, LIMIT), kill);
    assert!(matches!(&lost, Err(Problem::Refused(failure)) if failure.code == -31001), "{lost:?}");
    // The same conversation, with another daemon and another server.
    assert_eq!(say(client, "echo", json!({"text": "again"})).await["text"], "again");
    assert_ne!(lab.status().await.process, before);
    assert_eq!(say(many[1].as_ref().unwrap(), "echo", json!({"text": "me too"})).await["text"], "me too");
}

#[tokio::test]
async fn a_daemon_that_is_about_to_end_is_not_the_last_one() {
    let lab = Lab::new(&[("docs", &[], "")]);
    let socket = lab.socket();
    let mut private = std::fs::DirBuilder::new();
    std::os::unix::fs::DirBuilderExt::mode(&mut private, 0o700);
    private.create(socket.parent().unwrap()).unwrap();
    // It lets somebody in and hangs up, as one does that ends at that moment. Its socket stays there.
    let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    let last = std::thread::spawn(move || drop(listener.accept().unwrap()));
    let args = lab.args(&["shim", "docs"]);
    let shim = common::start(&args.iter().map(String::as_str).collect::<Vec<_>>(), &[]);
    let client = Client::start(&shim, &only(Era::Modern)).await.unwrap();
    last.join().unwrap();
    assert_eq!(say(&client, "echo", json!({"text": "here"})).await["text"], "here");
    assert_eq!(lab.status().await.sessions, 1);
}

#[tokio::test]
async fn without_a_daemon_the_shim_is_the_server() {
    let lab = Lab::new(&[("docs", &[], "env = ['WHO']")]);
    let client =
        Client::start(&lab.shim("docs", &[("WHO", "ada"), ("OTHER", "x")]), &Options::default()).await.unwrap();
    let who = say(&client, "whoami", json!({})).await;
    assert_eq!((&who["variables"]["WHO"], who["variables"].get("OTHER")), (&json!("ada"), None));
    assert!(!lab.socket().exists());
    let nobody = Client::start(&lab.shim("nobody", &[]), &Options::default()).await.err().unwrap();
    assert!(nobody.to_string().contains("nobody has said"), "{nobody}");
}

#[tokio::test]
async fn it_ends_with_its_servers() {
    let mut lab = Lab::new(&[("docs", &[], "")]);
    lab.daemon().await;
    let client = Client::start(&lab.shim("docs", &[]), &only(Era::Modern)).await.unwrap();
    let process = say(&client, "whoami", json!({})).await["process"].as_i64().unwrap();
    let pid = rustix::process::Pid::from_raw(i32::try_from(process).unwrap()).unwrap();
    assert!(rustix::process::test_kill_process(pid).is_ok());
    // A second one has nothing to do.
    let second = std::process::Command::new(common::PROGRAM).args(lab.args(&["proxy", "run"])).output().unwrap();
    assert_eq!(second.status.code(), Some(2), "{second:?}");
    let socket = lab.socket();
    tokio::task::spawn_blocking(move || proxy::stop(&socket)).await.unwrap().unwrap();
    until("its server has gone", || rustix::process::test_kill_process(pid).is_err()).await;
    let after = client.call(&tool("echo"), &json!({}), Duration::from_secs(20)).await;
    assert!(after.is_err());
}

#[tokio::test]
async fn a_resource_is_told_to_whoever_wants_it() {
    let home = tempfile::tempdir().unwrap();
    let file = home.path().join("log");
    let mut lab = Lab::new(&[("docs", &["--writes-to", file.to_str().unwrap()], "")]);
    lab.daemon().await;
    let mut all = Vec::new();
    for _ in 0..3 {
        let mut one = Raw::new(&lab.shim("docs", &[]));
        one.begin(json!({})).await;
        all.push(one);
    }
    let about = async |one: &mut Raw, method: &str| {
        one.send(json!({"jsonrpc": "2.0", "id": 5, "method": method, "params": {"uri": "a:b"}})).await;
        assert_eq!(one.answer().await.0["result"], json!({}));
    };
    about(&mut all[0], "resources/subscribe").await;
    about(&mut all[1], "resources/subscribe").await;
    let log = || std::fs::read_to_string(&file).unwrap();
    assert_eq!(log(), "started\nwants a:b\n", "the server only has to hear it once");

    all[2].call(1, "touch", json!({"uri": "a:b"})).await;
    assert!(all[2].answer().await.1.is_empty());
    for one in &mut all[..2] {
        let told = one.next().await;
        assert_eq!(
            (&told["method"], &told["params"]["uri"]),
            (&json!("notifications/resources/updated"), &json!("a:b"))
        );
    }
    about(&mut all[0], "resources/unsubscribe").await;
    assert_eq!(log().lines().count(), 2, "one still wants it");

    // Another process has to hear it again, because it does not know.
    all[2].call(2, "die", json!({})).await;
    assert_eq!(all[2].answer().await.0["error"]["code"], -31001);
    until("the next one knows", || log() == "started\nwants a:b\nstarted\nwants a:b\n").await;
    // The last one that wants it goes without a word.
    drop(all.remove(1));
    until("nobody wants it", || log().ends_with("does not want a:b\n")).await;
}

/// A slow call does not stop the others, and one process that dies takes only what it had.
#[tokio::test]
async fn a_server_with_several_processes_uses_the_free_ones() {
    let mut lab = Lab::new(&[("docs", &[], "processes = 3"), ("alone", &[], "")]);
    lab.daemon().await;
    for era in ERAS {
        let client = Client::start(&lab.shim("docs", &[]), &only(era)).await.unwrap();
        let first = say(&client, "whoami", json!({})).await["process"].clone();
        let socket = lab.socket();
        let ours = || {
            let all = proxy::status(&socket).unwrap().servers;
            all.into_iter().find(|one| one.server == "docs" && one.era == era.name()).unwrap()
        };
        assert_eq!(ours().processes.len(), 1, "nobody has needed more");
        let slow = |ms: u64| say(&client, "sleep", json!({"ms": ms}));
        tokio::join!(slow(300), slow(300), slow(300), slow(300));
        until("all of them are there", || ours().processes.len() == 3).await;
        // One that has only just started is not asked before it answers.
        until("a free one answers", || ours().waiting == 0).await;

        let others = async {
            let mut seen = Value::Null;
            // The slow one is on its way first.
            until("the slow one is there", || ours().waiting == 1).await;
            let limit = std::time::Instant::now() + LIMIT;
            while seen == Value::Null || seen == first {
                assert!(std::time::Instant::now() < limit, "everything goes to the first one");
                seen = say(&client, "whoami", json!({})).await["process"].clone();
            }
            // It goes to a free one, which ends, and the slow one does not notice.
            let died = client.call(&tool("die"), &json!({}), LIMIT).await;
            assert!(matches!(&died, Err(Problem::Refused(failure)) if failure.code == -31001), "{died:?}");
        };
        tokio::join!(slow(3000), others);
        assert_eq!(say(&client, "whoami", json!({})).await["process"], first, "{era:?}");
        assert_eq!(client.tools().await.unwrap().tools.len(), 13);
        client.close().await;

        // Without `processes` there is one, whatever waits.
        let alone = Client::start(&lab.shim("alone", &[]), &only(era)).await.unwrap();
        let slow = || say(&alone, "sleep", json!({"ms": 50}));
        tokio::join!(slow(), slow(), slow(), slow());
        alone.close().await;
    }
    let status = lab.status().await;
    let alone = status.servers.iter().filter(|one| one.server == "alone");
    assert_eq!(alone.map(|one| (one.processes.len(), one.starts)).collect::<Vec<_>>(), [(1, 1), (1, 1)]);
}
