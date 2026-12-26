//! The program, as somebody uses it: what it answers, what it says next to it, and how it ends.

mod common;

use cc_past::answer::By;
use cc_past::example::{self, RESUMED, SESSION};
use common::{World, asks, person, same, text, wrote};
use serde_json::{Value, json};
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Output;

/// What the agents of the example are called.
const NAMES: [&str; 4] = ["Look for the slow test", "Read the tests", "Count the tests", "Write the notes"];
const UNPRICED: &str = "cc-past: no price for claude-next-1: its cost is unknown. Put it in prices.toml\n";
const BROKEN: &str = "cc-past: 2 lines are broken, and what they had is not counted\n";
const NO_PRICES: &str =
    "cc-past: there are no prices, so no cost is known. Put them in prices.toml of the lab, or use --prices FILE\n";

fn stdout(output: &Output) -> &str {
    std::str::from_utf8(&output.stdout).unwrap()
}

fn stderr(output: &Output) -> &str {
    std::str::from_utf8(&output.stderr).unwrap()
}

/// The ids of the sessions that `list` answers.
#[track_caller]
fn listed(world: &World, arguments: &[&str]) -> Vec<String> {
    let all = world.lines(&[&["list"], arguments].concat(), 0);
    all.iter().map(|row| row["session"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn each_command_answers_in_json_with_the_example() {
    let world = World::example();
    same(&world.lines(&["list"], 0), &[example::resumed_row(), example::shown().row]);
    same(&world.lines(&["show", "5f3c"], 0), &[example::shown()]);
    same(&world.lines(&["cost"], 0), &example::costs(By::Day));
    for (by, said) in [(By::Day, "day"), (By::Project, "project"), (By::Model, "model"), (By::Agent, "agent")] {
        same(&world.lines(&["cost", "--by", said], 0), &example::costs(by));
    }
    same(&world.lines(&["compare", SESSION, "9a7b"], 0), &[example::compared()]);
}

/// The answer in a terminal is this one, and what is said next to it too.
#[track_caller]
fn looks(world: &World, arguments: &[&str], screen: &str, next_to_it: &str) {
    let output = world.ask(arguments);
    assert_eq!(output.status.code(), Some(0), "{arguments:?}");
    assert_eq!(stderr(&output), next_to_it, "{arguments:?}");
    let got = stdout(&output);
    assert!(got == format!("{screen}\n"), "{arguments:?} says:\n{got}\nand not:\n{screen}");
}

#[test]
fn the_screens_are_the_ones_that_were_drawn() {
    let world = World::example();
    let both = format!("{UNPRICED}{BROKEN}");
    looks(&world, &["list"], LIST, &both);
    looks(&world, &["show", "5f3c"], SHOW, BROKEN);
    looks(&world, &["cost"], COST_DAY, &both);
    looks(&world, &["cost", "--by", "project"], COST_PROJECT, &both);
    looks(&world, &["cost", "--by", "model"], COST_MODEL, &both);
    looks(&world, &["cost", "--by", "agent"], COST_AGENT, &both);
    looks(&world, &["compare", "5f3c", "9a7b"], COMPARE, &both);
}

#[test]
fn the_newest_is_first_and_the_filters_leave_out_the_rest() {
    let world = World::example();
    // Both begin at the same moment, and the first one ended later.
    assert_eq!(listed(&world, &[]), [RESUMED, SESSION]);
    assert_eq!(listed(&world, &["--project", "HO"]), [RESUMED, SESSION]);
    assert_eq!(listed(&world, &["--limit", "1"]), [RESUMED]);
    assert_eq!(listed(&world, &["--since", "2026-12-01", "--until", "2026-12-01"]), [RESUMED, SESSION]);
    // It began the day before, and went on.
    assert_eq!(listed(&world, &["--since", "2026-12-02"]), [RESUMED]);
    // What is missing in the others is not said.
    for filter in [["--limit", "1"], ["--since", "2026-12-02"]] {
        for command in ["list", "cost"] {
            let output = world.ask(&[&[command], &filter[..]].concat());
            assert_eq!((output.status.code(), stderr(&output)), (Some(0), UNPRICED), "{command} {filter:?}");
        }
    }
    let some = stdout(&world.ask(&["list", "--limit", "1"])).to_owned();
    assert!(some.contains("\n1 of 2 sessions. For more: --limit 2, or --json for all of them.\n"), "{some}");

    // To find nothing is an answer.
    for filter in [["--until", "2026-11-30"], ["--since", "2026-12-03"], ["--project", "another"]] {
        for command in ["list", "cost"] {
            for json in [&["--json"][..], &[]] {
                let output = world.ask(&[&[command], &filter[..], json].concat());
                assert_eq!((output.status.code(), stdout(&output)), (Some(0), ""), "{command} {filter:?}");
                let why = "no session is like that. There are 2 without --project, --since, --until and --limit\n";
                assert!(stderr(&output).contains(why), "{}", stderr(&output));
            }
        }
    }
}

#[test]
fn a_long_list_is_cut_in_a_terminal_and_in_json_it_is_whole() {
    let world = World::empty();
    for n in 0..25 {
        // The last one has the lowest id, and they only differ after the eighth letter.
        world
            .session(&format!("5f3c0000-{:02}", 24 - n), &text(&[person(n), wrote(n + 1, "msg_01", "x", [0; 5], &[])]));
    }
    let output = world.ask(&["list"]);
    let screen = stdout(&output);
    assert_eq!(screen.lines().filter(|line| line.contains(" 5f3c0000-")).count(), 20 + 1, "{screen}");
    assert!(screen.contains("\n20 of 25 sessions. For more: --limit 25, or --json for all of them.\n"), "{screen}");
    assert!(screen.contains("from the inside: cc-past show 5f3c0000-00\n"), "{screen}");
    assert_eq!(listed(&world, &[]).len(), 25);
    assert_eq!(listed(&world, &["--limit", "22"]).len(), 22);
    let all = world.ask(&["list", "--limit", "25"]);
    assert_eq!(stdout(&all).lines().filter(|line| line.contains(" 5f3c0000-")).count(), 25 + 1);
}

#[test]
fn a_session_can_be_in_two_folders() {
    let world = World::example();
    let another = world.claude().join("projects/-home-ana-zoo");
    std::fs::create_dir(&another).unwrap();
    let copy = text(&[person(0), asks(1, "msg_01", "toolu_01")]);
    std::fs::write(another.join(format!("{SESSION}.jsonl")), copy).unwrap();
    let twice = format!(
        "cc-past: 2 projects have the session {SESSION}, and this is the one of the first. With --from, the folder of a \
         project says which one\n"
    );
    let output = world.ask(&["show", "5f3c", "--json"]);
    assert_eq!(stderr(&output), format!("{twice}{BROKEN}"));
    // It is read once, so what is missing in it is said once.
    assert_eq!(stderr(&world.ask(&["compare", "5f3c", "5f3c"])), format!("{twice}{BROKEN}"));
    let output = world.ask(&["show", "5f3c", "--json", "--from", another.to_str().unwrap()]);
    assert_eq!(stderr(&output), "");
    let shown: Value = serde_json::from_str(stdout(&output)).unwrap();
    assert_eq!((&shown["requests"], &shown["agents"]), (&json!(1), &json!(0)));
}

#[test]
fn a_day_is_the_one_of_this_computer() {
    let world = World::example();
    // There the first message is of the first moment of December 2.
    let there = |arguments: &[&str]| -> Vec<Value> {
        let output = world.command().env("TZ", "<+14>-14").args(arguments).arg("--json").output().unwrap();
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        stdout(&output).lines().map(|line| serde_json::from_str(line).unwrap()).collect()
    };
    assert_eq!(listed(&world, &["--until", "2026-12-01"]).len(), 2);
    assert_eq!(there(&["list", "--until", "2026-12-01"]).len(), 0);
    assert_eq!(there(&["list", "--since", "2026-12-02"]).len(), 2);
    assert_eq!(there(&["list", "--since", "2026-12-03"]).len(), 1);

    let days = |all: Vec<Value>| -> Vec<(Value, Value)> {
        all.into_iter().map(|group| (group["key"].clone(), group["requests"].clone())).collect()
    };
    let (first, second, third) = (json!("2026-12-01"), json!("2026-12-02"), json!("2026-12-03"));
    let all = days(world.lines(&["cost", "--by", "day"], 0));
    assert_eq!(all, [(second.clone(), json!(1)), (first, json!(15))]);
    let all = days(there(&["cost", "--by", "day"]));
    assert_eq!(all, [(third.clone(), json!(1)), (second.clone(), json!(15))]);
    // Only the requests of those days, and only those of the sessions that `list` would say.
    assert_eq!(days(there(&["cost", "--since", "2026-12-03"])), [(third.clone(), json!(1))]);
    assert_eq!(days(there(&["cost", "--limit", "1"])), [(third, json!(1)), (second, json!(6))]);
}

#[test]
fn names_are_numbers_for_who_asks() {
    let world = World::example();
    let page = world.home().join("page.html");
    let page_path = page.to_str().unwrap();
    let commands: [&[&str]; 9] = [
        &["list"],
        &["show", "5f3c"],
        &["show", "9a7b"],
        &["cost"],
        &["cost", "--by", "project"],
        &["cost", "--by", "agent"],
        &["compare", "5f3c", "9a7b"],
        &["page", "5f3c", "--out", page_path],
        &["page", "9a7b", "--out", page_path],
    ];
    for command in commands {
        for json in [&["--json"][..], &[]] {
            if command[0] == "page" && !json.is_empty() {
                continue;
            }
            let output = world.ask(&[command, json, &["--no-names"]].concat());
            assert_eq!(output.status.code(), Some(0), "{command:?}: {}", stderr(&output));
            let page = std::fs::read_to_string(&page).unwrap_or_default();
            for said in [stdout(&output), stderr(&output), &page] {
                for name in NAMES.iter().chain(&["shop"]) {
                    assert!(!said.contains(name), "{command:?} says `{name}`: {said}");
                }
            }
        }
    }

    assert_eq!(stdout(&world.ask(&["list", "--no-names"])), format!("{LIST_NUMBERED}\n"));
    let screen = stdout(&world.ask(&["show", "5f3c", "--no-names"])).to_owned();
    assert!(screen.contains("\nproject 1, Tue Dec 01 2026, 10:00:00 to 10:02:15, UTC\n"), "{screen}");
    assert!(screen.contains(AGENTS_NUMBERED), "{screen}");
    let shown = &world.lines(&["show", "5f3c", "--no-names"], 0)[0];
    let names: Vec<&Value> = shown["by_agent"].as_array().unwrap().iter().map(|agent| &agent["name"]).collect();
    assert_eq!(names, [&Value::Null, &json!("agent 1"), &json!("agent 2"), &json!("agent 3"), &json!("agent 4")]);
    assert_eq!(world.lines(&["cost", "--by", "project", "--no-names"], 0)[0]["key"], "project 1");
    let compared = &world.lines(&["compare", "5f3c", "9a7b", "--no-names"], 0)[0];
    assert_eq!((&compared["a"]["project"], &compared["b"]["project"]), (&json!("project 1"), &json!("project 1")));

    // Whoever writes a page with the names in it gets told.
    let told = "cc-past: it has the names of the project and of the agents. --no-names leaves them out\n";
    let written = "cc-past: the page is written. It asks nobody for anything: open it with a browser\n";
    let output = world.ask(&["page", "9a7b", "--out", page_path]);
    assert_eq!((stdout(&output), stderr(&output)), ("", format!("{UNPRICED}{written}{told}").as_str()));
    let output = world.ask(&["page", "9a7b", "--no-names", "--out", page_path]);
    assert_eq!((stdout(&output), stderr(&output)), ("", format!("{UNPRICED}{written}").as_str()));
}

#[test]
fn without_prices_the_cost_is_unknown_and_that_is_said() {
    let world = World::example();
    std::fs::remove_file(world.lab().join("prices.toml")).unwrap();
    for row in world.lines(&["list"], 0).iter().chain(&world.lines(&["show", "5f3c"], 0)) {
        assert_eq!((&row["cost_usd"], &row["cost_known_usd"]), (&Value::Null, &json!(0.0)));
    }
    let both = format!("{NO_PRICES}{BROKEN}");
    looks(&world, &["list"], LIST_UNPRICED, &both);
    let output = world.ask(&["show", "5f3c"]);
    assert_eq!(stderr(&output), both);
    assert!(stdout(&output).starts_with(SHOW_UNPRICED), "{}", stdout(&output));
    assert_eq!(stderr(&world.ask(&["cost", "--by", "model"])), both);

    // Whoever says a file does not need the lab, that can be broken.
    let prices = world.home().join("mine.toml");
    std::fs::write(&prices, example::PRICES).unwrap();
    std::fs::write(world.lab().join("lab.toml"), "xyzzy = 1\n").unwrap();
    looks(&world, &["list", "--prices", prices.to_str().unwrap()], LIST, &format!("{UNPRICED}{BROKEN}"));
}

/// It ends with 2 and answers nothing. What it says has this, and no path.
#[track_caller]
fn refuses(world: &World, arguments: &[&str], why: &str) {
    let output = world.ask(arguments);
    let said = stderr(&output);
    assert_eq!((output.status.code(), stdout(&output)), (Some(2), ""), "{arguments:?}: {said}");
    assert!(said.contains(why), "{arguments:?} says {said}, and not {why}");
    assert!(!said.contains(world.home().parent().unwrap().to_str().unwrap()), "{said}");
}

#[test]
fn it_ends_with_2_if_it_could_not_and_says_why() {
    let world = World::example();
    let path = |path: &Path| path.to_str().unwrap().to_owned();
    let (nowhere, page) = (path(&world.home().join("nowhere")), path(&world.home().join("page.html")));
    refuses(&world, &["list", "--from", &nowhere], "the folder with the conversations: entity not found. --from says");
    refuses(&world, &["show", "zz"], "no session has an id that begins with `zz`: `cc-past list` says which ones");
    refuses(&world, &["compare", "5f3c", "zz"], "no session has an id that begins with `zz`");
    refuses(&world, &["page", "zz", "--out", &page], "no session has an id that begins with `zz`");
    refuses(&world, &["list", "--prices", &nowhere], "the file with the prices: entity not found");
    refuses(&world, &["list", "--prices", &path(&world.home())], "the file with the prices: is a directory");
    refuses(&world, &["list", "--limit", "0"], "--limit");
    for command in ["list", "cost"] {
        let days = ["--since", "2026-12-02", "--until", "2026-12-01"];
        refuses(&world, &[&[command], &days[..]].concat(), "--since is after --until");
        // An hour would not count, and whoever says it would not know.
        refuses(&world, &[command, "--until", "2026-12-01T10:00"], "a day is like 2026-12-01");
    }

    refuses(&world, &["page", "5f3c", "--out", &page, "--json"], "a page is not JSON");
    refuses(
        &world,
        &["page", "5f3c", "--out", &path(&world.home())],
        "the page: is a directory. --out says which file it is",
    );
    let deep = path(&world.home().join("nowhere/page.html"));
    refuses(&world, &["page", "5f3c", "--out", &deep], "the folder for the page: entity not found. --out says where");
    assert!(!Path::new(&page).exists() && !Path::new(&nowhere).exists());

    let homeless = world.command().env_remove("HOME").arg("list").output().unwrap();
    assert_eq!(homeless.status.code(), Some(2));
    assert!(stderr(&homeless).contains("nobody says where Claude Code has its files"), "{}", stderr(&homeless));

    std::fs::write(world.lab().join("lab.toml"), "xyzzy = 1\n").unwrap();
    refuses(&world, &["list"], "the file lab.toml of the lab: invalid data");
    std::fs::remove_file(world.lab().join("lab.toml")).unwrap();
    let large = world.home().join("large.toml");
    std::fs::write(&large, "#".repeat((1 << 20) + 1)).unwrap();
    refuses(&world, &["list", "--prices", &path(&large)], "the file with the prices: file too large");
    std::fs::write(world.lab().join("prices.toml"), "[claude-opus-5-6]\ninput = \"xyzzy\"\n").unwrap();
    refuses(&world, &["list"], "the file with the prices is not right near line 2: each model has input, output,");
    std::fs::remove_file(world.lab().join("prices.toml")).unwrap();
    std::fs::create_dir(world.lab().join("prices.toml")).unwrap();
    refuses(&world, &["list"], "the file with the prices: is a directory");

    // Next to the projects there is a file that looks like a session, and it is none.
    std::fs::rename(world.claude().join("projects"), world.home().join("kept")).unwrap();
    std::fs::write(world.claude().join("history.jsonl"), text(&[person(0)])).unwrap();
    std::fs::remove_dir(world.lab().join("prices.toml")).unwrap();
    refuses(&world, &["list"], "the folder with the conversations: entity not found. --from says");
}

#[test]
fn what_cannot_be_read_is_said_and_the_rest_goes_on() {
    let world = World::example();
    // A folder is no file, whoever runs this.
    for file in [format!("{RESUMED}.jsonl"), format!("{SESSION}/subagents/agent-c3.jsonl")] {
        let file = world.project().join(file);
        std::fs::remove_file(&file).unwrap();
        std::fs::create_dir(&file).unwrap();
    }
    let link = "cc-past: the folder of one project: it is a link, and none is followed\n";
    symlink(world.home().join("nowhere"), world.claude().join("projects/-gone")).unwrap();
    for command in ["list", "cost"] {
        let output = world.ask(&[command]);
        let said = stderr(&output);
        assert_eq!(output.status.code(), Some(0), "{command}: {said}");
        assert!(said.contains(&format!("cc-past: the session {RESUMED}: ")), "{command} says {said}");
        assert!(said.contains(&format!("cc-past: the agent c3 of the session {SESSION}: ")), "{command} says {said}");
        let many = "cc-past: 3 files or folders could not be read, and what they had is not counted\n";
        assert!(said.contains(link) && said.contains(many), "{command} says {said}");
        assert!(!stdout(&output).is_empty(), "{command}");
    }
    let rows = world.lines(&["list"], 0);
    assert_eq!((rows.len(), &rows[0]["session"], &rows[0]["unread_files"]), (1, &json!(SESSION), &json!(1)));
    let screen = world.said(&["show", "5f3c"], 0);
    let missing = "\nnot read          1  files or folders of this session: what they had is missing\n";
    assert!(screen.contains(missing), "{screen}");
    // Whoever does not find one hears where it can be, and whoever finds it does not.
    let output = world.ask(&["show", "zz"]);
    assert!(stderr(&output).starts_with(link) && stderr(&output).contains("no session has"), "{}", stderr(&output));
    assert!(!stderr(&world.ask(&["show", "5f3c"])).contains(link));

    let page = world.home().join("page.html");
    let page_path = page.to_str().unwrap();
    for command in [&["show", RESUMED][..], &["compare", SESSION, RESUMED], &["page", RESUMED, "--out", page_path]] {
        refuses(&world, command, &format!("the session {RESUMED}: "));
    }
    assert!(!page.exists());
}

#[test]
fn what_has_no_time_and_what_has_no_cost_is_said() {
    let world = World::empty();
    world.session("s", &text(&[asks(0, "msg_01", "toolu_01"), person(1), asks(2, "msg_02", "toolu_02")]));
    let untimed = "cc-past: 1 request has no time, because nobody knows which message it answers: it is in the cost and \
                   not in the time\n";
    for command in [&["list"][..], &["cost"], &["show", "s"], &["compare", "s", "s"]] {
        assert_eq!(stderr(&world.ask(command)), untimed, "{command:?}");
    }
    world.session("s", &text(&[person(1)]));
    let output = world.ask(&["cost"]);
    let nothing = "cc-past: nothing was asked of the model there, so there is no cost\n";
    assert_eq!((output.status.code(), stdout(&output), stderr(&output)), (Some(0), "", nothing));
}

#[test]
fn nothing_changes_where_claude_code_has_its_files() {
    let world = World::example();
    let before = world.everything();
    let page = world.home().join("page.html");
    let link = world.home().join("link");
    std::os::unix::fs::symlink(world.project(), &link).unwrap();
    let commands: [&[&str]; 5] = [
        &["list"],
        &["show", "5f3c"],
        &["cost", "--by", "agent"],
        &["compare", "5f3c", "9a7b"],
        &["page", "5f3c", "--out", page.to_str().unwrap()],
    ];
    for command in commands {
        world.said(command, 0);
    }
    assert!(page.is_file());

    for folder in [world.claude(), world.project(), link, world.project().join(SESSION).join("..")] {
        let inside = folder.join("page.html");
        refuses(&world, &["page", "5f3c", "--out", inside.to_str().unwrap()], "the page cannot go in the folder of");
    }
    // The variable can say another folder, and somebody can say only one project.
    let kept = world.claude().join("projects/page.html");
    let arguments = ["page", "zz", "--out", kept.to_str().unwrap()];
    let project = world.project();
    for (config, from) in [(world.lab(), None), (world.lab(), project.to_str())] {
        let mut command = world.command();
        command.env("CLAUDE_CONFIG_DIR", config).env("HOME", world.home()).args(arguments);
        let output = command.args(from.into_iter().flat_map(|from| ["--from", from])).output().unwrap();
        assert_eq!(output.status.code(), Some(2));
        assert!(stderr(&output).contains("the page cannot go in the folder of"), "{}", stderr(&output));
    }
    let copy = world.home().join("copy/projects/-one");
    std::fs::create_dir_all(&copy).unwrap();
    let next = copy.with_file_name("page.html");
    let arguments = ["page", "zz", "--from", copy.to_str().unwrap(), "--out", next.to_str().unwrap()];
    refuses(&world, &arguments, "the page cannot go in the folder of");
    assert!(world.everything() == before, "something changed");

    // Another folder with conversations is not touched either, nor where its link goes.
    let another = world.home().join("another");
    std::fs::create_dir(&another).unwrap();
    std::fs::rename(world.claude().join("projects"), world.home().join("kept")).unwrap();
    std::os::unix::fs::symlink(world.home().join("kept"), another.join("projects")).unwrap();
    for folder in [another.clone(), world.home().join("kept")] {
        let inside = folder.join("page.html");
        let arguments = ["page", "5f3c", "--from", another.to_str().unwrap(), "--out", inside.to_str().unwrap()];
        refuses(&world, &arguments, "the page cannot go in the folder of");
        assert!(!inside.exists());
    }
}

#[test]
fn whoever_closes_the_pipe_has_enough() {
    let world = World::example();
    for arguments in [&["list"][..], &["list", "--json"], &["show", "5f3c"], &["cost", "--json"]] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let output = world.command().args(arguments).stdout(writer).output().unwrap();
        assert_eq!(output.status.code(), Some(0), "{arguments:?}: {}", stderr(&output));
        for line in stderr(&output).lines() {
            assert!(UNPRICED.contains(line) || BROKEN.contains(line), "{arguments:?} complains: {line}");
        }
    }
    // The same for whoever does not want to know what else there is to say.
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let output = world.command().arg("list").stderr(writer).output().unwrap();
    assert_eq!((output.status.code(), stdout(&output)), (Some(0), format!("{LIST}\n").as_str()));
}

const LIST: &str = "\
Your sessions, the last to end first
====================================
started       project     took  worked   waited  agents      cost  id
Dec 01 10:00  shop     24h 00m  1m 00s  23h 59m       0  >$0.0843  9a7b0000
Dec 01 10:00  shop      2m 15s  1m 16s     59 s       4   $0.2813  5f3c0000

worked: at least one agent was at work. waited: none was, nearly always
because it was your turn. Every time is UTC.
One of them from the inside: cc-past show 9a7b0000
> before a cost: it is more than this, because a model has no price.
";

const LIST_UNPRICED: &str = "\
Your sessions, the last to end first
====================================
started       project     took  worked   waited  agents     cost  id
Dec 01 10:00  shop     24h 00m  1m 00s  23h 59m       0  unknown  9a7b0000
Dec 01 10:00  shop      2m 15s  1m 16s     59 s       4  unknown  5f3c0000

worked: at least one agent was at work. waited: none was, nearly always
because it was your turn. Every time is UTC.
One of them from the inside: cc-past show 9a7b0000
";

const LIST_NUMBERED: &str = "\
Your sessions, the last to end first
====================================
started       project       took  worked   waited  agents      cost  id
Dec 01 10:00  project 1  24h 00m  1m 00s  23h 59m       0  >$0.0843  9a7b0000
Dec 01 10:00  project 1   2m 15s  1m 16s     59 s       4   $0.2813  5f3c0000

worked: at least one agent was at work. waited: none was, nearly always
because it was your turn. Every time is UTC.
One of them from the inside: cc-past show 9a7b0000
> before a cost: it is more than this, because a model has no price.
";

const SHOW: &str = "\
Session 5f3c0000-0000-4000-8000-0000000000e1
============================================
shop, Tue Dec 01 2026, 10:00:00 to 10:02:15, UTC

took         2m 15s  from the first message to the last answer
worked       1m 16s  56.3%: at least one agent was at work
waited         59 s  43.7%: none was, nearly always because it was your turn
cost        $0.2813
agents            4  and the main one; at most 4 at once
requests         15  to the model
tokens in   221,642  84.8% of them read from the cache
tokens out    4,220
broken            2  lines, that are not counted

Rounds: from one message of yours to the next
---------------------------------------------
round   started    took  worked  requests     cost
    1  10:00:00  1m 40s    45 s         9  $0.1688
    2  10:01:40    40 s    31 s         6  $0.1125
    3  10:02:20       0       0         0    $0.00

Agents: each one below the one that launched it
-----------------------------------------------
agent                        first      last  worked   tokens     cost
main                      10:00:00  10:02:15    55 s  135,952  $0.0843
  Look for the slow test  10:00:10  10:00:19   9.7 s   16,710  $0.0139
  Read the tests          10:00:10  10:00:39  29.7 s   20,720  $0.0961
    Count the tests       10:00:14  10:00:29  15.8 s   20,320  $0.0101
  Write the notes         10:01:43  10:02:10  23.9 s   32,160  $0.0769

Tools: the time of each call added up, and the time by the clock
----------------------------------------------------------------
tool   calls  failed  no end  longest  added up  by the clock
Agent      4       0       0     30 s    56.1 s        30.1 s
Bash       3       1       1     10 s      13 s          13 s
Read       1       0       0      1 s       1 s           1 s

How many agents worked at once, the main one too
------------------------------------------------
agents    time  of the session
     0    59 s           43.7%
     1  43.3 s           32.1%
     2    13 s            9.6%
     3    14 s           10.4%
     4   5.7 s            4.2%

Who the end was waiting for
---------------------------
agent            time  of the work  pieces
main             25 s        32.9%       4
Write the notes  21 s        27.6%       2
Count the tests  16 s        21.1%       1
Read the tests   14 s        18.4%       2

Each moment of the work is of the one agent that the rest was waiting for.
To end sooner, begin at the top.
";

const SHOW_UNPRICED: &str = "\
Session 5f3c0000-0000-4000-8000-0000000000e1
============================================
shop, Tue Dec 01 2026, 10:00:00 to 10:02:15, UTC

took         2m 15s  from the first message to the last answer
worked       1m 16s  56.3%: at least one agent was at work
waited         59 s  43.7%: none was, nearly always because it was your turn
cost        unknown  nobody knows: there are no prices
agents            4  and the main one; at most 4 at once
requests         15  to the model
tokens in   221,642  84.8% of them read from the cache
tokens out    4,220
broken            2  lines, that are not counted
";

const AGENTS_NUMBERED: &str = "\
Agents: each one below the one that launched it
-----------------------------------------------
agent           first      last  worked   tokens     cost
main         10:00:00  10:02:15    55 s  135,952  $0.0843
  agent 1    10:00:10  10:00:19   9.7 s   16,710  $0.0139
  agent 2    10:00:10  10:00:39  29.7 s   20,720  $0.0961
    agent 3  10:00:14  10:00:29  15.8 s   20,320  $0.0101
  agent 4    10:01:43  10:02:10  23.9 s   32,160  $0.0769
";

const COST_DAY: &str = "\
What it cost, by day
====================
day         sessions  requests  tokens in  tokens out      cost
2026-12-02         1         1     30,010         100   unknown
2026-12-01         1        15    221,642       4,220   $0.2813
total                       16    251,652       4,320  >$0.2813

The day of each request, UTC.

> before a cost: it is more than this, because a model has no price.
";

const COST_PROJECT: &str = "\
What it cost, by project
========================
project  sessions  requests  tokens in  tokens out      cost
shop            2        16    251,652       4,320  >$0.2813

> before a cost: it is more than this, because a model has no price.
";

const COST_MODEL: &str = "\
What it cost, by model
======================
model             sessions  requests  tokens in  tokens out      cost
claude-opus-5-6          1        13    205,532       3,620   $0.2674
claude-haiku-5-5         1         2     16,110         600   $0.0139
claude-next-1            1         1     30,010         100   unknown
total                             16    251,652       4,320  >$0.2813

> before a cost: it is more than this, because a model has no price.
";

const COST_AGENT: &str = "\
What it cost, by type of agent
==============================
type of agent    sessions  requests  tokens in  tokens out      cost
general-purpose         1         7     67,160       2,030   $0.1009
Explore                 1         2     20,020         700   $0.0961
main                    2         7    164,472       1,590  >$0.0843
total                            16    251,652       4,320  >$0.2813

main: the agent that you write to. The others are the ones that it launched.

> before a cost: it is more than this, because a model has no price.
";

const COMPARE: &str = "\
5f3c0000 and 9a7b0000
=====================
                                5f3c0000      9a7b0000  difference
project                             shop          shop
started                     Dec 01 10:00  Dec 01 10:00
took                              2m 15s       24h 00m    +23h 58m
worked                            1m 16s        1m 00s       -16 s
waited                              59 s       23h 59m    +23h 58m
rounds                                 3             4          +1
agents                                 4             0          -4
requests                              15             7          -8
tokens out                         4,220         1,590      -2,630
tokens in                        221,642       164,472     -57,170
  new                                242            72        -170
  from the cache                 188,000       159,000     -29,000
  written to it, 5 minutes        22,900         4,900     -18,000
  written to it, 1 hour           10,500           500     -10,000
cost                             $0.2813       unknown     unknown
  what is known of it            $0.2813       $0.0843    -$0.1970
broken lines                           2             0          -2

difference: the second less the first. Every time is UTC.
";
