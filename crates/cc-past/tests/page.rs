//! The page of a session: what its drawing says is in its tables, names are only text, and in a real browser it opens by
//! itself without a complaint and fits. With `CC_REPORT_PICTURES=FOLDER` it leaves pictures there for a person to look at.

mod common;

use cc_past::answer::Show;
use cc_past::names::Numbers;
use cc_past::page::html;
use common::*;
use jiff::tz::TimeZone;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

const ID: &str = "5f3c0000-0000-4000-8000-0000000000e1";
const MINUTE: i64 = 60_000;
const HOUR: i64 = 60 * MINUTE;

/// The session that this writes, with what it cost.
fn written(write: impl Fn(&Folder)) -> Show {
    let folder = Folder::new();
    write(&folder);
    let prices = folder.prices(PRICES);
    folder.past().show(ID, &prices).unwrap().answer
}

fn small() -> Show {
    written(|folder| team(folder, ID))
}

/// Many agents, and each one gets so many messages.
fn crowd(agents: i64, messages: i64) -> Show {
    let kinds = ["general-purpose", "Explore", "shop-reviewer"];
    let names = [
        "Look for the slow test",
        "Read the documents",
        "Mend the cart, and everything that somebody needs to pay what is in it without waiting",
        "Check the links",
    ];
    written(|folder| {
        let mut main = Lines::main(ID);
        main.person(0);
        for n in 0..agents {
            let (call, from) = (format!("toolu_{n}"), n * 7000);
            main.uses(from + 1000, &[(&call, "Agent")]).result(from + 1100, &call);
            let mut lines = Lines::agent(ID, &format!("a{n:03}"));
            for nth in 0..messages {
                let from = from + 2000 + nth * 90_000;
                lines.errand(from).answer(from + 20_000 + n * 331 % 50_000);
            }
            folder.agent(&lines, &meta(kinds[n as usize % 3], names[n as usize % 4], &call));
        }
        main.answer(agents * 7000);
        folder.write(&main);
    })
}

/// Work on several days, with a stretch of a second, a last message that nobody has answered, and an agent with numbers
/// as long as they get.
fn days() -> Show {
    written(|folder| {
        let mut main = Lines::main(ID);
        for (n, from) in [0, 2 * HOUR, 22 * HOUR, 23 * HOUR, 47 * HOUR, 71 * HOUR].into_iter().enumerate() {
            let call = format!("toolu_{n}");
            main.person(from).uses(from + MINUTE, &[(&call, "Bash")]).result(from + 4 * MINUTE, &call);
            main.answer(from + (7 + 5 * n as i64) * MINUTE);
        }
        main.person(72 * HOUR).answer(72 * HOUR + 1000).person(75 * HOUR);
        let mut agent = Lines::agent(ID, "a65151c40d7e2f913");
        let many = [1_234_567, 98_765, 1_234_567_890, 123_456_789, 12_345_678];
        agent.errand(2 * HOUR + 2 * MINUTE).request(2 * HOUR + 9 * MINUTE, "msg_a", OPUS, many);
        agent.errand(47 * HOUR).request(47 * HOUR + MINUTE, "msg_b", "claude-haiku-5-5-20261101", TOKENS);
        folder.write(&main);
        folder.agent(&agent, &meta("Explore", "Read the documents", "toolu_none"));
    })
}

/// What somebody reads in a piece of the page.
fn text(html: &str) -> String {
    let mut out = String::new();
    for (nth, part) in html.split('<').enumerate() {
        out += if nth == 0 { part } else { part.split_once('>').unwrap().1 };
    }
    for (written, read) in [("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&amp;", "&")] {
        out = out.replace(written, read);
    }
    out.replace(['\u{2068}', '\u{2069}'], "")
}

/// The rows of the table with this title.
#[track_caller]
fn table(page: &str, title: &str) -> Vec<Vec<String>> {
    let (_, after) = page.split_once(&format!("<h2>{title}</h2>")).unwrap();
    let (_, body) = after.split_once("<tbody>\n").unwrap();
    let rows = body.split_once("</tbody>").unwrap().0.lines();
    rows.map(|row| row.replace("</th>", "</td>").split("</td>").map(text).filter(|cell| !cell.is_empty()).collect())
        .collect()
}

/// What each thing of the drawing says when somebody points at it, line by line.
fn said(page: &str) -> Vec<Vec<String>> {
    let titles = page.split("<title>").skip(2);
    titles.map(|title| text(title.split_once("</title>").unwrap().0).lines().map(str::to_owned).collect()).collect()
}

/// What is written above the rows of the drawing.
#[track_caller]
fn strip(page: &str) -> &str {
    let (_, after) = page.split_once("<div class=\"top\">").unwrap();
    after.split_once("</svg>").unwrap().0
}

/// The first cells of each row.
fn first(rows: &[Vec<String>], cells: usize) -> Vec<&[String]> {
    rows.iter().map(|row| &row[..cells]).collect()
}

#[test]
fn everything_that_the_drawing_says_is_in_a_table() {
    for (what, show) in [("small", small()), ("crowd", crowd(20, 3)), ("days", days())] {
        let page = html(&show, &TimeZone::UTC);
        let (mut bars, mut rounds, mut waits) = (Vec::new(), Vec::new(), Vec::new());
        for one in said(&page) {
            if let Some(n) = one[0].strip_prefix("Round ") {
                rounds.push(vec![n.to_owned(), one[1].clone()]);
            } else {
                let (from, to) = one[1].split_once(" to ").unwrap();
                if let Some(time) = one[0].strip_prefix("Nobody works for ") {
                    waits.push(["nobody", from, to, time].map(str::to_owned).to_vec());
                } else {
                    let (time, path) = one[2].split_once(", ").unwrap();
                    let path = path.strip_suffix(" of it on the path").unwrap();
                    bars.push([one[0].as_str(), from, to, time, path].map(str::to_owned).to_vec());
                }
            }
        }
        assert_eq!(bars.len(), show.by_agent.iter().map(|agent| agent.spans.len()).sum::<usize>(), "{what}");
        assert_eq!(first(&table(&page, "Stretches"), 5), first(&bars, 5), "{what}");
        assert_eq!(first(&table(&page, "Rounds"), 2), first(&rounds, 2), "{what}");
        let path = table(&page, "The path, in order");
        assert!(waits.iter().all(|wait| path.contains(wait)), "{what}: {waits:?}\n{path:?}");
        assert_eq!(waits.is_empty(), what == "crowd", "{what}");
    }
}

#[test]
fn the_numbers_are_those_of_the_session() {
    let page = html(&small(), &TimeZone::UTC);
    let numbers = text(&page);
    for part in [
        "\nshop\n",
        "2026-12-01 10:00:00 to 10:01:43 UTC",
        "It took1m 43sfrom",
        "Claude worked58 s56.3% of the time",
        "It waited for the person45 s43.7% of the time",
        "Rounds2one",
        "Agents3and the main one. At most 4 at once",
        "Cost$0.0584with",
        "Requests7to",
        "Tokens out1,400what",
        "To the cache3,1502,800 for 5 minutes and 350 for an hour",
        "Time is to scale, but for a long wait that is drawn short.",
    ] {
        assert!(numbers.contains(part), "{part}\n{numbers}");
    }
    let path: Vec<String> = table(&page, "The path, in order").iter().map(|row| row.join(" ")).collect();
    assert_eq!(
        path,
        [
            "main 10:00:00 10:00:06 6 s",
            "Read the documents 10:00:06 10:00:11 5 s",
            "Check the links 10:00:11 10:00:40 29 s",
            "Read the documents 10:00:40 10:00:50 10 s",
            "main 10:00:50 10:00:55 5 s",
            "nobody 10:00:55 10:01:40 45 s",
            "main 10:01:40 10:01:43 3 s",
        ]
    );
    assert_eq!(
        table(&page, "Agents")[3][..10],
        [
            "Check the links",
            "shop-reviewer",
            "Read the documents",
            "10:00:11",
            "10:00:40",
            "1",
            "29 s",
            "29 s",
            "1",
            "0"
        ]
    );
    assert_eq!(table(&page, "Rounds")[1], ["2", "10:01:40", "10:01:43", "3 s", "3 s", "1", "$0.0083"]);
    assert_eq!(table(&page, "Tools"), [["Agent", "3", "0", "0", "1m 33s", "46 s"]]);
    assert_eq!(table(&page, "How many at once")[0], ["nobody", "45 s", "43.7%"]);
    assert_eq!(table(&page, "How many at once").len(), 5);
}

#[test]
fn a_long_wait_is_a_cut_that_says_how_long_it_was() {
    let page = html(&days(), &TimeZone::UTC);
    assert!(page.contains("Time is to scale, but for 7 long waits that are drawn short."));
    // The work begins again on another day, and the last message has its place too.
    for part in ["Nobody works for 1h 53m\n1 Dec 10:07:00 to 1 Dec 12:00:00", "Round 8\n4 Dec 13:00:00"] {
        assert!(page.contains(part), "{part}");
    }
    assert!(strip(&page).contains(">19h 48m<") && strip(&page).contains(">Fri 4 Dec<"));
    let page = html(&crowd(3, 1), &TimeZone::UTC);
    assert!(page.contains("Time is to scale.") && !page.contains("class=\"cut\""));
}

#[test]
fn the_longest_wait_says_how_long_it_was_also_right_after_a_short_one() {
    let show = written(|folder| {
        let mut main = Lines::main(ID);
        main.person(0).answer(HOUR).person(80 * MINUTE).answer(81 * MINUTE).person(14 * HOUR).answer(15 * HOUR);
        folder.write(&main);
    });
    let page = html(&show, &TimeZone::UTC);
    assert_eq!(page.matches("class=\"cut\" x=\"").count(), 3, "both, and the one of the legend");
    // There is no room for both, and the long one has it on a phone too.
    let night = strip(&page).split("<text").find(|label| label.contains(">12h 39m<"));
    assert!(night.is_some_and(|label| label.starts_with(" x=")), "{night:?}");
    assert!(!strip(&page).contains(">20m 00s<"));
}

#[test]
fn the_hours_are_those_of_the_zone() {
    let page = html(&small(), &TimeZone::posix("<+05>-5").unwrap());
    assert!(text(&page).contains("2026-12-01 15:00:00 to 15:01:43 UTC+05:00"));
    assert_eq!(table(&page, "Rounds")[1][1], "15:01:40");
    assert!(!page.contains("10:0"));
    // The lines are at round hours of the wall. Those of UTC would be at 14:35 here.
    let page = html(&days(), &TimeZone::posix("<+0520>-5:20").unwrap());
    assert!(page.contains(">14:20<") && page.contains(">14:30<") && !page.contains(">14:35<"));
}

#[test]
fn a_cost_that_is_not_known_is_not_a_zero() {
    let mut show = small();
    show.summary.money.cost_usd = None;
    show.summary.money.no_price = vec!["claude-new-1".into()];
    let page = text(&html(&show, &TimeZone::UTC));
    assert!(page.contains("Costat least $0.0584a part of it has no price"));
    assert!(page.contains("The cost is not whole: there is no price for claude-new-1."));

    let folder = Folder::new();
    team(&folder, ID);
    let page = html(&folder.show(ID), &TimeZone::UTC);
    assert!(text(&page).contains("Costunknownit has no price") && !page.contains("$0"));
    assert_eq!(table(&page, "Agents")[0][10], "unknown");
}

#[test]
fn what_nobody_knows_is_said() {
    let show = written(|folder| {
        let mut main = Lines::main(ID);
        main.person(0).uses(1000, &[("toolu_a", "Bash")]).raw("{");
        folder.write(&main);
        // It never answered, and nobody wrote what it is called.
        folder.write(Lines::agent(ID, "a1").errand(500));
    });
    let page = html(&show, &TimeZone::UTC);
    assert_eq!(table(&page, "Agents")[1][..6], ["a1", "unknown", "unknown", "never", "never", "0"]);
    assert_eq!(table(&page, "Tools"), [["Bash", "1", "0", "1", "unknown", "unknown"]]);
    assert!(text(&page).contains("Its files have 1 broken line."));
}

#[test]
fn a_name_is_only_text() {
    let named = |name: &str| {
        let mut show = small();
        show.summary.project = Some(name.into());
        show.summary.money.cost_usd = None;
        show.summary.money.no_price = vec![name.into()];
        show.by_tool[0].tool = name.into();
        let agent = &mut show.by_agent[1];
        (agent.name, agent.kind, agent.effort) = (Some(name.into()), Some(format!("{name}2")), Some(name.into()));
        agent.models = vec![name.into()];
        html(&show, &TimeZone::UTC)
    };
    let page = named("</title><script>alert(\"1\")</script> & 'two' <!--PAGE--> \u{202e}back\u{2069}");
    let read = "</title><script>alert(\"1\")</script> & 'two' <!--PAGE--> back";
    assert_eq!(table(&page, "Agents")[1][0], read);
    assert_eq!(table(&page, "Tools")[0][0], read);
    assert!(!page.contains("<script") && !page.contains('\u{202e}'));
    // There is not a tag more than with any other name.
    assert_eq!(page.matches('<').count(), named("plain").matches('<').count());
}

#[test]
fn two_agents_for_the_same_have_their_id_too() {
    let page = html(&crowd(5, 1), &TimeZone::UTC);
    let agents = table(&page, "Agents");
    assert_eq!([&agents[1][0], &agents[2][0]], ["Look for the slow test (a000)", "Read the documents"]);
    assert_eq!(agents[5][0], "Look for the slow test (a004)");
}

#[test]
fn with_numbers_in_place_of_names_nobody_reads_one() {
    let mut show = small();
    Numbers::default().show(&mut show);
    let page = html(&show, &TimeZone::UTC);
    for name in ["shop", "Look for the slow test", "Read the documents", "Check the links", "SECRET"] {
        assert!(!page.contains(name), "{name}");
    }
    assert!(text(&page).contains("\nproject 1\n"));
    assert_eq!(table(&page, "Agents")[3][..3], ["agent 3", "type 1", "agent 2"]);
}

#[test]
fn it_is_one_file_that_asks_for_nothing_and_always_the_same() {
    let page = html(&days(), &TimeZone::UTC);
    assert_eq!(page, html(&days(), &TimeZone::UTC));
    // The policy has to be called so.
    let page = page.replacen("http-equiv", "", 1);
    for bad in ["<script", "http", "style=", "url(", "src=", "href", "<link", "<img", "@import", "xmlns", "SECRET"] {
        assert!(!page.contains(bad), "{bad}");
    }
    assert_eq!(page.matches("<style>").count(), 1);
    assert!(page.contains("content=\"default-src 'none'; style-src 'sha256-"));
}

#[test]
fn many_agents_and_stretches_are_still_a_page_of_a_few_megabytes() {
    let show = crowd(150, 34);
    let page = html(&show, &TimeZone::UTC);
    assert_eq!(table(&page, "Stretches").len(), 150 * 34 + 1);
    assert_eq!(page.matches("class=\"row\"").count(), 151);
    assert!(page.len() < 4_000_000, "{} bytes", page.len());
    // What is long is folded, and what is short is not.
    assert!(page.contains("<details><summary>5,101 stretches<"));
    assert!(page.contains("<details open><summary>1 round<"));
}

/// Where a browser that we can drive may be.
fn browser() -> Option<PathBuf> {
    if let Some(said) = std::env::var_os("CHROME") {
        return Some(said.into());
    }
    let mac = PathBuf::from("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome");
    let folders: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH")?).collect();
    let names = ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser"];
    let all = names.iter().flat_map(|name| folders.iter().map(move |folder| folder.join(name)));
    all.chain([mac]).find(|path| path.is_file())
}

/// A browser without a window, that obeys through a pipe: no port, so nobody else can talk to it.
struct Browser {
    child: Child,
    to: ChildStdin,
    from: Receiver<Value>,
    session: Option<String>,
    number: u64,
    /// The pages that it has finished loading.
    loaded: Vec<Value>,
    /// What it complained about, and what it asked for that is not the page.
    complaints: Vec<String>,
    _profile: tempfile::TempDir,
}

impl Browser {
    fn start(program: &Path) -> Self {
        let profile = tempfile::tempdir().unwrap();
        // It wants its pipes at 3 and 4, and a shell can put them there.
        let mut child = Command::new("/bin/sh")
            .args(["-c", r#"exec "$0" "$@" 3<&0 4>&1 >/dev/null"#])
            .arg(program)
            .args(["--headless=new", "--remote-debugging-pipe", "--no-sandbox", "--disable-gpu", "--no-first-run"])
            .args(["--disable-dev-shm-usage", "--disable-background-networking", "--hide-scrollbars"])
            .arg(format!("--user-data-dir={}", profile.path().display()))
            .arg("about:blank")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let (to, out) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        let (say, from) = channel();
        std::thread::spawn(move || {
            for text in BufReader::new(out).split(0).map_while(Result::ok) {
                if say.send(serde_json::from_slice(&text).unwrap()).is_err() {
                    break;
                }
            }
        });
        let (loaded, complaints) = (Vec::new(), Vec::new());
        let mut browser = Self { child, to, from, session: None, number: 0, loaded, complaints, _profile: profile };
        let target = browser.ask("Target.createTarget", json!({ "url": "about:blank" }))["targetId"].clone();
        let attached = browser.ask("Target.attachToTarget", json!({ "targetId": target, "flatten": true }));
        browser.session = attached["sessionId"].as_str().map(str::to_owned);
        for domain in ["Page", "Runtime", "Log", "Network"] {
            browser.ask(&format!("{domain}.enable"), json!({}));
        }
        browser.ask("Page.setLifecycleEventsEnabled", json!({ "enabled": true }));
        browser
    }

    fn ask(&mut self, method: &str, parameters: Value) -> Value {
        self.number += 1;
        let mut message = json!({ "id": self.number, "method": method, "params": parameters });
        if let Some(session) = &self.session {
            message["sessionId"] = json!(session);
        }
        let mut text = serde_json::to_vec(&message).unwrap();
        text.push(0);
        self.to.write_all(&text).unwrap();
        loop {
            let answer = self.hear(method);
            if answer["id"] == self.number {
                assert!(answer.get("error").is_none(), "{method}: {answer}");
                return answer["result"].clone();
            }
        }
    }

    /// The next thing that it says, whatever it is.
    fn hear(&mut self, waiting_for: &str) -> Value {
        let heard = self.from.recv_timeout(Duration::from_secs(60));
        let heard = heard.unwrap_or_else(|_| panic!("{waiting_for}: silence"));
        let about = &heard["params"];
        match heard["method"].as_str() {
            Some("Runtime.exceptionThrown" | "Runtime.consoleAPICalled" | "Log.entryAdded") => {
                self.complaints.push(about.to_string());
            }
            Some("Network.requestWillBeSent") if about["type"] != "Document" => {
                self.complaints.push(format!("it asks for {}", about["request"]["url"]));
            }
            Some("Page.lifecycleEvent") if about["name"] == "load" => self.loaded.push(about["loaderId"].clone()),
            _ => {}
        }
        heard
    }

    fn run(&mut self, script: &str) -> Value {
        let asked = json!({ "expression": script, "returnByValue": true });
        let answer = self.ask("Runtime.evaluate", asked);
        assert!(answer.get("exceptionDetails").is_none(), "{script}\n{answer:#}");
        answer["result"]["value"].clone()
    }

    fn look_as(&mut self, wide: u32, scheme: &str, media: &str) {
        let size = json!({ "width": wide, "height": 800, "deviceScaleFactor": 1, "mobile": false });
        self.ask("Emulation.setDeviceMetricsOverride", size);
        let features = json!([{ "name": "prefers-color-scheme", "value": scheme }]);
        self.ask("Emulation.setEmulatedMedia", json!({ "media": media, "features": features }));
    }

    fn open(&mut self, file: &Path) {
        let page = self.ask("Page.navigate", json!({ "url": format!("file://{}", file.display()) }));
        while !self.loaded.contains(&page["loaderId"]) {
            self.hear("the page");
        }
    }

    fn picture(&mut self, folder: &Path, name: &str) {
        let size = self.run("[document.documentElement.scrollWidth, document.documentElement.scrollHeight]");
        let clip = json!({ "x": 0, "y": 0, "width": size[0], "height": size[1], "scale": 1 });
        let asked = json!({ "format": "png", "captureBeyondViewport": true, "clip": clip });
        let picture = self.ask("Page.captureScreenshot", asked);
        std::fs::write(folder.join(format!("{name}.png")), decoded(picture["data"].as_str().unwrap())).unwrap();
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn decoded(text: &str) -> Vec<u8> {
    let value = |letter: u8| match letter {
        b'A'..=b'Z' => letter - b'A',
        b'a'..=b'z' => letter - b'a' + 26,
        b'0'..=b'9' => letter - b'0' + 52,
        b'+' => 62,
        _ => 63,
    };
    let letters: Vec<u8> = text.bytes().filter(|one| *one != b'=').map(value).collect();
    let three = |four: &[u8]| {
        let bits = four.iter().enumerate().fold(0_u32, |bits, (at, one)| bits | u32::from(*one) << (18 - 6 * at));
        bits.to_be_bytes()[1..four.len()].to_vec()
    };
    letters.chunks(4).flat_map(three).collect()
}

/// What sticks out of the page, texts of the drawing over each other or behind something, bars that nobody can see, and
/// tables that do not say that they are not on paper.
const WRONG: &str = r#"(() => {
  const wide = document.documentElement.clientWidth, found = [];
  if (document.documentElement.scrollWidth > wide) found.push("the page is " + document.documentElement.scrollWidth);
  for (const one of document.querySelectorAll("header, header *, main *")) {
    if (one.closest("table, details:not([open]) > div")) continue;
    const box = one.getBoundingClientRect();
    if (box.width && (box.right > wide + 1 || box.left < -1)) found.push(`${one.tagName} ${one.textContent.slice(0, 40)} ${box.left} ${box.right}`);
  }
  const texts = [...document.querySelectorAll(".top text, .top span")].map((one) => [one.textContent, one.getBoundingClientRect()]);
  texts.forEach(([a, p], n) => texts.slice(n + 1).forEach(([b, q]) => {
    if (Math.min(p.right, q.right) - Math.max(p.left, q.left) > 1 && Math.min(p.bottom, q.bottom) - Math.max(p.top, q.top) > 4) found.push(`"${a}" over "${b}"`);
  }));
  // The border is what shows a short one, and nobody draws the border of nothing.
  for (const bar of document.querySelectorAll(".bars rect")) {
    const long = bar.getBoundingClientRect().width, border = parseFloat(getComputedStyle(bar).strokeWidth);
    if (!(long > 0 && long + border >= 1.5)) found.push(`a bar is ${long} and ${border}`);
  }
  document.querySelector(".top").scrollIntoView();
  for (const one of document.querySelectorAll(".top text")) {
    const box = one.getBoundingClientRect();
    for (let x = box.left + 0.5; x < box.right; x += 0.5) {
      const over = document.elementFromPoint(x, box.top + box.height / 2);
      if (over?.closest(".top")) continue;
      found.push(`"${one.textContent}" is behind ${over?.outerHTML.slice(0, 80)}`);
      break;
    }
  }
  for (const one of document.querySelectorAll("details")) {
    const says = one.querySelector(".paper").offsetWidth > 0;
    if (says !== (matchMedia("print").matches && !one.open)) found.push(`"${one.querySelector("summary").innerText}"`);
  }
  return found.slice(0, 20);
})()"#;

/// The tables where the names of the agents have less room than next to the drawing.
const NARROWER: &str = r#"(() => {
  const room = (one) => { const style = getComputedStyle(one); return one.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight); };
  const drawn = room(document.querySelector(".who"));
  return ["agents", "pieces", "stretches"].filter((id) => room(document.querySelector(`#${id} tbody th`)) < drawn);
})()"#;

/// What nobody can mend on paper by moving a table: a cell out of the sheet, a text out of its cell, a number or a model
/// with two lines, and a word that is cut in the middle.
const CUT: &str = r#"(() => {
  const wide = document.documentElement.clientWidth, found = [], range = document.createRange();
  const lines = () => new Set([...range.getClientRects()].map((box) => Math.round(box.top))).size;
  for (const cell of document.querySelectorAll("th, td")) {
    range.selectNodeContents(cell);
    const box = cell.getBoundingClientRect(), text = range.getBoundingClientRect();
    if (box.right > wide + 0.5) found.push(`"${cell.textContent}" is out of the sheet: ${box.right}`);
    if (text.left < box.left || text.right > box.right) found.push(`"${cell.textContent}" is out of its cell`);
  }
  for (const one of document.querySelectorAll("tbody .n, #agents td:nth-child(17) bdi")) {
    range.selectNodeContents(one);
    if (lines() !== 1) found.push(`"${one.textContent}" has ${lines()} lines`);
  }
  const texts = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (texts.nextNode()) {
    // A line may end after a hyphen.
    for (const word of texts.currentNode.data.matchAll(/[^\s-]+-?/g)) {
      range.setStart(texts.currentNode, word.index);
      range.setEnd(texts.currentNode, word.index + word[0].length);
      if (lines() > 1) found.push(`"${word[0]}" is cut`);
    }
  }
  return found.slice(0, 20);
})()"#;

/// What a bar says that is under the pointer, and what the last cut says between two rows.
const POINTED_AT: &str = r#"(() => {
  const says = (x, y) => document.elementFromPoint(x, y)?.querySelector(":scope > title")?.textContent.split("\n")[0];
  const middle = (one) => { const box = one.getBoundingClientRect(); return [box.left + box.width / 2, box.top + box.height / 2]; };
  const bar = document.querySelector(".bars .work rect"), cut = [...document.querySelectorAll(".behind .cut")].at(-1);
  bar.scrollIntoView({ block: "center" });
  return [says(...middle(bar)), says(middle(cut)[0], middle(bar)[1])];
})()"#;

#[test]
fn it_opens_by_itself_fits_and_can_be_read() {
    let Some(program) = browser() else {
        eprintln!("skipped: there is no Chrome or Chromium here");
        return;
    };
    let pictures = std::env::var_os("CC_REPORT_PICTURES").map(PathBuf::from);
    if let Some(folder) = &pictures {
        std::fs::create_dir_all(folder).unwrap();
    }
    let folder = tempfile::tempdir().unwrap();
    let mut browser = Browser::start(&program);
    for (what, show) in [("small", small()), ("150-agents", crowd(150, 4)), ("days", days())] {
        let file = folder.path().join(format!("{what}.html"));
        std::fs::write(&file, html(&show, &TimeZone::UTC)).unwrap();
        std::fs::copy(&file, format!("/tmp/past-{what}.html")).unwrap();
        for wide in [1280, 360] {
            for (scheme, page) in [("light", "rgb(249, 249, 249)"), ("dark", "rgb(11, 11, 11)")] {
                let name = format!("past-{what}-{scheme}-{wide}");
                browser.look_as(wide, scheme, "screen");
                browser.open(&file);
                // Before anything else: when something is wrong, this is what somebody wants to look at.
                if let Some(folder) = &pictures {
                    browser.picture(folder, &name);
                }
                assert_eq!(browser.run(WRONG), json!([]), "{name}");
                assert_eq!(browser.run("getComputedStyle(document.documentElement).backgroundColor"), page, "{name}");
            }
            // The hours stay in sight at the last row.
            browser.run("[...document.querySelectorAll('.row')].at(-1).scrollIntoView({ block: 'center' })");
            let top = browser.run("document.querySelector('.top').getBoundingClientRect().top");
            assert!(top.as_f64().unwrap() >= 0.0, "{what} {wide}: {top}");
            // Every table opened: only its own frame moves.
            browser.run("document.querySelectorAll('details').forEach((one) => { one.open = true; })");
            assert_eq!(browser.run(WRONG), json!([]), "{what} {wide}, with its tables");
            if wide == 1280 {
                assert_eq!(browser.run(NARROWER), json!([]), "{what}");
            }
        }
        // As wide as a sheet on its side is between its margins.
        for (paper, wide) in [("a4", 1031), ("letter", 965)] {
            let name = format!("past-{what}-paper-{paper}");
            browser.look_as(wide, "light", "print");
            browser.open(&file);
            if let Some(folder) = &pictures {
                browser.picture(folder, &name);
            }
            assert_eq!(browser.run(WRONG), json!([]), "{name}");
            browser.run("document.querySelectorAll('details').forEach((one) => { one.open = true; })");
            assert_eq!(browser.run(WRONG), json!([]), "{name}, with its tables");
            assert_eq!(browser.run(CUT), json!([]), "{name}");
        }
    }
    // When Chrome prints, it says how wide the sheet is before it is on its side, and that is not a phone.
    browser.look_as(725, "light", "print");
    let names = browser.run("getComputedStyle(document.querySelector('.top > div')).display");
    assert_eq!(names, "block", "the names of the strip, on paper");
    browser.look_as(1280, "light", "screen");
    assert_eq!(browser.run(POINTED_AT), json!(["\u{2068}main\u{2069}", "Nobody works for 3h 00m"]));
    assert_eq!(browser.complaints, Vec::<String>::new());
}
