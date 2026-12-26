//! What `cc-past show` says in a terminal, for sessions that are written by hand.

mod common;

use cc_past::json::{ByAgent, ByRound, ByTool, Cost, Listed, PathPiece, Shown, Utc};
use cc_past::model::{Unread, Which};
use cc_past::say::{Priced, Voice};
use cc_past::text::show::doc;
use cc_report::Style;
use common::{at, shown};
use jiff::tz::TimeZone;
use std::io::ErrorKind;

fn voice() -> Voice {
    Voice { names: true, zone: TimeZone::UTC, letters: 8, prices: Priced::File }
}

/// Whatever it says, it fits in a terminal and has no more than twenty rows below the names of the columns.
fn said(shown: &Shown, voice: &Voice) -> String {
    let text = doc(shown, voice).write(Style::Terminal);
    let mut rows = 0;
    for line in text.lines() {
        assert!(line.chars().count() <= 100, "{} letters: {line}", line.chars().count());
        // A table ends where there is nothing.
        rows = if line.is_empty() || line.starts_with("---") { 0 } else { rows + 1 };
        assert!(rows <= 21, "{text}");
    }
    text
}

/// The lines of a section, without its name.
fn section<'a>(text: &'a str, name: &str) -> Vec<&'a str> {
    let lines: Vec<&str> = text.lines().collect();
    let at = lines.iter().position(|line| *line == name).unwrap_or_else(|| panic!("there is no {name} in {text}"));
    let rest = &lines[at + 2..];
    let end = rest.iter().position(|line| line.starts_with("---")).map_or(rest.len(), |next| next - 1);
    rest[..end].to_vec()
}

#[test]
fn a_session_in_a_terminal() {
    let expected = "\
Session 5f3c2a1b of shop
========================
- began: 2026-12-01 10:00:00, and ended 10:17:40
- elapsed: 17m 40s
- working: 4m 20s, 24.5% of it
- waiting: 13m 20s, when no agent worked
- agents: 4 and the main one, at most 3 at once
- requests: 17
- tokens: 940,160 read, 91.5% of them from the cache, and 13,000 written
- cost: $0.7475+

- +: at least that much
- claude-mystery-1 has no price: see --prices

Rounds
------
round  began     working  waiting  requests      cost
    1  10:00:00   3m 20s  13m 20s        13   $0.6475
    2  10:16:40   1m 00s                  4  $0.1000+

Agents
------
#  agent                           by       began  working    path     read  written     cost
   main                                     10:00   3m 20s  2m 00s  640,060    6,000  $0.4702
1    Look for the slow test        main     10:00     50 s    50 s  102,030    3,000  $0.0691
2    Rewrite the discounts         main     10:01   1m 30s    30 s  140,040    2,500  $0.1742
3      Write the cases that nobo…  2        10:01   1m 00s  1m 00s   48,020    1,000  $0.0340
4  agent a4e5f6                    unknown  10:16     40 s           10,010      500  unknown

- an agent also works while it waits for one of its own: these add up to more than the session

Who the end waited for
----------------------
from        time  #  agent
10:00:00    10 s     main
10:00:10    50 s  1  Look for the slow test
10:01:00    10 s     main
10:01:10    10 s  2  Rewrite the discounts
10:01:20  1m 00s  3  Write the cases that nobody tests
10:02:20    20 s  2  Rewrite the discounts
10:02:40    40 s     main
10:16:40  1m 00s     main

- together, the 4m 20s of work: `path` in the table above adds it up by agent

Tools
-----
tool                      calls  failed  unfinished   total  longest
Agent                         4       0           0  2m 31s   1m 00s
Bash                          5       1           1    42 s     20 s
mcp__browser__screenshot      2       0           0     3 s    1.8 s
Read                          7       0           0   1.4 s   400 ms

- `Agent` is the time of the agents that somebody waited for
- what is unfinished has no result, and so no time
- the time of a tool has in it the wait for a permission, or for your answer
- tools run at once too: these times do not add up to anything of the session

How many agents worked at once
------------------------------
agents     time  share
     0  13m 20s  75.5%
     1   1m 40s   9.4%
     2   2m 20s  13.2%
     3     20 s   1.9%
";
    let text = said(&shown(), &voice());
    assert!(text == expected, "{text}");

    // With numbers in the place of the names, as `--no-names` leaves them.
    let mut shown = shown();
    shown.whole.project = Some("7".to_owned());
    for one in &mut shown.by_agent[1..] {
        one.name = Some(one.number.to_string());
    }
    let text = said(&shown, &Voice { names: false, ..voice() });
    assert!(text.starts_with("Session 5f3c2a1b of project 7\n"), "{text}");
    assert!(section(&text, "Agents")[4].starts_with("3      agent 3  2 "), "{text}");
    assert!(section(&text, "Who the end waited for")[2].ends_with("  1  agent 1"), "{text}");
}

/// Nobody can read one of the files of a session, or a folder of it.
fn unread(one: &mut Shown, what: Which) {
    let session = one.whole.session.clone();
    one.whole.unread.push(Unread { session, what, why: ErrorKind::PermissionDenied });
}

/// The words of a line, however far they are from each other.
fn words(line: &str) -> String {
    line.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn what_is_missing_is_said_beside_the_cost() {
    // A model without a price is in the first test. Here all have one, and nobody can read the files of two agents: of the
    // first we have the beginning, and of the other nothing.
    let mut one = shown();
    let known = Cost { cost_usd: Some(0.7475), cost_known_usd: 0.7475, no_price: Vec::new() };
    one.whole.cost = known;
    one.whole.broken_lines = 3;
    one.by_round[1].cost = Cost { cost_usd: Some(0.1), cost_known_usd: 0.1, no_price: Vec::new() };
    for (at, id) in [(1, "a1b2c3"), (4, "a4e5f6")] {
        unread(&mut one, Which::Agent(id.to_owned()));
        one.by_agent[at].unread = true;
        one.by_agent[at].cost.cost_usd = None;
    }
    let nothing = ByAgent {
        agent: "a4e5f6".to_owned(),
        number: 4,
        parent: Some("a0a0a0a0a0a0".to_owned()),
        unread: true,
        ..ByAgent::default()
    };
    one.by_agent[4] = nothing;
    let text = said(&one, &voice());
    let about = "- cost: $0.7475+\n\n\
                 - +: at least that much\n\
                 - 2 files cannot be read, and what they say is not counted\n\
                 - 3 broken lines, not counted\n\n";
    assert!(text.contains(about), "{text}");
    let agents = section(&text, "Agents");
    let first = "1 Look for the slow test main 10:00 50 s+ 50 s+ 102,030+ 3,000+ $0.0691+";
    assert_eq!(words(agents[2]), first);
    // It is no zero, and whoever launched it is not in the session. Nobody knows when it began, nor whether the end waited
    // for it.
    assert_eq!(words(agents[5]), "4 agent a4e5f6 a0a0a0a… unknown unknown unknown unknown unknown unknown");
    // Of which round the work and the requests are that nobody could read, nobody knows either.
    let rounds = section(&text, "Rounds");
    assert_eq!(words(rounds[1]), "1 10:00:00 3m 20s+ 13m 20s 13+ $0.6475+");
    assert_eq!(words(rounds[2]), "2 10:16:40 1m 00s+ 4+ $0.1000+");
    assert_eq!(rounds[4], "- waiting is when no agent that can be read worked");

    // Without any prices, it says what to do.
    let mut one = shown();
    let models = vec!["claude-mystery-1".to_owned(), "claude-opus-5-6".to_owned()];
    one.whole.cost = Cost { cost_usd: None, cost_known_usd: 0.0, no_price: models };
    one.by_agent.iter_mut().for_each(|one| one.cost = Cost { cost_usd: None, ..Cost::default() });
    let text = said(&one, &Voice { prices: Priced::Nowhere, ..voice() });
    assert!(
        text.contains("- cost: unknown\n\n- there are no prices, so nobody knows what it cost: --prices says"),
        "{text}"
    );
    assert!(section(&text, "Agents")[1..6].iter().all(|line| line.ends_with(" unknown")), "{text}");
    // And if a file cannot be read, it says what the `+` of the other numbers is.
    unread(&mut one, Which::Agents);
    let text = said(&one, &Voice { prices: Priced::Nowhere, ..voice() });
    assert!(text.contains("- cost: unknown\n\n- +: at least that much\n- there are no prices"), "{text}");
}

/// Each of these lines is in the text, and none of the others.
fn has(text: &str, lines: &[&str], not: &[&str]) {
    for line in lines {
        assert!(text.contains(&format!("\n{line}\n")), "there is no {line:?} in {text}");
    }
    for part in not {
        assert!(!text.contains(part), "there is {part:?} in {text}");
    }
}

#[test]
fn without_the_main_file_nobody_knows_what_the_person_did() {
    // Of the first one, all that its agents say.
    let mut one = shown();
    one.by_agent[0] = ByAgent { agent: "main".to_owned(), unread: true, ..ByAgent::default() };
    one.path.retain(|piece| piece.agent != "main");
    one.by_round.clear();
    one.whole = Listed {
        started: at(10.0),
        ended: at(1050.0),
        elapsed_ms: 1_040_000,
        working_ms: 180_000,
        waiting_ms: 860_000,
        rounds: 0,
        ..one.whole
    };
    unread(&mut one, Which::Main);
    let text = said(&one, &voice());
    let lines = [
        "- elapsed: 17m 20s+",
        "- working: 3m 00s+",
        "- waiting: unknown",
        "- agents: 4 and the main one, at least 3 at once",
        "- requests: 17+",
        "- tokens: 940,160+ read, 91.5% of them from the cache, and 13,000+ written",
        "- 1 file cannot be read, and what it says is not counted",
        "- 3m 00s+ of work and 17+ requests are of unknown rounds: the main file cannot be read",
        "- together, the 3m 00s+ of work: `path` in the table above adds it up by agent",
    ];
    has(&text, &lines, &["never", "did not write", "$0.00", " 0 ms", "when no agent"]);
    let agents = section(&text, "Agents");
    assert_eq!(words(agents[1]), "main unknown unknown unknown unknown unknown unknown");
    // All of the others are below it, so the end may have waited for any of them.
    assert_eq!(words(agents[2]), "1 Look for the slow test main 10:00 50 s 50 s 102,030 3,000 $0.0691");
    assert_eq!(words(agents[5]), "4 agent a4e5f6 unknown 10:16 40 s unknown 10,010 500 unknown");
    // What is below a table of numbers that do not have a `+`.
    let only = "- this is only of the files that can be read";
    assert_eq!(text.matches(only).count(), 2, "{text}");

    // Of this one, its beginning. After that the person can have written again.
    let mut one = shown();
    one.by_agent[0].unread = true;
    one.by_agent[0].cost.cost_usd = None;
    unread(&mut one, Which::Main);
    let text = said(&one, &voice());
    let lines = [
        "- waiting: 13m 20s, when no agent that can be read worked",
        "- the main file cannot be read to its end, so the last round may be several",
    ];
    has(&text, &lines, &["never", "no round"]);
    assert_eq!(words(section(&text, "Rounds")[2]), "2 10:16:40 1m 00s+ unknown 4+ $0.1000+");
    assert_eq!(words(section(&text, "Agents")[1]), "main 10:00 3m 20s+ 2m 00s+ 640,060+ 6,000+ $0.4702+");
    one.whole.waiting_ms = 0;
    has(&said(&one, &voice()), &["- waiting: unknown"], &["never"]);
}

#[test]
fn a_folder_that_nobody_could_read_is_not_a_session_without_agents() {
    let all = shown();
    let mut one = Shown {
        whole: Listed { agents: 0, waiting_ms: 0, most_at_once: 1, ..all.whole.clone() },
        by_agent: all.by_agent[..1].to_vec(),
        by_round: all.by_round[..1].to_vec(),
        ..all
    };
    unread(&mut one, Which::Agents);
    let text = said(&one, &voice());
    // The main one was read, so the person did not go away. The others can have worked at any moment.
    has(&text, &["- agents: unknown", "- waiting: never", "- requests: 17+"], &["only the main one", "at once\n- "]);
    assert!(!section(&text, "Who the end waited for").is_empty());
    assert!(!section(&text, "How many agents worked at once").is_empty());

    let mut one = shown();
    one.by_agent[4].parent = Some("a0a0a0".to_owned());
    let path = |one: &Shown| words(section(&said(one, &voice()), "Agents")[5]);
    assert_eq!(path(&one), "4 agent a4e5f6 a0a0a0 10:16 40 s 10,010 500 unknown");
    unread(&mut one, Which::Agents);
    has(&said(&one, &voice()), &["- agents: 4+ and the main one, at least 3 at once"], &["at most"]);
    // Whoever launched this one can be in that folder.
    assert_eq!(path(&one), "4 agent a4e5f6 a0a0a0 10:16 40 s unknown 10,010 500 unknown");
}

#[test]
fn nobody_knows_whether_the_end_waited_for_whom_nobody_could_read() {
    let mut one = shown();
    one.by_agent[2].unread = true;
    one.by_agent[2].cost.cost_usd = None;
    one.by_agent[3].path_ms = 0;
    unread(&mut one, Which::Agent("a2c3d4".to_owned()));
    let agents = |one: &Shown| section(&said(one, &voice()), "Agents")[3..6].iter().map(|line| words(line)).collect();
    let rows: Vec<String> = agents(&one);
    assert_eq!(rows[0], "2 Rewrite the discounts main 10:01 1m 30s+ 30 s+ 140,040+ 2,500+ $0.1742+");
    // This one was read, but whoever launched it was not, and could be waiting for it.
    assert_eq!(rows[1], "3 Write the cases that nobody tests 2 10:01 1m 00s unknown 48,020 1,000 $0.0340");
    // This one has nobody above whom we do not know.
    assert_eq!(rows[2], "4 agent a4e5f6 unknown 10:16 40 s 10,010 500 unknown");
    one.by_agent[2].path_ms = 0;
    let rows: Vec<String> = agents(&one);
    assert_eq!(rows[0], "2 Rewrite the discounts main 10:01 1m 30s+ unknown 140,040+ 2,500+ $0.1742+");
}

#[test]
fn more_than_twenty_rows_are_counted_and_not_shown() {
    let mut one = shown();
    let (main, some) = (one.by_agent[0].clone(), one.by_agent[1].clone());
    let long = |n: usize| 1000 * (1 + (n as u64 * 37) % 150);
    let below = |n: usize| ByAgent {
        agent: format!("b{n}"),
        number: n,
        name: Some(format!("Look into the part {n} of a very long list of things to do")),
        parent: Some(if n.is_multiple_of(3) { format!("b{}", n - 1) } else { "main".to_owned() }),
        started: Some(Utc(at(0.0).0 + 1000 * n as u64)),
        working_ms: long(n),
        cost: Cost { cost_usd: Some(0.5), cost_known_usd: 0.5, no_price: Vec::new() },
        ..some.clone()
    };
    one.by_agent = [main].into_iter().chain((1..=150).map(below)).collect();
    one.whole.agents = 150;
    let round = one.by_round[0].clone();
    one.by_round = (1..=200).map(|n| ByRound { n, working_ms: 1000 * n as u64, ..round.clone() }).collect();
    one.path =
        (1..=100).map(|n| PathPiece { agent: format!("b{n}"), started: at(n as f64), ms: 1000 * n as u64 }).collect();
    let tool = |n: u64| ByTool {
        tool: format!("Tool{n}"),
        calls: 1,
        total_ms: 9000 - n,
        longest_ms: 9000 - n,
        ..ByTool::default()
    };
    one.by_tool = (1..=21).map(tool).collect();
    one.at_once.ms = (0..=30).map(|n| (n, 1000 * n as u64)).collect();

    let text = said(&one, &voice());
    let agents = section(&text, "Agents");
    // The main one worked 200 s, and is the first. The others are the 19 that worked most, in the order that they had.
    let shown: Vec<usize> = agents[2..21].iter().map(|line| line[..3].trim().parse().unwrap()).collect();
    let mut most: Vec<usize> = (1..=150).collect();
    most.sort_by_key(|n| std::cmp::Reverse(long(*n)));
    most.truncate(19);
    most.sort_unstable();
    assert_eq!(shown, most, "{text}");
    assert!(agents[1].starts_with("     main "), "{text}");
    // Those that are missing would be above some, so nobody goes to the right.
    assert!(agents[2..21].iter().all(|line| line[5..].starts_with("Look ")), "{text}");
    let rest = "- and 131 agents that worked less, for $65.50: --json and `cc-past page` have them all";
    assert_eq!(agents[22], rest);

    let rounds = section(&text, "Rounds");
    assert!(rounds[1].starts_with("  181 ") && rounds[20].starts_with("  200 "), "{text}");
    assert!(rounds[22].starts_with("- and 180 rounds that worked less, for $116.55: "), "{text}");
    let path = section(&text, "Who the end waited for");
    assert!(path[1].contains("  81  ") && path[20].contains("  100  "), "{text}");
    // From 1 to 80 seconds are 3,240.
    assert_eq!(path[22], "- and 80 shorter pieces, 54m 00s in all");
    assert!(text.contains("- and 1 tool that took less: --json has them all\n"), "{text}");
    // From 1 to 10 seconds, and the 0 is nothing.
    assert!(text.contains("- and other numbers of agents, 55 s in all: --json has them\n"), "{text}");
    let at_once = section(&text, "How many agents worked at once");
    assert!(at_once[1].starts_with("    11  ") && at_once[20].starts_with("    30  "), "{text}");

    // If nobody could read one of those that are not here, what they cost is at least that.
    let gone = (1..=150).find(|n| !shown.contains(n)).unwrap();
    one.by_agent[gone].unread = true;
    unread(&mut one, Which::Agent(format!("b{gone}")));
    let text = said(&one, &voice());
    let rest = "- and 131 agents that worked less, for $65.50+: --json and `cc-past page` have them all";
    assert_eq!(section(&text, "Agents")[22], rest);
}

#[test]
fn no_name_and_no_family_makes_a_table_wider() {
    let mut one = shown();
    let first = one.by_agent[1].clone();
    // Ten agents, each one launched by the one before, and all with a very long name.
    let below = |n: usize| ByAgent {
        agent: format!("b{n}"),
        number: n,
        name: Some(format!("{n} {}", "a very long name ".repeat(20))),
        parent: Some(if n == 1 { "main".to_owned() } else { format!("b{}", n - 1) }),
        ..first.clone()
    };
    one.by_agent.truncate(1);
    one.by_agent.extend((1..=10).map(below));
    one.path = (1..=10).map(|n| PathPiece { agent: format!("b{n}"), started: at(n as f64), ms: 1000 }).collect();
    // `said` looks at how wide each line is.
    let text = said(&one, &voice());
    let agents = section(&text, "Agents");
    let far: Vec<usize> = (2..12).map(|at| agents[at][4..].find(|one| one != ' ').unwrap()).collect();
    assert_eq!(far, [2, 4, 6, 8, 8, 8, 8, 8, 8, 8], "{text}");
    assert!(section(&text, "Who the end waited for")[1..11].iter().all(|line| line.ends_with('…')), "{text}");
}

#[test]
fn nobody_waited_and_that_has_no_row() {
    let mut one = shown();
    one.at_once.ms.insert(0, 0);
    let text = said(&one, &voice());
    assert_eq!(section(&text, "How many agents worked at once")[1..].len(), 3, "{text}");
}

#[test]
fn a_session_alone_has_no_empty_tables() {
    let all = shown();
    let mut one = Shown {
        whole: Listed { agents: 0, waiting_ms: 0, most_at_once: 1, ..all.whole.clone() },
        by_agent: all.by_agent[..1].to_vec(),
        by_round: all.by_round[..1].to_vec(),
        by_tool: all.by_tool[1..].to_vec(),
        ..all
    };
    one.whole.working_ms = one.whole.elapsed_ms;
    let names = |text: &str| {
        let lines: Vec<&str> = text.lines().collect();
        let below = |at: &usize| lines[*at].starts_with("---");
        (0..lines.len()).filter(below).map(|at| lines[at - 1].to_owned()).collect::<Vec<_>>()
    };
    let text = said(&one, &voice());
    assert_eq!(names(&text), ["Rounds", "Agents", "Tools"]);
    assert!(text.contains("- working: 17m 40s, 100% of it\n- waiting: never\n- agents: only the main one\n"), "{text}");
    assert!(!text.contains("`Agent`") && !text.contains("an agent also works"), "{text}");

    // The person wrote, and nobody answered.
    let moment = |round: ByRound| ByRound { started: at(0.0), ended: at(0.0), ..round };
    let nobody = Shown {
        whole: Listed {
            session: "5f3c2a1b-1".to_owned(),
            started: at(0.0),
            ended: at(0.0),
            rounds: 1,
            cost: Cost { cost_usd: Some(0.0), ..Cost::default() },
            ..Listed::default()
        },
        by_round: vec![moment(ByRound {
            n: 1,
            cost: Cost { cost_usd: Some(0.0), ..Cost::default() },
            ..ByRound::default()
        })],
        by_agent: vec![ByAgent {
            agent: "main".to_owned(),
            cost: Cost { cost_usd: Some(0.0), ..Cost::default() },
            ..ByAgent::default()
        }],
        ..Shown::default()
    };
    let text = said(&nobody, &voice());
    assert_eq!(names(&text), ["Rounds", "Agents"]);
    let whole = "Session 5f3c2a1b of an unknown project\n\
                 ======================================\n\
                 - began: 2026-12-01 10:00:00, and ended 10:00:00\n\
                 - elapsed: 0 ms\n\
                 - working: 0 ms\n\
                 - waiting: never\n\
                 - agents: only the main one\n\
                 - requests: 0\n\
                 - tokens: 0 read and 0 written\n\
                 - cost: $0.00\n\n";
    assert!(text.starts_with(whole), "{text}");
}

#[test]
fn a_session_that_passes_midnight_says_the_day() {
    // Where it is five to midnight when it begins.
    let late = Voice { zone: TimeZone::posix("AAA-13:55").unwrap(), ..voice() };
    let text = said(&shown(), &late);
    assert!(text.contains("- began: 2026-12-01 23:55:00, and ended 12-02 00:12:40\n"), "{text}");
    assert!(section(&text, "Rounds")[2].starts_with("    2  12-02 00:11:40  "), "{text}");
    let agents = section(&text, "Agents");
    assert!(agents[1].contains("  12-01 23:55  ") && agents[5].contains("  12-02 00:11  "), "{text}");
    assert!(section(&text, "Who the end waited for")[8].starts_with("12-02 00:11:40  "), "{text}");

    // Also if only the end is of another day, or only what the person wrote after the end.
    let mut one = shown();
    one.by_round.truncate(1);
    assert!(section(&said(&one, &late), "Rounds")[1].starts_with("    1  12-01 23:55:00  "));
    let mut one = shown();
    one.by_round.push(ByRound { n: 3, started: at(50_400.0), ended: at(50_400.0), ..ByRound::default() });
    assert!(section(&said(&one, &voice()), "Rounds")[3].starts_with("    3  12-02 00:00:00  "));
    assert!(section(&said(&shown(), &voice()), "Rounds")[2].starts_with("    2  10:16:40  "));

    // A line of a broken clock can say any year.
    let mut one = shown();
    one.whole.ended = at(8000.0 * 365.0 * 86_400.0);
    let text = said(&one, &voice());
    assert!(
        text.contains("- began: 2026-12-01 10:00:00, and ended 10021-") || text.contains("and ended 9999-"),
        "{text}"
    );
}

#[test]
fn whoever_launched_each_other_is_there_once() {
    let mut one = shown();
    // The first two say that they launched each other, and the third one that it launched itself.
    one.by_agent[1].parent = Some("a2c3d4".to_owned());
    one.by_agent[2].parent = Some("a1b2c3".to_owned());
    one.by_agent[3].parent = Some("a3d4e5".to_owned());
    let text = said(&one, &voice());
    let numbers: Vec<&str> = section(&text, "Agents")[1..6].iter().map(|line| line[..1].trim()).collect();
    assert_eq!(numbers, ["", "4", "1", "2", "3"], "{text}");
}

#[test]
fn work_before_the_person_wrote_is_of_no_round() {
    let mut one = shown();
    one.by_round.remove(0);
    let last = |text: &str| section(text, "Rounds").iter().rev().find(|line| !line.is_empty()).unwrap().to_string();
    let why = "- 3m 20s of work and 13 requests are of no round: the person had not written yet";
    assert_eq!(last(&said(&one, &voice())), why);
    one.by_round.clear();
    let text = said(&one, &voice());
    assert_eq!(last(&text), "- 4m 20s of work and 17 requests are of no round: the person did not write");
    assert!(!last(&said(&shown(), &voice())).starts_with('-'));
}

#[test]
fn what_did_not_finish_has_no_time() {
    let mut one = shown();
    one.by_tool = vec![ByTool { tool: "a".repeat(200), calls: 2, unfinished: 2, ..ByTool::default() }];
    let text = said(&one, &voice());
    let tools = section(&text, "Tools");
    assert!(tools[1].starts_with("aaa") && tools[1].ends_with("…      2       0           2"), "{text}");
    assert!(!text.contains("`Agent` is"), "{text}");
}
