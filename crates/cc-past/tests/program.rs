//! The program itself, as somebody starts it, with invented sessions.

mod common;

use common::{Folder, Lines, OPUS, PRICES, TOKENS, background, meta, meta_below, team};
use jiff::Timestamp;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

const TEAM: &str = "5f3c0a1e-0000-4000-8000-0000000000e1";
const BACK: &str = "77aa0b2f-0000-4000-8000-0000000000e2";

/// A folder with sessions, a lab, and a home where nothing else is.
struct Place {
    folder: Folder,
    top: tempfile::TempDir,
}

/// How the program ended, and what it said on each side.
#[derive(Debug)]
struct Said {
    code: Option<i32>,
    out: String,
    err: String,
}

impl Place {
    /// With nothing in it.
    fn new() -> Self {
        Self { folder: Folder::new(), top: tempfile::tempdir().unwrap() }
    }

    /// With both sessions that have agents, and with prices.
    fn full() -> Self {
        let place = Self::new();
        team(&place.folder, TEAM);
        background(&place.folder, BACK);
        std::fs::write(place.at("prices.toml"), PRICES).unwrap();
        place
    }

    /// A file of the lab.
    fn at(&self, name: &str) -> PathBuf {
        self.top.path().join(name)
    }

    /// The program with these words, that only knows this place. A `@` in front is a file of the lab.
    fn command(&self, words: &str) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cc-past"));
        command.env_clear().env("TZ", "UTC").env("HOME", self.at("home")).env("CC_LAB_HOME", self.top.path());
        command.arg("--from").arg(self.folder.path());
        for word in words.split_whitespace() {
            match word.strip_prefix('@') {
                Some(name) => command.arg(self.at(name)),
                None => command.arg(word),
            };
        }
        command
    }

    fn run(&self, words: &str) -> Said {
        said(&mut self.command(words))
    }

    /// The answer, if there is nothing to remark.
    #[track_caller]
    fn text(&self, words: &str) -> String {
        let said = self.run(words);
        assert_eq!((said.code, said.err.as_str()), (Some(0), ""), "{words}");
        said.out
    }

    /// The answer in JSON, one for each line.
    #[track_caller]
    fn json(&self, words: &str) -> Vec<Value> {
        self.text(&format!("{words} --json")).lines().map(|line| serde_json::from_str(line).unwrap()).collect()
    }

    /// Which sessions are in a list, by the beginning of their ids.
    #[track_caller]
    fn listed(&self, words: &str) -> Vec<String> {
        let said = self.run(&format!("{words} --json"));
        assert_eq!(said.code, Some(0), "{words}: {said:?}");
        let id = |line: &str| serde_json::from_str::<Value>(line).unwrap()["session"].as_str().unwrap()[..4].to_owned();
        said.out.lines().map(id).collect()
    }
}

fn said(command: &mut Command) -> Said {
    let output = command.output().unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    Said { code: output.status.code(), out: text(output.stdout), err: text(output.stderr) }
}

/// It could not: it says so, with this in it, and gives no answer.
#[track_caller]
fn could_not(said: &Said, why: &str) {
    assert_eq!((said.code, said.out.as_str()), (Some(2), ""), "{said:?}");
    assert!(said.err.contains(why), "{why} is not in {said:?}");
}

#[test]
fn a_list_goes_from_the_newest_to_the_oldest_in_columns() {
    let expected = "\
began             session   project    took  worked  waited  rounds  agents     cost
2026-12-01 10:00  77aa0b2f  shop     2m 10s  2m 09s     1 s       1       2  $0.0584
2026-12-01 10:00  5f3c0a1e  shop     1m 43s    58 s    45 s       2       3  $0.0584
";
    assert_eq!(Place::full().text("list"), expected);
}

#[test]
fn a_session_is_told_from_the_outside_to_the_inside() {
    let expected = "\
Session 5f3c0a1e-0000-4000-8000-0000000000e1
  project         shop
  began           2026-12-01 10:00:00 UTC
  ended           2026-12-01 10:01:43 UTC
  took            1m 43s
  worked          58 s, 56.3%
  waited for you  45 s, 43.7%
  rounds          2
  agents          3, and at most 4 at once with the main one
  requests        7
  tokens          70 in, 1,400 out, 21,000 read from the cache, 2,800 written there for 5 minutes and 350 for an hour
  cost            $0.0584

Rounds, each one until you wrote again
  n     began    took  worked  requests     cost
  1  10:00:00  1m 40s    55 s         6  $0.0500
  2  10:01:40     3 s     3 s         1  $0.0083

Agents, each one below whoever launched it
  agent                     type                began  worked  requests  tools  in + cache  out     cost
  main                      main             10:00:00    58 s         3      2      10,380  600  $0.0250
    Look for the slow test  general-purpose  10:00:06    14 s         1      0       3,460  200  $0.0083
    Read the documents      Explore          10:00:06    44 s         2      1       6,920  400  $0.0167
      Check the links       shop-reviewer    10:00:11    29 s         1      0       3,460  200  $0.0083

Tools, and what ran at the same time is added up
  tool   calls  failed  unfinished  longest  in all
  Agent      3       0           0     46 s  1m 33s

How many worked at once
  agents   for  share
       0  45 s  43.7%
       1  14 s  13.6%
       2  10 s   9.7%
       3  25 s  24.3%
       4   9 s   8.7%

For whom the end was waiting while somebody worked
  agent                for  share
  Check the links     29 s    50%
  Read the documents  15 s  25.9%
  main                14 s  24.1%
";
    assert_eq!(Place::full().text("show 5f3c"), expected);
}

#[test]
fn the_money_is_added_up_by_what_somebody_says() {
    let place = Place::full();
    let expected = "\
type of agent    sessions  requests  input  output  cache read  5m write  1h write     cost
main                    2         8     80   1,600      24,000     3,200       400  $0.0667
general-purpose         2         3     30     600       9,000     1,200       150  $0.0250
Explore                 1         2     20     400       6,000       800       100  $0.0167
shop-reviewer           1         1     10     200       3,000       400        50  $0.0083
total                            14    140   2,800      42,000     5,600       700  $0.1168
";
    assert_eq!(place.text("cost --by agent"), expected);
    // Without a word it is the day. In one group, and in projects, nobody counts twice.
    assert_eq!(place.text("cost"), place.text("cost --by day"));
    let day: Vec<String> = place.text("cost").lines().map(|line| line.split_whitespace().collect()).collect();
    assert!(day[1].starts_with("2026-12-01214140") && day[2].starts_with("total214140"), "{day:?}");
    assert!(place.text("cost --by project").contains("total           2        14"));
    assert!(place.text("cost --by model").starts_with("model  "));
}

#[test]
fn two_sessions_are_next_to_each_other_with_their_difference() {
    let expected = "
                      5f3c0a1e          77aa0b2f  difference
project                   shop              shop
began         2026-12-01 10:00  2026-12-01 10:00
took                    1m 43s            2m 10s       +27 s
worked                    58 s            2m 09s     +1m 11s
waited                    45 s               1 s       -44 s
rounds                       2                 1          -1
agents                       3                 2          -1
requests                     7                 7           0
input                       70                70           0
output                   1,400             1,400           0
cache read              21,000            21,000           0
5m write                 2,800             2,800           0
1h write                   350               350           0
broken lines                 0                 0           0
unread files                 0                 0           0
cost                   $0.0584           $0.0584       $0.00
";
    assert_eq!(format!("\n{}", Place::full().text("compare 5f3c 77aa")), expected);
}

/// These fields are there, and each one is of its type.
#[track_caller]
fn has(value: &Value, fields: &str) {
    for field in fields.split_whitespace() {
        let (name, kind) = field.split_once(':').unwrap();
        let found = value.get(name).unwrap_or_else(|| panic!("{name} is not in {value}"));
        let date = |text: &str| text.len() == 24 && text.ends_with('Z') && text.parse::<Timestamp>().is_ok();
        let fits = match kind {
            "text" => found.is_string(),
            "date" => found.as_str().is_some_and(date),
            "whole" => found.is_u64(),
            "signed" => found.is_i64(),
            "usd" => found.is_f64(),
            "names" => found.as_array().is_some_and(|all| all.iter().all(Value::is_string)),
            "list" => found.as_array().is_some_and(|all| !all.is_empty()),
            "object" => found.is_object(),
            "null" => found.is_null(),
            _ => panic!("{kind}"),
        };
        assert!(fits, "{name} is not {kind}: {found}");
    }
}

#[test]
fn the_json_has_every_field_with_its_type() {
    const SUMMARY: &str = "session:text project:text started:date ended:date elapsed_ms:whole working_ms:whole \
        waiting_ms:whole rounds:whole agents:whole requests:whole tokens:object cost_usd:usd cost_known_usd:usd \
        no_price:names broken_lines:whole";
    const TOKENS: &str = "input:whole output:whole cache_read:whole cache_write_5m:whole cache_write_1h:whole";
    let place = Place::full();
    let list = place.json("list");
    assert_eq!(list.len(), 2);
    has(&list[0], SUMMARY);
    has(&list[0]["tokens"], TOKENS);

    let show = &place.json("show 5f3c")[0];
    has(show, SUMMARY);
    has(show, "by_round:list by_agent:list by_tool:list at_once:object path:list");
    has(&show["by_round"][0], "n:whole started:date ended:date working_ms:whole requests:whole cost_usd:usd");
    has(&show["by_agent"][0], "agent:text name:null type:text parent:null effort:text");
    let agent = &show["by_agent"][1];
    has(agent, "agent:text name:text type:text parent:text effort:text models:names started:date ended:date");
    has(agent, "stretches:whole working_ms:whole requests:whole tokens:object cost_usd:usd tools:whole");
    has(&agent["tokens"], TOKENS);
    has(&show["by_tool"][0], "tool:text calls:whole failed:whole unfinished:whole total_ms:whole longest_ms:whole");
    assert_eq!(show["at_once"], json!({"most": 4, "ms": {"0": 45000, "1": 14000, "2": 10000, "3": 25000, "4": 9000}}));
    has(&show["path"][0], "agent:text started:date ms:whole");

    for (by, first) in [("day", "2026-12-01"), ("project", "shop"), ("model", OPUS), ("agent", "main")] {
        let cost = &place.json(&format!("cost --by {by}"))[0];
        has(cost, "sessions:whole requests:whole tokens:object cost_usd:usd cost_known_usd:usd no_price:names");
        has(&cost["tokens"], TOKENS);
        assert_eq!((&cost["by"], &cost["key"]), (&json!(by), &json!(first)));
    }

    let both = place.json("compare 5f3c 77aa");
    assert_eq!(both.len(), 1);
    has(&both[0]["a"], SUMMARY);
    has(&both[0]["b"], SUMMARY);
    let more = &both[0]["difference"];
    has(more, "elapsed_ms:signed working_ms:signed waiting_ms:signed rounds:signed agents:signed requests:signed");
    has(more, "tokens:object cost_usd:usd broken_lines:signed");
    assert_eq!((&more["elapsed_ms"], &more["waiting_ms"]), (&json!(27_000), &json!(-44_000)));
}

#[test]
fn a_cost_without_a_price_is_said_and_is_never_a_zero() {
    let place = Place::new();
    let mut main = Lines::main(TEAM);
    main.person(0).answer(1_000).request(2_000, "m2", "model-z", TOKENS).answer(3_000);
    place.folder.write(&main);
    // Without a table: one line says how to give one, and it is no error.
    let none = place.run("list");
    assert_eq!(none.code, Some(0));
    assert!(none.err.starts_with("cc-past: ") && none.err.contains("--prices FILE"), "{none:?}");
    assert_eq!(none.err.lines().count(), 1);
    assert!(none.out.contains("unknown\nwithout a price: claude-opus-5-6, model-z\n"), "{none:?}");
    assert_eq!(serde_json::from_str::<Value>(&place.run("list --json").out).unwrap()["cost_usd"], Value::Null);
    assert!(place.run("cost").out.lines().nth(2).unwrap().ends_with("unknown"));

    // That of the lab, and another one that somebody says.
    std::fs::write(place.at("prices.toml"), PRICES).unwrap();
    std::fs::write(place.at("mine.toml"), "[claude-opus-5-6]\ninput = 0\noutput = 5000\ncache_read = 0\n").unwrap();
    for command in ["list", "show 5f3c", "cost", "compare 5f3c 5f3c"] {
        let text = place.text(command);
        assert!(text.contains("at least $0.0167"), "{text}");
        assert!(text.contains("without a price: model-z\n"), "{text}");
    }
    assert!(place.text("compare 5f3c 5f3c").contains("at least $0.0167     unknown\n"));
    let mine = place.text("list --prices @mine.toml");
    assert!(mine.contains("unknown\n") && mine.contains("without a price: claude-opus-5-6, model-z"), "{mine}");

    // A broken one is an error, whoever says it.
    std::fs::write(place.at("mine.toml"), "[m]\ninput = -1.0\n").unwrap();
    could_not(&place.run("list --prices @mine.toml"), "cc-past: the table of prices could not be read");
    could_not(&place.run("list --prices @gone.toml"), "it is not there");
    std::fs::rename(place.at("mine.toml"), place.at("prices.toml")).unwrap();
    could_not(&place.run("cost"), "cc-past: `prices.toml` of the lab: the table of prices could not be read");
}

#[test]
fn a_filter_is_understood_on_both_sides_of_the_command() {
    let place = Place::new();
    for (id, name, begin) in [("aaaa", "shop", 0), ("bbbb", "Shop-Web", 86_400_000), ("cccc", "docs", 172_800_000)] {
        let mut lines = Lines::main(&format!("{id}0000-1")).working_in(&format!("/home/SECRET-ana/{name}"));
        lines.person(begin).answer(begin + 10_000);
        place.folder.write(&lines);
    }
    assert_eq!(place.listed("list"), ["cccc", "bbbb", "aaaa"]);
    for (filter, expected) in [
        ("--project SHOP", &["bbbb", "aaaa"][..]),
        ("--limit 2", &["cccc", "bbbb"]),
        ("--since 2026-12-02", &["cccc", "bbbb"]),
        ("--until 2026-12-02", &["bbbb", "aaaa"]),
        ("--since 2026-12-02 --until 2026-12-02", &["bbbb"]),
        ("--since 2026-12-02T10:00:11Z", &["cccc"]),
        ("--project shop --limit 1", &["bbbb"]),
    ] {
        assert_eq!(place.listed(&format!("list {filter}")), expected, "{filter}");
        assert_eq!(place.listed(&format!("{filter} list")), expected, "{filter}");
        for words in [format!("cost {filter} --by project --json"), format!("--json --by project {filter} cost")] {
            assert_eq!(place.run(&words).out.lines().count(), expected.len(), "{words}");
        }
    }
    // Nothing to show is an answer too.
    for words in ["list --project nothing", "cost --project nothing", "list --limit 0"] {
        let none = place.run(words);
        assert_eq!((none.code, none.out.as_str()), (Some(0), ""), "{none:?}");
        assert!(none.err.ends_with(" is like that\n") && none.err.lines().count() == 1, "{none:?}");
    }
    // An option that has nothing to do with the command is not passed over.
    could_not(&place.run("show aaaa --limit 3"), "--limit are for `list` and `cost`");
    could_not(&place.run("page aaaa --out @page.html --json"), "--json is not for `page`");
}

#[test]
fn hours_and_days_are_those_of_the_zone_of_the_computer() {
    let place = Place::new();
    let mut main = Lines::main(TEAM);
    // The second answer is one minute before midnight in Greenwich.
    main.person(0).answer(1_000).person(50_280_000).answer(50_340_000);
    place.folder.write(&main);
    std::fs::write(place.at("prices.toml"), PRICES).unwrap();
    let there = |zone: &str, words: &str| said(place.command(words).env("TZ", zone)).out;
    let east = "<+02>-2";
    assert!(there("UTC", "list").contains("\n2026-12-01 10:00  "));
    assert!(there(east, "list").contains("\n2026-12-01 12:00  "));
    assert!(there(east, "show 5f3c").contains("began           2026-12-01 12:00:00 +02\n"));
    // Not all of it is of one day there, so each hour has its own.
    assert!(there("UTC", "show 5f3c").contains("  2  23:58:00  "));
    assert!(there(east, "show 5f3c").contains("  2  2026-12-02 01:58:00  "));
    let days = |zone| there(zone, "cost").lines().filter(|line| line.starts_with("2026")).count();
    assert_eq!((days("UTC"), days(east)), (1, 2));
    let since = |zone| there(zone, "list --since 2026-12-02").lines().count();
    assert_eq!((since("UTC"), since(east)), (0, 2));
    // In JSON they are always those of Greenwich.
    assert!(there(east, "list --json").contains(r#""started":"2026-12-01T10:00:00.000Z""#));
    // Nobody makes up a zone in silence.
    let lost = said(place.command("list").env("TZ", "Nowhere/Bad"));
    assert!(lost.out.contains("\n2026-12-01 10:00  ") && lost.err.contains("those of UTC"), "{lost:?}");
}

#[test]
fn a_session_is_said_with_as_much_of_its_id_as_only_it_has() {
    let place = Place::new();
    std::fs::write(place.at("prices.toml"), PRICES).unwrap();
    let ids = ["0be4d2a9-0000-4000-8000-0000000000e3", "0be4d2a9-0100-4000-8000-0000000000e4", "0be5"];
    for (nth, id) in ids.iter().enumerate() {
        let mut lines = Lines::main(id);
        lines.person(nth as i64).answer(1_000);
        place.folder.write(&lines);
    }
    let list = place.text("list");
    let said: Vec<&str> = list.lines().skip(1).map(|line| line.split_whitespace().nth(2).unwrap()).collect();
    assert_eq!(said, ["0be5", "0be4d2a9-01", "0be4d2a9-00"]);
    for (id, short) in ids.iter().rev().zip(said) {
        assert_eq!(place.json(&format!("show {short}"))[0]["session"], **id);
    }
    let several = place.run("show 0be4");
    could_not(&several, "cc-past: 2 sessions have an id that begins with 0be4: ");
    assert!(several.err.contains(ids[0]) && several.err.contains(ids[1]) && !several.err.contains("0be5"));
    could_not(&place.run("compare 0be5 7"), "no session has an id that begins with 7");
    could_not(&place.run("page 0be4 --out @page.html"), "2 sessions");
    assert!(!place.at("page.html").exists());
}

#[test]
fn what_cannot_be_done_ends_with_2() {
    let place = Place::full();
    for (words, why) in [
        ("list --since yesterday", "cc-past: --since: this is not a date"),
        ("cost --until 2026-13-01", "cc-past: --until: this is not a date"),
        ("list --limit few", "--limit <N>"),
        ("cost --by week", "possible values: day, project, model, agent"),
        ("show", "<SESSION>"),
        ("lst", "'lst'"),
        ("page 5f3c", "cc-past: say where to write the page: --out FILE"),
    ] {
        could_not(&place.run(words), why);
    }
    let elsewhere = |folder: &Path| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cc-past"));
        said(command.args(["list", "--from"]).arg(folder).env("CC_LAB_HOME", place.top.path()))
    };
    could_not(
        &elsewhere(&place.at("gone")),
        "cc-past: the folder of the sessions could not be read: it is not there\n",
    );
    could_not(&elsewhere(&place.at("prices.toml")), "it is not a folder");
    let help = place.run("--help");
    assert!(help.code == Some(0) && help.out.contains("--no-names"), "{help:?}");
    // In a session where nobody has worked there is nothing.
    let mut silent = Lines::main("dddd");
    silent.person(0);
    place.folder.write(&silent);
    could_not(&place.run("show dddd"), "cc-past: there is nothing in the session dddd yet");
}

#[test]
fn without_a_folder_it_is_that_of_claude_code() {
    let place = Place::full();
    let without = |name: &str, value: PathBuf| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cc-past"));
        said(command.arg("list").env_clear().env("CC_LAB_HOME", place.top.path()).env(name, value))
    };
    std::fs::create_dir_all(place.at("home/.claude")).unwrap();
    std::os::unix::fs::symlink(place.folder.path(), place.at("home/.claude/projects")).unwrap();
    for found in [without("HOME", place.at("home")), without("CLAUDE_CONFIG_DIR", place.at("home/.claude"))] {
        assert_eq!((found.code, found.out.lines().count()), (Some(0), 3), "{found:?}");
    }
    could_not(&without("HOME", place.at("gone")), "it is not there: say another one with --from FOLDER");
    could_not(&without("NOTHING", place.at("gone")), "nobody knows where Claude Code is on this computer");
}

#[test]
fn an_empty_answer_says_why_and_nothing_of_prices() {
    let place = Place::new();
    background(&place.folder, BACK);
    std::fs::create_dir_all(place.at("home/.claude/projects")).unwrap();
    let project = std::fs::read_dir(place.folder.path()).unwrap().next().unwrap().unwrap().path();
    let run = |words: &[&str], from: &[PathBuf]| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cc-past"));
        command.env_clear().env("HOME", place.at("home")).env("CC_LAB_HOME", place.top.path());
        said(command.env("TZ", "UTC").args(words).args(from))
    };
    for (command, what) in [("list", "session"), ("cost", "request")] {
        let none = run(&[command], &[]);
        assert_eq!((none.code, none.out.as_str()), (Some(0), ""), "{none:?}");
        assert_eq!(none.err, format!("cc-past: there is no {what} yet\n"));
        // The folder above the right one, and one of those in it.
        for folder in [place.at("home/.claude"), project.clone()] {
            let other = run(&[command, "--from"], &[folder]);
            assert_eq!((other.code, other.out.as_str()), (Some(0), ""), "{other:?}");
            let expected = format!(
                "cc-past: there is no {what} in that folder: it has to be one like `projects` of Claude Code, which has a \
                 folder for each place of work\n"
            );
            assert_eq!(other.err, expected);
        }
    }
}

#[test]
fn whoever_closes_the_pipe_has_had_enough() {
    let place = Place::new();
    background(&place.folder, BACK);
    let closed = || {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        Stdio::from(writer)
    };
    for words in ["list", "show 77aa", "cost --json", "compare 77aa 77aa"] {
        // Without prices there is something to say on standard error too.
        let half = place.command(words).stdout(closed()).output().unwrap();
        assert_eq!(half.status.code(), Some(0), "{words}: {half:?}");
        let none = place.command(words).stdout(closed()).stderr(closed()).status().unwrap();
        assert_eq!(none.code(), Some(0), "{words}");
    }
    let wrong = place.command("show nothing").stderr(closed()).status().unwrap();
    assert_eq!(wrong.code(), Some(2));
}

/// Every file and folder: its size, when it was written, and what is in it.
fn picture(folder: &Path, all: &mut BTreeMap<PathBuf, (u64, SystemTime, Vec<u8>)>) {
    for path in std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()) {
        let about = std::fs::symlink_metadata(&path).unwrap();
        if about.is_dir() {
            picture(&path, all);
        }
        let content = if about.is_file() { std::fs::read(&path).unwrap() } else { Vec::new() };
        all.insert(path, (about.len(), about.modified().unwrap(), content));
    }
}

#[test]
fn no_command_changes_anything_in_the_folder() {
    let place = Place::full();
    let look = || {
        let mut all = BTreeMap::new();
        picture(place.folder.path(), &mut all);
        all.insert(PathBuf::new(), (0, place.folder.path().metadata().unwrap().modified().unwrap(), Vec::new()));
        all
    };
    let project = std::fs::read_dir(place.folder.path()).unwrap().next().unwrap().unwrap();
    std::os::unix::fs::symlink(place.folder.path(), place.at("link")).unwrap();
    std::os::unix::fs::symlink(project.path().join(TEAM), place.at("deep")).unwrap();
    let before = look();
    assert!(before.len() > 12);
    let words = ["list", "show 5f3c", "cost", "compare 5f3c 77aa", "list --json --no-names", "page 5f3c --out @p.html"];
    for words in words {
        assert_eq!(place.run(words).code, Some(0), "{words}");
    }
    // Nor does a page go in there, whatever its place is called.
    let name = place.folder.path().file_name().unwrap().to_str().unwrap();
    let mut inside = vec!["@link/page.html".to_owned(), "@deep/new/page.html".into(), "@new/../link/page.html".into()];
    inside.extend(
        [place.folder.path().join("page.html"), project.path().join("page.html")]
            .map(|path| path.display().to_string()),
    );
    inside.push(format!("{}/../{name}/page.html", place.folder.path().display()));
    for file in inside {
        could_not(&place.run(&format!("page 5f3c --out {file}")), "that one is only read");
    }
    could_not(&place.run("page 5f3c --out @link"), "there is a folder with that name");
    assert!(place.at("link").is_symlink() && !place.at("new").exists());
    assert_eq!(look(), before);
}

#[test]
fn a_page_is_written_whole_or_not_at_all() {
    let place = Place::full();
    std::fs::write(place.at("page.html"), "the one of before").unwrap();
    could_not(&place.run("page nothing --out @page.html"), "no session has an id that begins with nothing");
    assert_eq!(std::fs::read_to_string(place.at("page.html")).unwrap(), "the one of before");
    let text = place.text("page 5f3c --out @page.html");
    let html = std::fs::read_to_string(place.at("page.html")).unwrap();
    assert!(html.to_lowercase().starts_with("<!doctype html>"), "{html}");
    let size = lab_core::say::bytes(html.len() as f64);
    assert_eq!(text, format!("the page of the session 5f3c0a1e is written: {size}\n"));
    // Its folder is made if it is not there, and nothing else stays next to it.
    place.text("page 5f3c --out @one/two/page.html");
    assert_eq!(std::fs::read(place.at("one/two/page.html")).unwrap(), html.as_bytes());
    assert_eq!(std::fs::read_dir(place.at("one/two")).unwrap().count(), 1);
    could_not(&place.run("page 5f3c --out @page.html/page.html"), "a file is where its folder should be");
}

#[test]
fn what_could_not_be_read_is_said_next_to_the_answer() {
    let place = Place::full();
    let mut main = Lines::main("eeee0000-1");
    main.person(0).raw("half of a SECRET").answer(1_000).raw("SECRET").answer(2_000);
    let mut agent = Lines::agent("eeee0000-1", "a1");
    agent.errand(500).answer(900);
    place.folder.write(&main);
    place.folder.write(&agent);
    place.folder.meta(&agent, "SECRET");
    let list = place.run("list");
    assert!(list.out.ends_with("\nleft out: 2 broken lines of 1 session\n"), "{list:?}");
    assert!(list.err.starts_with("cc-past: the name of the agent a1 of the session eeee0000-1 could not be read"));
    let show = place.run("show eeee");
    assert!(show.out.contains("  left out        2 broken lines, 1 unread file\n"), "{show:?}");
    assert!(show.out.contains("\n    a1   unknown  10:00:00  "), "{show:?}");
    assert!(show.out.contains("nobody knows who launched one of them, and it is below the main one"), "{show:?}");
}

#[test]
fn agents_that_are_called_the_same_can_be_told_apart() {
    let place = Place::full();
    let mut main = Lines::main("ffff");
    main.person(0).uses(1_000, &[("t1", "Bash"), ("t2", "Read")]).result(1_500, "t1").answer(90_000);
    place.folder.write(&main);
    // Two of them say that they launched each other, and a long name has its end in the page.
    let long = "Find out why the cart forgets what is in it when somebody comes back";
    for (id, name, above) in [("a1", "Look", "b2"), ("b2", "Look", "a1"), ("c3", long, "b2")] {
        let mut agent = Lines::agent("ffff", id);
        agent.errand(2_000).answer(3_000);
        place.folder.agent(&agent, &meta_below("Explore", name, "t9", above));
    }
    let mut silent = Lines::agent("ffff", "d4");
    silent.errand(4_000);
    place.folder.agent(&silent, &meta("Explore", "Say nothing", "t8"));
    let show = place.text("show ffff");
    let names: Vec<&str> =
        show.lines().filter_map(|line| line.split_once("  Explore  ")).map(|(name, _)| name.trim_end()).collect();
    let cut = "      Find out why the cart forgets what is in…";
    assert_eq!(names, ["    Look (a1)", "    Look (b2)", cut, "    Say nothing"]);
    assert!(show.contains("nobody knows who launched 2 of them"), "{show}");
    assert!(show.contains("  not seen    0 ms  "), "{show}");
    // A call without a result has no time.
    let read = show.lines().find(|line| line.starts_with("  Read ")).unwrap();
    assert_eq!(read.split_whitespace().collect::<Vec<_>>(), ["Read", "1", "0", "1", "unknown", "unknown"]);
}

#[test]
fn with_numbers_in_place_of_names_it_can_be_shown() {
    let place = Place::full();
    let show = place.text("--no-names show 5f3c");
    for part in
        ["project         project 1\n", "    agent 1    general-purpose  ", "      agent 3  type 1  ", "  Agent  "]
    {
        assert!(show.contains(part), "{part} is not in {show}");
    }
    for words in ["list", "show 5f3c", "cost --by project", "cost --by agent", "compare 5f3c 77aa"] {
        for json in ["", " --json"] {
            let says = place.text(&format!("{words} --no-names{json}"));
            for name in ["shop", "slow test", "documents", "links", "Mend"] {
                assert!(!says.contains(name), "{name} is in {says}");
            }
        }
    }
}
