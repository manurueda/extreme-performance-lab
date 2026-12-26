//! The page of a session: that it asks nobody for anything, that its tables have all that its picture has, that no name
//! breaks it, and that it can be read. With `CC_REPORT_PICTURES=FOLDER` it leaves pictures there for a person to look at.
//!
//! `tests/pages` has three pages as they were when somebody looked at them, without their style. Whoever changes the page
//! writes them again with `CC_PAST_PAGES=write`, and what changed is in the commit.

use cc_past::answer::{AgentRow, AtOnce, Round, Shown, Step};
use cc_past::count::{self, Prices};
use cc_past::example::{self, DAY, at, resumed_shown};
use cc_past::facts::{Agent, Mark, Moment, Parent, Span, What};
use cc_past::page::page;
use cc_past::tell;
use jiff::tz::TimeZone;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// A tag of the page, with what is inside.
#[derive(Debug, Default)]
struct Tag {
    name: String,
    attributes: Vec<(String, String)>,
    inside: Vec<Inside>,
}

#[derive(Debug)]
enum Inside {
    Tag(Tag),
    Words(String),
}

impl Tag {
    /// The whole page. It fails if a tag is not closed where it should be, or if there is a loose `<`.
    #[track_caller]
    fn read(page: &str) -> Self {
        let mut open = vec![Self::default()];
        let mut rest = page.strip_prefix("<!doctype html>").expect("it begins like a page");
        while let Some(start) = rest.find('<') {
            open.last_mut().unwrap().inside.push(Inside::Words(words(&rest[..start])));
            let end = start + rest[start..].find('>').expect("each tag ends");
            let tag = &rest[start + 1..end];
            rest = &rest[end + 1..];
            if let Some(name) = tag.strip_prefix('/') {
                let done = open.pop().unwrap();
                assert_eq!(done.name, name, "this is closed, and another one was open");
                open.last_mut().expect("it was open").inside.push(Inside::Tag(done));
                continue;
            }
            let one = Self::open(tag.trim_end_matches('/'));
            if tag.ends_with('/') || ["meta", "link"].contains(&one.name.as_str()) {
                open.last_mut().unwrap().inside.push(Inside::Tag(one));
            } else {
                open.push(one);
            }
        }
        assert_eq!(open.len(), 1, "somebody did not close `{}`", open.last().unwrap().name);
        open.pop().unwrap()
    }

    fn open(tag: &str) -> Self {
        let (name, mut rest) = tag.split_once(' ').unwrap_or((tag, ""));
        assert!(name.chars().all(|one| one.is_ascii_alphanumeric()), "`{name}` is not a tag");
        let mut attributes = Vec::new();
        while !rest.trim().is_empty() {
            rest = rest.trim_start();
            let Some((name, value)) = rest.split_once("=\"").filter(|(name, _)| !name.contains(' ')) else {
                let (name, more) = rest.split_once(' ').unwrap_or((rest, ""));
                assert_eq!(name, "open", "it is the only one without a value");
                attributes.push((name.to_owned(), String::new()));
                rest = more;
                continue;
            };
            let (value, more) = value.split_once('"').expect("each value ends");
            attributes.push((name.to_owned(), value.to_owned()));
            rest = more;
        }
        Self { name: name.to_owned(), attributes, inside: Vec::new() }
    }

    fn get(&self, name: &str) -> &str {
        self.attributes.iter().find(|(one, _)| one == name).map_or("", |(_, value)| value)
    }

    /// Every tag, this one too, in the order of the page.
    fn all(&self) -> Vec<&Self> {
        let mut all = vec![self];
        for one in &self.inside {
            if let Inside::Tag(tag) = one {
                all.extend(tag.all());
            }
        }
        all
    }

    /// Those with this name, or with this class if it begins with a dot.
    fn find(&self, what: &str) -> Vec<&Self> {
        let is = |tag: &&Self| match what.strip_prefix('.') {
            Some(class) => tag.get("class").split(' ').any(|one| one == class),
            None => tag.name == what,
        };
        self.all().into_iter().filter(is).collect()
    }

    fn text(&self) -> String {
        let text = |one: &Inside| match one {
            Inside::Tag(tag) => tag.text(),
            Inside::Words(words) => words.clone(),
        };
        self.inside.iter().map(text).collect()
    }

    /// The cells of each row of the tables in here, without the names of the columns.
    fn rows(&self) -> Vec<Vec<String>> {
        let rows = self.find("tbody").into_iter().flat_map(|body| body.find("tr"));
        rows.map(|row| {
            let cells = row.all().into_iter().filter(|cell| ["th", "td"].contains(&cell.name.as_str()));
            cells.map(Self::text).collect()
        })
        .collect()
    }
}

fn words(text: &str) -> String {
    let known = [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&#58;", ":"), ("&amp;", "&")];
    known.iter().fold(text.to_owned(), |text, (from, to)| text.replace(from, to))
}

/// The example with what neither of the two has: waits that are too short for the picture, a message long after the end,
/// an agent that nobody saw work, a request without a time and files that nobody could read.
fn strange() -> Shown {
    let mut session = example::session();
    let person = What::Message { person: true };
    let marks = [(45_050, person), (45_100, What::Wrote), (45_160, person), (46_000, What::Wrote), (DAY, person)];
    let main = &mut session.agents[0];
    main.marks.extend(marks.map(|(ms, what)| Mark { at: at(ms), what }));
    main.marks.sort_by_key(|mark| mark.at);
    main.requests[0].at = at(-1_000);
    session.agents.push(Agent { id: Some("e5".to_owned()), parent: Parent::Nobody, ..Agent::default() });
    (session.broken_lines, session.unread_files) = (1, 2);
    count::show(&session, &Prices::parse(example::PRICES).unwrap())
}

/// 320 rounds, 75 agents of the main one, one more inside of each of those, and 15 000 pieces of `path`.
fn large() -> Shown {
    let mut shown = example::shown();
    let (model, cost) = (shown.by_agent[0].clone(), shown.by_round[0].cost.clone());
    let (mut main, mut others, mut path) = (Vec::new(), Vec::new(), Vec::new());
    shown.by_round.clear();
    let agent = |id: String, name: Option<&str>, parent: &str, spans: Vec<Span>| AgentRow {
        agent: id,
        name: name.map(str::to_owned),
        kind: Some("general-purpose".to_owned()),
        parent: Some(parent.to_owned()),
        started: spans.first().map(|span| span.start()),
        ended: spans.last().map(|span| span.end()),
        working_ms: spans.iter().map(|span| span.ms()).sum(),
        spans,
        ..model.clone()
    };
    let names = [Some("Look for the slow test"), None, Some("Read every place where a price is rounded, and say why")];
    for n in 0..320_i64 {
        let from = n * 56_000 + if n > 170 { 1_500_000 } else { 0 };
        let next = if n == 319 { from + 40_000 } else { from + if n == 170 { 1_556_000 } else { 56_000 } };
        let step = |agent: &str, started, ms| Step { agent: agent.to_owned(), started: at(started), ms };
        main.push(Span::new(at(from), at(from + 40_000)));
        let round = Round {
            n: n as usize + 1,
            started: at(from),
            ended: at(next),
            working_ms: 40_000,
            requests: 9,
            cost: cost.clone(),
        };
        shown.by_round.push(round);
        if n % 4 != 2 || others.len() == 150 {
            path.push(step("main", from, 40_000));
            continue;
        }
        let (one, inside) = (format!("a{n:03}"), format!("b{n:03}"));
        path.push(step("main", from, 1_000));
        let mut turns = Vec::new();
        for turn in 0..100 {
            let from = from + 1_000 + turn * 380;
            path.extend([step(&one, from, 180), step(&inside, from + 180, 200)]);
            turns.push(Span::new(at(from + 180), at(from + 380)));
        }
        path.push(step("main", from + 39_000, 1_000));
        let name = names[n as usize % 3];
        others.push(agent(one.clone(), name, "main", vec![Span::new(at(from + 1_000), at(from + 39_000))]));
        others.push(agent(inside, name, &one, turns));
    }
    let numbers = &mut shown.row.numbers;
    let ended = main.last().unwrap().end();
    (numbers.rounds, numbers.agents) = (320, others.len() as i64);
    (numbers.elapsed_ms, numbers.working_ms) = (ended.0 - at(0).0, 320 * 40_000);
    numbers.waiting_ms = numbers.elapsed_ms - numbers.working_ms;
    shown.row.ended = Some(ended);
    let first = AgentRow { working_ms: numbers.working_ms, ended: Some(ended), spans: main, ..model.clone() };
    shown.by_agent = [vec![first], others].concat();
    shown.path = path;
    shown
}

/// What somebody could call something to break the page.
const ODD: [&str; 7] = [
    "</bdi></span><script>alert(1)</script><b onmouseover=\"alert(1)\">",
    "\"><img src=x onerror='alert(1)'> &lt;b&gt; &amp; &#60;",
    "--></style></title><!-- ]]> url(https://example.com/a?b=c&d) {{",
    "\u{202e}txet sdrawkcab\u{2066}\u{0}\u{1b}[31m\r\nand another line",
    "\u{5d1}\u{5d3}\u{5d9}\u{5e7}\u{5d4} \u{5e9}\u{5dc} 123, \u{627}\u{62e}\u{62a}\u{628}\u{627}\u{631}",
    "Wwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwww\
     Wwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwwww",
    "'",
];

/// The example with these names in every place that has one, beginning with this one.
fn called(names: &[&str], first: usize) -> Shown {
    let mut shown = example::shown();
    let name = |at: usize| names[(first + at) % names.len()].to_owned();
    shown.row.project = Some(name(0));
    shown.row.cost.cost_usd = None;
    shown.row.cost.no_price = vec![name(1), name(2)];
    for (at, agent) in shown.by_agent.iter_mut().enumerate() {
        (agent.name, agent.kind, agent.models) = (Some(name(at)), Some(name(at + 1)), vec![name(at + 2), name(at + 3)]);
    }
    shown
}

fn utc(shown: &Shown) -> String {
    page(shown, &TimeZone::UTC, true)
}

#[test]
fn it_is_one_file_that_asks_nobody_and_has_no_script() {
    let odd = (0..ODD.len()).map(|first| called(&ODD, first));
    for shown in [example::shown(), resumed_shown(), large()].into_iter().chain(odd) {
        let text = utc(&shown);
        assert!(!text.contains("://") && !text.to_lowercase().contains("<script"));
        let page = Tag::read(&text);
        for tag in page.all() {
            for (name, value) in &tag.attributes {
                assert!(!name.starts_with("on") && !value.contains("url("), "<{} {name}=\"{value}\">", tag.name);
                assert!(!["src", "srcset", "action", "ping"].contains(&name.as_str()), "{name}={value}");
                assert!(name != "href" || value == "data:,", "{value}");
            }
        }
        let style = page.find("style")[0].text();
        assert!(!style.contains("url(") && !style.contains("@import"));
        let policy = page.find("meta").into_iter().find(|meta| meta.get("http-equiv") == "Content-Security-Policy");
        let wanted = "default-src 'none'; style-src 'unsafe-inline'; img-src data:";
        assert_eq!(policy.expect("there is a policy").get("content"), wanted);
    }
}

#[test]
fn it_is_letter_by_letter_what_somebody_looked_at() {
    for (name, shown) in [("example", example::shown()), ("resumed", resumed_shown()), ("strange", strange())] {
        let page = utc(&shown);
        let got = page.split_once("</style>\n").expect("it has a style").1;
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/pages/{name}.html"));
        if std::env::var_os("CC_PAST_PAGES").is_some_and(|what| what == "write") {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, got).unwrap();
        }
        let wanted = std::fs::read_to_string(&file).unwrap_or_default();
        let alike = got.bytes().zip(wanted.bytes()).take_while(|(a, b)| a == b).count();
        let near = |text: &str| {
            String::from_utf8_lossy(&text.as_bytes()[alike.saturating_sub(80).min(text.len())..])
                .chars()
                .take(240)
                .collect::<String>()
        };
        assert!(got == wanted, "{name} is another page from here on:\n{}\nand it was:\n{}", near(got), near(&wanted));
    }
}

#[test]
fn it_says_the_numbers_of_the_session_and_what_they_do_not_have() {
    let text = Tag::read(&utc(&example::shown())).text();
    for words in [
        "shop, session 5f3c0000",
        "Tue Dec 01 2026, 10:00:00 to 10:02:15. Every time is UTC.",
        "Took2m 15s",
        "Worked1m 16s56.3%: at least one agent was at work",
        "Waited59 s",
        "Cost$0.2813by the table of prices",
        "Agents4and the main one. At most 4 at once",
        "Tokens225,862221,642 in, 4,220 out",
        "the most: main, 25 s (32.9%); Write the notes, 21 s (27.6%); Count the tests, 16 s (21.1%).",
        "2 lines of its files are broken, and not counted.",
        "The picture goes from 10:00:00 to 10:02:20. The number next to each name",
    ] {
        assert!(text.contains(words), "`{words}` is not in {text}");
    }
    let mut shown = resumed_shown();
    let numbers = &mut shown.row.numbers;
    (numbers.broken_lines, numbers.unread_files, numbers.untimed_requests) = (1, 1, 1);
    let text = Tag::read(&utc(&shown)).text();
    for words in [
        "Tue Dec 01 2026, 10:00:00 to Wed Dec 02 2026, 10:00:05. Every time is UTC.",
        "Costunknownmore than $0.0843: no price for claude-next-1",
        "1 line of its files is broken, and not counted. 1 file or folder could not be read: what it had is missing here. \
         1 request without a time: it is in the cost and not in the picture.",
        "1 long wait of 23h 58m is cut short, so 2m 20s fill the rest.",
    ] {
        assert!(text.contains(words), "`{words}` is not in {text}");
    }
}

/// How long a drawn bar is, from where to where.
fn bars(row: &Tag, class: &str) -> Vec<(f64, f64)> {
    let path = row.find(class)[0].get("d");
    let bar = |bar: &str| {
        let (left, rest) = bar.strip_prefix('M').unwrap().split_once(' ').unwrap();
        let right = rest.split_once('H').unwrap().1.split_once('v').unwrap().0;
        (left.parse().unwrap(), right.parse().unwrap())
    };
    path.split_terminator('z').map(bar).collect()
}

/// Everything that is drawn has a row with its numbers, and everything that there is was drawn.
#[track_caller]
fn the_tables_have_it_all(shown: &Shown) {
    let page = Tag::read(&utc(shown));
    let days = shown.row.started.unwrap().day(&TimeZone::UTC) != shown.row.ended.unwrap().day(&TimeZone::UTC);
    let when = |moment: Moment| {
        let form = if days { "%b %d %H:%M:%S" } else { "%H:%M:%S" };
        moment.there(&TimeZone::UTC).strftime(form).to_string()
    };
    // Those that are there from the beginning, and then the others.
    let (mut agents, others): (Vec<_>, Vec<_>) = tell::family(shown).into_iter().partition(|one| one.first);
    agents.extend(others);
    let drawn: Vec<_> = page.find(".row").into_iter().filter(|row| row.get("class").contains("agent")).collect();
    let table: Vec<_> = page.find(".stack").into_iter().flat_map(Tag::rows).collect();
    let each: Vec<_> = page
        .find(".each")
        .into_iter()
        .flat_map(|each| each.inside.iter())
        .filter_map(|one| if let Inside::Tag(tag) = one { Some(tag) } else { None })
        .collect();
    assert_eq!([drawn.len(), table.len(), each.len()], [agents.len(); 3]);

    let mut steps: HashMap<&str, Vec<Span>> = HashMap::new();
    for step in &shown.path {
        let span = Span::new(step.started, Moment(step.started.0 + step.ms));
        steps.entry(&step.agent).or_default().push(span);
    }
    for (at, member) in agents.iter().enumerate() {
        let (agent, picture, row) = (member.agent, drawn[at], &table[at]);
        let who = &agent.agent;
        let name = agent.called();
        assert_eq!(picture.find(".who")[0].text(), format!("{name}{}", tell::time(agent.working_ms)));
        assert!(row[0].starts_with(name) && each[at].find("summary")[0].text().starts_with(name), "{who}");
        assert_eq!((&row[4], &row[5]), (&tell::time(agent.working_ms), &tell::time(member.waited_ms)), "{who}");

        let rows = each[at].rows();
        let waited = steps.remove(who.as_str()).unwrap_or_default();
        for (class, words, spans) in [("work", "worked", &agent.spans), ("end", "the end was waiting for it", &waited)]
        {
            let bars = bars(picture, &format!(".{class}"));
            let rows: Vec<_> = rows.iter().filter(|row| row[3].starts_with(words)).collect();
            assert_eq!(rows.len(), bars.len(), "{who}: a row for each piece of `{class}`");
            assert!(bars.windows(2).all(|two| two[0].1 < two[1].0), "{who}: no two pieces are over each other");
            assert!(bars.iter().all(|&(left, right)| left >= 0.0 && right <= 1000.0 && right - left > 2.8), "{who}");
            let many = |row: &[String]| {
                let inside = row[3].strip_prefix(words).unwrap().strip_prefix(", in ");
                inside.map_or(1, |text| text.strip_suffix(" pieces").unwrap().replace(',', "").parse().unwrap())
            };
            assert_eq!(rows.iter().map(|row| many(row)).sum::<usize>(), spans.len(), "{who}: `{class}`");
            for span in spans {
                let (from, to) = (when(span.start()), when(span.end()));
                let holds = |row: &&&Vec<String>| row[0] <= from && to <= row[1];
                let row = rows.iter().find(holds).unwrap_or_else(|| panic!("{who}: {from} to {to} is in no row"));
                if many(row) == 1 {
                    assert_eq!((&row[0], &row[1], &row[2]), (&from, &to, &tell::time(span.ms())), "{who}");
                }
            }
        }
    }
    assert!(steps.is_empty(), "nobody else was waited for: {steps:?}");

    // The waits and the rounds are in each picture, and here is the first one.
    let behind = page.find(".behind")[0];
    let title = page.find("h3").into_iter().position(|title| title.text() == "When nobody was working").unwrap();
    assert_eq!(title, 2);
    let waits: Vec<_> = page.find("table").into_iter().flat_map(Tag::rows).filter(|row| row.len() == 4).collect();
    let short = waits.iter().filter(|row| row[3] == "cut short").count();
    let scale = waits.iter().filter(|row| row[3] == "to scale").count();
    assert_eq!([behind.find(".cut").len(), behind.find(".calm").len()], [short, short + scale]);
    let rounds: Vec<_> = page.find(".tight").into_iter().flat_map(Tag::rows).collect();
    assert_eq!(rounds.len(), shown.by_round.len());
    for round in &shown.by_round {
        let row = rounds.iter().find(|row| row[0] == round.n.to_string()).expect("each round has a row");
        assert_eq!((&row[1], &row[3]), (&when(round.started), &tell::time(round.working_ms)));
    }
}

#[test]
fn what_the_drawing_says_is_in_the_table() {
    the_tables_have_it_all(&example::shown());
    the_tables_have_it_all(&resumed_shown());
    the_tables_have_it_all(&large());

    // And each bar is where its time is: the picture goes from 0 to 140 s.
    let shown = example::shown();
    let page = Tag::read(&utc(&shown));
    let rows: Vec<_> = page.find(".row").into_iter().filter(|row| row.get("class").contains("agent")).collect();
    for (row, member) in rows.iter().zip(tell::family(&shown)) {
        let bars = bars(row, ".work");
        for (span, (left, right)) in member.agent.spans.iter().zip(bars) {
            let place = |moment: Moment| (moment.0 - at(0).0) as f64 / 140.0;
            assert!((left - place(span.start())).abs() < 0.06 && (right - place(span.end())).abs() < 0.06);
        }
    }
}

#[test]
fn a_large_session_gives_a_page_that_can_be_opened() {
    let shown = large();
    assert_eq!((shown.by_agent.len(), shown.by_round.len()), (151, 320));
    assert!(shown.path.len() > 15_000);
    let text = utc(&shown);
    assert!(text.len() < 1 << 20, "{} bytes", text.len());
    let page = Tag::read(&text);
    // Who wants more than 20 of something opens it.
    let first = |class: &str| page.find(class)[0].rows().len();
    assert_eq!((first(".stack"), first(".tight"), page.find("path").len()), (20, 20, 2 * 151));
    assert!(page.text().contains("The other 131 agents: the end waited less for them"));
    assert!(
        page.find(".each")[0].find("details").iter().all(|one| !one.attributes.iter().any(|(name, _)| name == "open"))
    );
}

#[test]
fn names_cannot_break_it() {
    let tags = |page: &Tag| -> Vec<String> {
        let tag = |tag: &&Tag| format!("{} {:?}", tag.name, tag.attributes);
        page.all().iter().map(tag).collect()
    };
    let plain = tags(&Tag::read(&utc(&called(&["a name"], 0))));
    for first in 0..ODD.len() {
        let page = Tag::read(&utc(&called(&ODD, first)));
        assert_eq!(tags(&page), plain, "the same tags, whatever the names are");
        let names: Vec<_> = page.find("bdi").into_iter().map(Tag::text).collect();
        for odd in ODD {
            // It is there whole, without what turns the words around.
            let whole = cc_report::doc::plain(odd);
            assert!(names.contains(&whole), "{whole:?} is not in {names:?}");
        }
        assert!(page.find("title")[0].text().ends_with(", session 5f3c0000"));
    }
}

#[test]
fn what_nobody_knows_is_said_and_the_rest_is_there() {
    // No stretch, no time, no price, no name, no message.
    let mut shown = example::shown();
    shown.by_agent.truncate(1);
    let main = &mut shown.by_agent[0];
    (main.started, main.ended, main.working_ms) = (None, None, 0);
    main.spans.clear();
    main.models.clear();
    (shown.row.started, shown.row.ended, shown.row.project) = (None, None, None);
    let numbers = &mut shown.row.numbers;
    (numbers.elapsed_ms, numbers.working_ms, numbers.waiting_ms) = (0, 0, 0);
    shown.row.cost = example::resumed_row().cost;
    shown.row.cost.cost_known_usd = 0.0;
    shown.at_once = AtOnce { most: 0, ms: BTreeMap::from([(0, 0)]) };
    shown.by_round.clear();
    shown.path.clear();
    let page = Tag::read(&utc(&shown));
    let text = page.text();
    for words in [
        "unknown project, session 5f3c0000",
        "Nobody knows when it was.",
        "Took0from",
        "Worked00%: at least",
        "Costunknownno price for claude-next-1",
        "There is no picture: nobody knows when any agent worked.",
        "Its files have no message of the person.",
    ] {
        assert!(text.contains(words), "`{words}` is not in {text}");
    }
    assert!(page.find("figure").is_empty() && !text.contains("Who the end was waiting for, the most"));
    // Without a table of prices, the names of the models say nothing.
    let unpriced = Tag::read(&self::page(&shown, &TimeZone::UTC, false)).text();
    assert!(unpriced.contains("Costunknownnobody knows: there are no prices"), "{unpriced}");
    assert_eq!(page.find(".stack")[0].rows().len(), 1);

    // With a time and with messages, but nothing came of them.
    shown.by_round = example::shown().by_round;
    (shown.row.started, shown.row.ended) = (Some(at(0)), Some(at(0)));
    let page = Tag::read(&utc(&shown));
    assert!(page.text().contains("Tue Dec 01 2026, 10:00:00. Every time is UTC."), "{}", page.text());
    assert_eq!((page.find("figure").len(), page.find(".tight")[0].rows().len()), (0, 3));

    // An agent that nobody saw work, among others that did.
    let mut shown = example::shown();
    let gone = &mut shown.by_agent[1];
    (gone.started, gone.ended, gone.working_ms, gone.kind, gone.parent) = (None, None, 0, None, None);
    gone.spans.clear();
    let page = Tag::read(&utc(&shown));
    assert!(page.text().contains("Nobody knows when it worked."));
    let row = &page.find(".stack")[0].rows()[1];
    assert_eq!([&row[1], &row[2], &row[3], &row[4]], ["unknown", "unknown", "unknown", "0"]);
}

#[test]
fn a_wait_of_months_is_said_with_both_clocks() {
    let (from, to) = (Moment::parse("2026-03-01T10:00:00Z").unwrap(), Moment::parse("2026-09-01T10:00:00Z").unwrap());
    let mut shown = resumed_shown();
    shown.by_agent[0].spans = vec![Span::new(from, Moment(from.0 + 60_000)), Span::new(to, Moment(to.0 + 60_000))];
    (shown.row.started, shown.row.ended) = (Some(from), Some(Moment(to.0 + 60_000)));
    shown.by_round = vec![Round { started: from, ended: to, ..shown.by_round[0].clone() }];
    shown.path = vec![Step { agent: "main".to_owned(), started: from, ms: 60_000 }];
    let page = Tag::read(&page(&shown, &TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap(), true));
    let text = page.text();
    for words in [
        "Sun Mar 01 2026, 11:00:00 to Tue Sep 01 2026, 12:01:00. Every time is UTC+01:00 and UTC+02:00.",
        "1 long wait of 4415h 59m is cut short, so 2m 00s fill the rest.",
        "Mar 01 11:01:00Sep 01 12:00:004415h 59mcut short",
    ] {
        assert!(text.contains(words), "`{words}` is not in {text}");
    }
    assert_eq!(page.find(".clock")[0].find("small").len(), 2, "a day for each side of the cut");
}

#[test]
fn a_message_long_after_the_end_is_not_a_wait() {
    let mut shown = example::shown();
    shown.by_round[2].started = at(DAY);
    let text = Tag::read(&utc(&shown)).text();
    let words = "is cut short, so 2m 15s fill the rest. 23h 58m of that are before the first answer or after the last \
                 one, next to a message that nothing came of, and do not count as waited.";
    assert!(text.contains(words), "{text}");
}

/// Where a browser may be.
fn browser() -> Option<PathBuf> {
    if let Some(said) = std::env::var_os("CHROME") {
        return Some(said.into());
    }
    let mac = Path::new("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome");
    let folders: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH")?).collect();
    let names = ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser"];
    let all = names.iter().flat_map(|name| folders.iter().map(move |folder| folder.join(name)));
    all.chain([mac.to_owned()]).find(|path| path.is_file())
}

fn chrome(program: &Path, folder: &Path, arguments: &[String]) -> String {
    let mut command = Command::new(program);
    command
        .args(["--headless=new", "--no-sandbox", "--disable-gpu", "--no-first-run", "--disable-dev-shm-usage"])
        .args(["--disable-background-networking", "--hide-scrollbars"])
        .arg(format!("--user-data-dir={}", folder.join("profile").display()))
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let done = cc_host::child::measure(command, Some(Duration::from_secs(120))).unwrap();
    assert!(done.ok(), "{:?}", done.problem());
    String::from_utf8(done.stdout).unwrap()
}

/// A page inside of another one, as wide as we say: the window of a browser has a least width.
fn frame(page: &str, wide: u32, tall: u32) -> String {
    let page = page.replace('&', "&amp;").replace('"', "&quot;");
    format!("<iframe style=\"border:0;display:block;width:{wide}px;height:{tall}px\" srcdoc=\"{page}\"></iframe>")
}

/// What gets out of each page by a side, tables that have to be moved to read them, and words over other words. First as
/// the page opens, and then with everything open.
const LOOK: &str = r#"<pre></pre><script>onload = () => {
  const look = (page) => {
    const wide = page.documentElement.clientWidth, found = [];
    if (page.documentElement.scrollWidth > wide) found.push(`the page is ${page.documentElement.scrollWidth}`);
    for (const one of page.querySelectorAll("main *")) {
      const box = one.getBoundingClientRect();
      if (box.width && !one.closest(".scroll") && (box.right > wide + 1 || box.left < -1)) {
        // A name in the picture is cut off by its box.
        if (!one.closest(".who span")) found.push(`${one.tagName}.${one.className} from ${box.left} to ${box.right}`);
      }
    }
    for (const one of page.querySelectorAll(".scroll")) {
      if (one.scrollWidth > one.clientWidth + 1) found.push(`a table of ${one.scrollWidth} in ${one.clientWidth}`);
    }
    for (const track of page.querySelectorAll(".track")) {
      const all = [...track.querySelectorAll(":scope > span")].map((one) => one.getBoundingClientRect());
      all.sort((a, b) => a.left - b.left);
      all.forEach((one, at) => {
        if (at && one.width && one.left < all[at - 1].right - 1) found.push(`words over words in ${track.textContent}`);
      });
    }
    return found.slice(0, 5);
  };
  const said = [...document.querySelectorAll("iframe")].map((one) => {
    const page = one.contentDocument, tall = page.body.scrollHeight, closed = look(page);
    page.querySelectorAll("details").forEach((one) => { one.open = true; });
    return { tall, closed, open: look(page), ink: getComputedStyle(page.documentElement).color };
  });
  document.querySelector("pre").textContent = JSON.stringify(said);
}</script>"#;

#[test]
fn it_can_be_read_on_a_telephone_in_light_and_in_dark() {
    let Some(program) = browser() else {
        eprintln!("skipped: there is no Chrome or Chromium here");
        return;
    };
    let folder = tempfile::tempdir().unwrap();
    let file = folder.path().join("page.html");
    let mut views = Vec::new();
    for (name, shown) in
        [("example", example::shown()), ("resumed", resumed_shown()), ("large", large()), ("odd", called(&ODD, 4))]
    {
        let page = utc(&shown);
        assert!(page.contains("(prefers-color-scheme: dark)"));
        // The letters of a telephone are about as wide as these. A machine of GitHub has only much wider ones for a system.
        assert!(page.contains("system-ui,"));
        let page = page.replace("system-ui,", "Arial,");
        for (look, condition) in [("light", "not all"), ("dark", "all")] {
            let page = page.replace("(prefers-color-scheme: dark)", condition);
            views.extend([360, 1200].map(|wide| (format!("{name}-{wide}-{look}"), wide, look, page.clone())));
        }
    }
    let write = |inside: String| {
        std::fs::write(&file, format!("<!doctype html><meta charset=\"utf-8\"><body style=\"margin:0\">{inside}"))
            .unwrap();
    };
    let url = format!("file://{}", file.display());
    write(views.iter().map(|(_, wide, _, page)| frame(page, *wide, 800)).collect::<String>() + LOOK);
    let said = chrome(&program, folder.path(), &["--dump-dom".to_owned(), url.clone()]);
    let said = said.split_once("<pre>").and_then(|(_, rest)| rest.split_once("</pre>")).expect("it says something").0;
    let said: Vec<Value> = serde_json::from_str(said).unwrap_or_else(|_| panic!("{said}"));
    assert_eq!(said.len(), views.len());

    // The pictures go first, because whoever sees this fail wants them.
    if let Some(pictures) = std::env::var_os("CC_REPORT_PICTURES").map(PathBuf::from) {
        std::fs::create_dir_all(&pictures).unwrap();
        for ((name, wide, _, page), said) in views.iter().zip(&said) {
            let tall = said["tall"].as_u64().unwrap() as u32 + 10;
            write(frame(page, *wide, tall));
            let to = pictures.join(format!("cc-past-{name}.png"));
            let size = format!("--window-size={},{tall}", wide.max(&500));
            chrome(&program, folder.path(), &[format!("--screenshot={}", to.display()), size, url.clone()]);
        }
    }
    for ((name, _, look, _), said) in views.iter().zip(&said) {
        assert_eq!((&said["closed"], &said["open"]), (&Value::Array(vec![]), &Value::Array(vec![])), "{name}");
        let ink = if *look == "dark" { "rgb(239, 239, 239)" } else { "rgb(25, 25, 25)" };
        assert_eq!(said["ink"], ink, "{name}");
    }
}

type Colour = [f64; 3];

/// The colours of the page with their names, the light ones and the dark ones.
fn colours() -> [HashMap<String, Colour>; 2] {
    let text = utc(&example::shown());
    let blocks: Vec<&str> = text.split(":root {").skip(1).map(|rest| rest.split_once('}').unwrap().0).collect();
    let read = |block: &str| {
        let pairs = block.split(';').filter_map(|pair| pair.trim().strip_prefix("--")?.split_once(": #"));
        pairs
            .map(|(name, hex)| {
                let part = |at: usize| f64::from(u8::from_str_radix(&hex[at..at + 2], 16).unwrap()) / 255.0;
                (name.to_owned(), [part(0), part(2), part(4)])
            })
            .collect()
    };
    assert_eq!(blocks.len(), 2, "a light side and a dark one");
    [read(blocks[0]), read(blocks[1])]
}

/// How much two colours differ for who reads, by WCAG 2: from 1 to 21.
fn contrast(one: Colour, other: Colour) -> f64 {
    let light = |colour: Colour| {
        let line = |part: f64| if part <= 0.04045 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) };
        0.2126 * line(colour[0]) + 0.7152 * line(colour[1]) + 0.0722 * line(colour[2])
    };
    let (one, other) = (light(one), light(other));
    (one.max(other) + 0.05) / (one.min(other) + 0.05)
}

/// A bar and the line below it are told apart by how thick they are and where, so each one only has to be seen by itself.
#[test]
fn its_colours_can_be_told_apart() {
    assert!((contrast([0.0; 3], [1.0; 3]) - 21.0).abs() < 1e-9);
    // On paper too: there a browser only draws the text and the lines, unless a page asks for more.
    assert!(utc(&example::shown()).contains("print-color-adjust: exact"));
    for (side, all) in ["light", "dark"].into_iter().zip(colours()) {
        // Behind the bars there can be a wait of everybody, that is `--grid` with this opacity.
        let calm = [0, 1, 2].map(|part| all["grid"][part] * 0.55 + all["surface"][part] * 0.45);
        for (name, least) in [("ink", 7.0), ("ink-2", 4.5), ("one", 3.0), ("focus", 3.0)] {
            for (behind, colour) in [("page", all["page"]), ("surface", all["surface"]), ("a wait", calm)] {
                let much = contrast(all[name], colour);
                assert!(much >= least, "{side}: {name} on {behind} is {much:.2}, and not {least}");
            }
        }
    }
}
