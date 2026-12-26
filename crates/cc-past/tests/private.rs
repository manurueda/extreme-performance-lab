//! What was said stays where it was, whatever somebody asks and whatever is wrong with the files.

mod common;

use cc_past::example::{self, OPUS, RESUMED, SESSION};
use common::{BROKEN, CWD, SAID, World, answered, meta, person, task, text, uses, wrote};
use serde_json::json;
use std::os::unix::fs::symlink;

/// Something that only what was said has in it.
const WORD: &str = "xyzzy";
/// A session with what was said in every place where there should be a name.
const ODD: &str = "77e00000-0000-4000-8000-0000000000c3";
/// What the project and the agents of the example are called.
const NAMES: [&str; 5] = ["shop", "Look for the slow test", "Read the tests", "Count the tests", "Write the notes"];

/// The example, and next to it all that can be wrong.
fn world() -> World {
    let world = World::example();
    let tokens = [10, 10, 0, 0, 0];
    let odd = [
        person(0),
        wrote(1_000, "msg_o1", "xyzzy-said by a model", tokens, &[uses("toolu_o1", "Bash(xyzzy-said)")]),
        answered(2_000, &[("toolu_o1", true)]),
        common::with(wrote(3_000, "msg_o2", OPUS, tokens, &[]), json!({ "effort": "xyzzy-said, a lot" })),
    ];
    world.session(ODD, &format!("{}{BROKEN}", text(&odd)));
    let about = meta("xyzzy-said, a type", "Look for the slow test", "toolu_o1", "xyzzy-said, a lot");
    world.agent(ODD, "o1", Some(&about), &text(&[task(1_000), wrote(1_500, "msg_o3", OPUS, tokens, &[])]));
    // What says its name is broken, and what it did is somewhere else.
    world.agent(ODD, "o2", None, &text(&[task(1_000)]));
    let folder = world.project().join(ODD).join("subagents");
    std::fs::write(folder.join("agent-o2.meta.json"), format!("{{\"description\": \"{SAID}\", oops")).unwrap();
    symlink(CWD, folder.join("agent-o3.jsonl")).unwrap();
    // One session and one project that are somewhere else too.
    symlink(CWD, world.project().join("88e00000-0000-4000-8000-0000000000d4.jsonl")).unwrap();
    symlink(CWD, world.claude().join("projects/-home-ana-xyzzy-said-other")).unwrap();
    world
}

#[test]
fn nothing_that_was_said_gets_out() {
    let world = world();
    let page = world.home().join("page.html");
    let page_path = page.to_str().unwrap();
    let commands: [&[&str]; 14] = [
        &["list"],
        &["show", SESSION],
        &["show", RESUMED],
        &["show", ODD],
        &["show", "88e0"],
        &["cost"],
        &["cost", "--by", "project"],
        &["cost", "--by", "model"],
        &["cost", "--by", "agent"],
        &["compare", SESSION, ODD],
        &["compare", SESSION, "88e0"],
        &["page", SESSION, "--out", page_path],
        &["page", ODD, "--out", page_path],
        &["page", ODD],
    ];
    let wrong = format!("[{OPUS}]\ninput = \"{SAID}\"\n");
    let not_toml = format!("{SAID} = = {SAID}\n");
    let whole = Some(example::PRICES);
    // The prices, if there are any, and what the file of the lab says.
    let labs: [(Option<&str>, &str); 5] =
        [(whole, ""), (None, ""), (Some(&wrong), ""), (Some(&not_toml), ""), (whole, &not_toml)];
    let mut answers = 0;
    for (prices, lab) in labs {
        match prices {
            Some(prices) => std::fs::write(world.lab().join("prices.toml"), prices).unwrap(),
            None => std::fs::remove_file(world.lab().join("prices.toml")).unwrap(),
        }
        std::fs::write(world.lab().join("lab.toml"), lab).unwrap();
        for command in commands {
            for flags in [&[][..], &["--json"], &["--no-names"], &["--json", "--no-names"]] {
                let _ = std::fs::remove_file(&page);
                let output = world.ask(&[command, flags].concat());
                let code = output.status.code();
                let page = std::fs::read_to_string(&page).unwrap_or_default();
                for (place, said) in [("stdout", &output.stdout), ("stderr", &output.stderr), ("page", &page.into())] {
                    let said = String::from_utf8_lossy(said);
                    assert!(matches!(code, Some(0 | 2)), "{command:?} {flags:?} ends with {code:?}: {said}");
                    assert!(!said.to_lowercase().contains(WORD), "{command:?} {flags:?}, {place}: {said}");
                    assert!(!said.contains("something broke"), "{command:?} {flags:?}: {said}");
                    for name in NAMES.iter().filter(|_| flags.contains(&"--no-names")) {
                        assert!(!said.contains(name), "{command:?} {flags:?}, {place}, has `{name}`: {said}");
                    }
                }
                answers += usize::from(code == Some(0));
            }
        }
    }
    // Nothing gets out of who says nothing.
    assert!(answers > 40, "only {answers} answers");
}
