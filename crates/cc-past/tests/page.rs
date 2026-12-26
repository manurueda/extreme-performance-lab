//! The page of a session: one file that says the same as the program, and asks nobody for anything.

mod common;

use common::*;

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
fn the_drawing_has_a_line_for_each_one_with_when_it_worked_and_when_the_end_waited() {
    let world = World::new();
    shop(&world);
    let page = page(&world, &[]);
    let lane = |name: &str| {
        let lanes = page.split("<div class=\"lane\">").skip(1);
        lanes.map(|lane| lane.split("</div>").next().unwrap()).find(|lane| lane.contains(name)).unwrap().to_owned()
    };
    let drawn = |lane: &str, what: &str| {
        let path = lane.split(&format!("class=\"{what}\" d=\"")).nth(1).unwrap().split('"').next().unwrap();
        path.matches('M').count()
    };
    // The name, and what kind it is when that says something more.
    let main = lane("main");
    assert_eq!((main.matches("main").count(), drawn(&main, "worked"), drawn(&main, "waited")), (1, 2, 3));
    let notes = lane("Read the old notes");
    assert!(notes.contains("<small>Explore</small>"), "{notes}");
    assert_eq!((drawn(&notes, "worked"), drawn(&notes, "waited")), (1, 2));
    let slow = lane("Look for the slow test");
    assert_eq!((drawn(&slow, "worked"), drawn(&slow, "waited")), (1, 0));
    // Nearly two minutes without anybody are drawn shorter than they were, and that is said.
    assert!(page.contains("nobody worked, for longer than it is drawn"));
    world.session(SHOP, FIRST, &[person(0.0, "go"), says(90.0, "msg_1")]);
    let page = std::fs::read_to_string({
        let out = world.path("other.html");
        world.say(&["page", FIRST, "--out", out.to_str().unwrap()]);
        out
    });
    assert!(!page.unwrap().contains("nobody worked"));
}

#[test]
fn a_name_is_only_text() {
    let world = World::new();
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
