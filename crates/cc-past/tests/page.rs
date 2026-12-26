//! The page of a session: one file that says the same as the program, and asks nobody for anything.

mod common;

use common::*;
use serde_json::json;

fn page(world: &World, more: &[&str]) -> String {
    let out = world.path("page.html");
    let arguments = [&["page", FIRST, "--out", out.to_str().unwrap()], more].concat();
    let said = world.say(&arguments);
    assert!(!said.contains(world.path("").to_str().unwrap()), "{said}");
    std::fs::read_to_string(out).unwrap()
}

#[test]
fn a_page_is_one_file_that_asks_for_nothing() {
    let world = World::new();
    shop(&world);
    // This one is so that no browser asks for an icon.
    let page = page(&world, &[]).replace("href=\"data:,\"", "");
    for outside in ["<script", "http:", "https:", "src=", "href=", "@import", "url(", "<iframe", "onclick"] {
        assert!(!page.contains(outside), "{outside} is in the page");
    }
    assert!(page.contains("default-src 'none'") && page.contains("prefers-color-scheme: dark"));
    assert!(page.contains("width=device-width"));
    assert!(page.starts_with("<!DOCTYPE html>") && page.trim_end().ends_with("</html>"));
}

#[test]
fn a_page_has_the_numbers_then_a_line_for_each_agent_and_then_the_tables() {
    let world = World::new();
    shop(&world);
    let page = page(&world, &[]);
    let place = |text: &str| page.find(text).unwrap_or_else(|| panic!("{text} is not in the page"));
    assert!(place("3m 30s") < place("id=\"timeline\"") && place("id=\"timeline\"") < place("<table"));
    // A line for each one, and each one in the table. What the drawing has is in the tables too: when each stretch began,
    // how long it took, and which part of it the end waited for.
    assert_eq!(page.matches("class=\"lane\"").count(), 4);
    let tables = &page[place("<table")..];
    for said in ["Look for the slow test", "Read the old notes", "Count the tests", "1m 40s", "10:00:10", "10:03:20"] {
        assert!(tables.contains(said), "{said} is not in the tables");
    }
    let stretches = &page[place("id=\"stretches\"")..];
    let stretches = &stretches[..stretches.find("</table>").unwrap()];
    assert_eq!(stretches.matches("<tr").count(), 1 + 5);
}

#[test]
fn what_is_drawn_is_where_it_happened() {
    let world = World::new();
    shop(&world);
    let page = page(&world, &[]);
    // A hundred seconds of work, and a pause that is drawn as if it had thirty. Each second is a hundred and thirtieth of
    // the width, which is ten thousand.
    let bar = |begin: u32, end: u32| format!("M{begin} 3H{end}V17H{begin}Z");
    let lane = |worked: &[(u32, u32)], waited: &[(u32, u32)]| {
        let all = |bars: &[(u32, u32)]| bars.iter().map(|(begin, end)| bar(*begin, *end)).collect::<String>();
        format!("<path class=\"worked\" d=\"{}\"/><path class=\"waited\" d=\"{}\"/>", all(worked), all(waited))
    };
    let lanes = [
        ("main", lane(&[(0, 6923), (9231, 10_000)], &[(0, 769), (5385, 6923), (9231, 10_000)])),
        ("Look for the slow test", lane(&[(769, 3077)], &[])),
        ("Read the old notes", lane(&[(769, 5385)], &[(769, 1538), (3846, 5385)])),
        ("Count the tests", lane(&[(1538, 3846)], &[(1538, 3846)])),
    ];
    let drawn: Vec<&str> = page.lines().filter(|line| line.contains("class=\"lane\"")).collect();
    for ((who, lane), line) in lanes.iter().zip(&drawn) {
        assert!(line.contains(who) && line.contains(lane), "{who}: {lane} is not in\n{line}");
    }
    assert!(page.contains("<path class=\"you\" d=\"M0 0V1M9231 0V1\"/>"), "what the person wrote");
    assert!(page.contains("<path class=\"pause\" d=\"M6923 0H9231V1H6923Z\"/>"), "the pause");
    let hours = ["10:00:00", "10:00:32", "10:01:05", "10:01:57", "10:03:30"].map(|hour| format!("<span>{hour}</span>"));
    assert!(page.contains(&hours.concat()), "the hours");
}

#[test]
fn all_that_the_program_says_is_in_the_page() {
    let world = World::new();
    shop(&world);
    let page = page(&world, &[]);
    let row = |cells: &[&str]| {
        let has = |line: &str| cells.iter().all(|cell| line.contains(&format!(">{cell}</td>")));
        page.lines().any(|line| line.starts_with("<tr><td") && has(line))
    };
    let tables = ["agents", "rounds", "spent", "tools", "at-once", "waited", "path", "stretches"];
    let places =
        tables.map(|id| page.find(&format!("<table id=\"{id}\">")).unwrap_or_else(|| panic!("{id} is not there")));
    assert!(places.is_sorted(), "{places:?}");
    for cells in [
        &["b2", "Explore", "1m 00s", "30 s", "10:01:10"][..],
        &["2", "10:03:20", "10 s", "1", "$0.0001"],
        &["main", "claude-opus-5-6", "130", "203", "3,000"],
        &["Bash", "2", "1", "18 s"],
        &["0", "1m 50s", "52.4%"],
        &["c3", "Count the tests", "30 s", "30%"],
        &["c3", "10:00:20", "30 s"],
        &["a1", "10:00:10", "10:00:40", "30 s"],
    ] {
        assert!(row(cells), "{cells:?} is in no row");
    }
    // And what to know before believing them.
    let mut file = std::fs::read_to_string(world.projects().join(SHOP).join(format!("{FIRST}.jsonl"))).unwrap();
    file += "no\n";
    file += &with_model(says(211.0, "msg_5"), "claude-new-1").to_string();
    world.write(&format!("home/.claude/projects/{SHOP}/{FIRST}.jsonl"), file);
    let page = self::page(&world, &[]);
    assert!(page.contains("1 line was broken") && page.contains("No price for: claude-new-1"));
}

#[test]
fn a_name_is_only_text() {
    let world = World::new();
    let odd = [person(0.0, "go"), says(1.0, "msg_1")].map(|line| with(line, json!({ "cwd": "/srv/<b>&\"" })));
    world.session("-srv", FIRST, &odd);
    let title = page(&world, &[]);
    assert!(!title.contains("<b>") && title.contains("of &lt;b&gt;&amp;&quot;</title>"));
    std::fs::remove_dir_all(world.projects().join("-srv")).unwrap();
    shop(&world);
    let name = "<img src=x onerror=alert(1)>&\"' \u{202e}";
    world.agent(FIRST, "a1", Some(about("<b>x</b>", name, "toolu_a")), &[task(10.0, "x"), says(40.0, "msg_a")]);
    let page = page(&world, &[]);
    assert!(!page.contains("<img") && !page.contains("<b>") && !page.contains('\u{202e}'));
    assert!(page.contains("&lt;img src=x onerror=alert(1)&gt;&amp;&quot;"));
}

#[test]
fn a_page_that_cannot_be_written_is_said() {
    let world = World::new();
    shop(&world);
    let folder = world.path("lab");
    let output = world.run(&["page", FIRST, "--out", folder.to_str().unwrap()]);
    let (out, err) = both(&output);
    assert_eq!((output.status.code(), out.as_str()), (Some(2), ""));
    assert!(err.contains("--out") && !err.contains(folder.to_str().unwrap()), "{err}");
}

#[test]
fn a_page_takes_the_place_of_a_file_and_of_nothing_else() {
    use std::os::unix::fs::FileTypeExt;
    let world = World::new();
    shop(&world);
    world.write("page.html", "an old one");
    assert!(page(&world, &[]).starts_with("<!DOCTYPE html>"));
    let socket = world.path("socket");
    let _open = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    let link = world.path("link");
    std::os::unix::fs::symlink(&socket, &link).unwrap();
    for out in [&socket, &link] {
        let output = world.run(&["page", FIRST, "--out", out.to_str().unwrap()]);
        assert!(output.status.code() == Some(2) && both(&output).1.contains("not a file"));
        assert!(out.metadata().unwrap().file_type().is_socket());
    }
}
