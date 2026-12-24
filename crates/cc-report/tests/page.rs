//! The page in a real browser: it opens by itself without a complaint, fits, answers to the keyboard and says numbers as
//! the terminal does. With `CC_REPORT_PICTURES=FOLDER` it leaves pictures there for a person to look at.

mod common;

use common::*;
use serde_json::{Value, json};
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

/// Where a browser that we can drive may be.
fn browser() -> Option<PathBuf> {
    if let Some(said) = std::env::var_os("CHROME") {
        return Some(said.into());
    }
    let mac = Path::new("/Applications/Google Chrome.app/Contents/MacOS/Google Chrome");
    let folders: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH")?).collect();
    let names = ["google-chrome", "google-chrome-stable", "chromium", "chromium-browser"];
    names
        .iter()
        .flat_map(|name| folders.iter().map(move |folder| folder.join(name)))
        .chain([mac.to_owned()])
        .find(|path| path.is_file())
}

/// A browser without a window, that obeys through a pipe: no port, so nobody else can talk to it.
struct Browser {
    child: Child,
    to: ChildStdin,
    from: Receiver<Value>,
    session: Option<String>,
    number: u64,
    /// What it complained about.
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
            let mut out = BufReader::new(out);
            let mut text = Vec::new();
            while std::io::BufRead::read_until(&mut out, 0, &mut text).is_ok_and(|read| read > 0) {
                text.pop();
                if say.send(serde_json::from_slice(&text).unwrap()).is_err() {
                    break;
                }
                text.clear();
            }
        });
        let mut browser = Self { child, to, from, session: None, number: 0, complaints: Vec::new(), _profile: profile };
        let target = browser.ask("Target.createTarget", json!({ "url": "about:blank" }))["targetId"].clone();
        let attached = browser.ask("Target.attachToTarget", json!({ "targetId": target, "flatten": true }));
        browser.session = attached["sessionId"].as_str().map(str::to_owned);
        for domain in ["Page", "Runtime", "Log", "Network"] {
            browser.ask(&format!("{domain}.enable"), json!({}));
        }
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
            let answer =
                self.from.recv_timeout(Duration::from_secs(60)).unwrap_or_else(|_| panic!("{method}: silence"));
            if answer["id"] == self.number {
                assert!(answer.get("error").is_none(), "{method}: {answer}");
                return answer["result"].clone();
            }
            self.hear(&answer);
        }
    }

    fn hear(&mut self, event: &Value) {
        let what = match event["method"].as_str() {
            Some("Runtime.exceptionThrown" | "Log.entryAdded") => event["params"].to_string(),
            Some("Runtime.consoleAPICalled") => event["params"]["args"].to_string(),
            Some("Network.requestWillBeSent") => {
                let url = event["params"]["request"]["url"].as_str().unwrap_or_default();
                if ["file:", "data:", "about:", "http://127.0.0.1:"].iter().any(|own| url.starts_with(own)) {
                    return;
                }
                format!("it asks for {url}")
            }
            _ => return,
        };
        self.complaints.push(what);
    }

    fn run(&mut self, script: &str) -> Value {
        let asked = json!({ "expression": script, "returnByValue": true, "awaitPromise": true });
        let answer = self.ask("Runtime.evaluate", asked);
        assert!(answer.get("exceptionDetails").is_none(), "{script}\n{answer:#}");
        answer["result"]["value"].clone()
    }

    fn look_as(&mut self, wide: u32, tall: u32, scheme: &str) {
        let size = json!({ "width": wide, "height": tall, "deviceScaleFactor": 1, "mobile": false });
        self.ask("Emulation.setDeviceMetricsOverride", size);
        let features = json!({ "features": [{ "name": "prefers-color-scheme", "value": scheme }] });
        self.ask("Emulation.setEmulatedMedia", features);
    }

    fn open(&mut self, url: &str) {
        self.ask("Page.navigate", json!({ "url": url }));
        self.until("document.documentElement.dataset.ready === 'yes'");
    }

    /// Waits until something is so in the page, which says it itself instead of being asked all the time.
    fn until(&mut self, holds: &str) {
        let script = format!(
            "new Promise((done) => {{ const end = Date.now() + 30000; const look = () => \
             ({holds}) ? done(true) : Date.now() > end ? done(false) : setTimeout(look, 20); look(); }})"
        );
        // Going to another page takes the promise away with the old one.
        for _ in 0..50 {
            let asked = json!({ "expression": script, "returnByValue": true, "awaitPromise": true });
            self.number += 1;
            let message =
                json!({ "id": self.number, "method": "Runtime.evaluate", "params": asked, "sessionId": self.session });
            let mut text = serde_json::to_vec(&message).unwrap();
            text.push(0);
            self.to.write_all(&text).unwrap();
            loop {
                let answer = self.from.recv_timeout(Duration::from_secs(60)).expect("the browser says something");
                if answer["id"] != self.number {
                    self.hear(&answer);
                    continue;
                }
                match answer["result"]["result"]["value"].as_bool() {
                    Some(true) => return,
                    Some(false) => panic!("never: {holds}\n{:?}", self.complaints),
                    None => break,
                }
            }
        }
        panic!("the page never settled: {holds}");
    }

    fn picture(&mut self, folder: &Path, name: &str) {
        let size = self.run("[document.documentElement.scrollWidth, document.documentElement.scrollHeight]");
        let clip = json!({ "x": 0, "y": 0, "width": size[0], "height": size[1], "scale": 1 });
        let asked = json!({ "format": "png", "captureBeyondViewport": true, "clip": clip });
        let picture = self.ask("Page.captureScreenshot", asked);
        std::fs::write(folder.join(format!("{name}.png")), decoded(picture["data"].as_str().unwrap())).unwrap();
    }

    fn quiet(&mut self, when: &str) {
        // Whatever it had to say comes before the answer to this.
        self.run("1");
        assert_eq!(self.complaints, Vec::<String>::new(), "{when}");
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
    letters
        .chunks(4)
        .flat_map(|four| {
            let bits = four.iter().enumerate().fold(0_u32, |bits, (at, one)| bits | u32::from(*one) << (18 - 6 * at));
            bits.to_be_bytes()[1..four.len()].to_vec()
        })
        .collect()
}

/// What sticks out: of the page, or text that is cut off by a box that does not scroll.
const STICKS_OUT: &str = r#"(() => {
  const wide = document.documentElement.clientWidth, found = [];
  if (document.documentElement.scrollWidth > wide) found.push("the page is " + document.documentElement.scrollWidth);
  for (const one of document.querySelectorAll("main *, header *, nav *, #banner *")) {
    if (one.closest(".scroll, details:not([open]), .hidden, defs")) continue;
    const box = one.getBoundingClientRect();
    if (box.width && (box.right > wide + 1 || box.left < -1)) found.push(`${one.tagName} ${one.id} ${one.textContent.slice(0, 40)} ${box.left} ${box.right}`);
  }
  // Two texts of a drawing over each other cannot be read.
  for (const svg of document.querySelectorAll("svg.chart")) {
    const texts = [...svg.querySelectorAll("text")].map((one) => [one.textContent, one.getBoundingClientRect()]);
    texts.forEach(([a, p], n) => texts.slice(n + 1).forEach(([b, q]) => {
      if (Math.min(p.right, q.right) - Math.max(p.left, q.left) > 2 && Math.min(p.bottom, q.bottom) - Math.max(p.top, q.top) > 4) found.push(`${svg.id}: "${a}" over "${b}"`);
    }));
  }
  return found.slice(0, 20);
})()"#;

/// A lab with real runs, with failures, a change of version, and names that want to break the page; and the demo.
fn full() -> (tempfile::TempDir, lab_core::lab::Lab) {
    let (folder, lab) = lab();
    let odd = "a very long name of an arm <b onmouseover=alert(1)>that somebody wrote</b> without thinking of anybody";
    experiment(
        &lab,
        "EXP-0001",
        &format!("[[arm]]\nname = \"A\"\nrole = \"baseline\"\n[[arm]]\nname = \"C\"\n[[arm]]\nname = \"{odd}\"\n"),
    );
    let mut runs = Vec::new();
    for n in 0..14_u32 {
        let luck = 1.0 + f64::from(n * 5 % 7) * 0.02;
        for (arm, takes, short) in [("A", 600_000.0, "a"), ("C", 380_000.0, "c"), (odd, 610_000.0, "o")] {
            let mut one = run(&format!("r-{short}-{n:02}"), "EXP-0001", arm, n, takes * luck);
            one.task = Some(["EP-01", "EP-02"][n as usize % 2].into());
            if n >= 7 {
                one.environment.claude.as_mut().unwrap().version = Some("2.1.360".into());
            }
            runs.push(if n % 6 == 5 && short != "c" { failed(one, lab_core::run::Outcome::TimedOut) } else { one });
        }
    }
    write(&lab, &runs);
    // Both versions count here: it is what the page has to show.
    let file = lab.experiments().join("EXP-0001.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("varies = [\"claude.version\"]\n{text}")).unwrap();
    said(&lab, &["demo"], 0);
    (folder, lab)
}

#[test]
fn it_opens_by_itself_fits_and_can_be_read() {
    let Some(program) = browser() else {
        eprintln!("skipped: there is no Chrome or Chromium here");
        return;
    };
    let (folder, lab) = full();
    let file = folder.path().join("page.html");
    said(&lab, &["dashboard", "export", file.to_str().unwrap()], 0);
    let pictures = std::env::var_os("CC_REPORT_PICTURES").map(PathBuf::from);
    if let Some(folder) = &pictures {
        std::fs::create_dir_all(folder).unwrap();
    }
    let mut browser = Browser::start(&program);
    let url = format!("file://{}", file.display());

    for (wide, tall) in [(1400, 1000), (400, 860)] {
        for scheme in ["light", "dark"] {
            browser.look_as(wide, tall, scheme);
            for dataset in ["real", "demo"] {
                let name = format!("{dataset}-{scheme}-{wide}");
                // Only what comes after the # is new, and for that nobody opens a page again.
                browser.ask("Page.navigate", json!({ "url": "about:blank" }));
                browser.open(&format!("{url}#dataset={dataset}"));
                browser.quiet(&name);
                if let Some(folder) = &pictures {
                    browser.picture(folder, &name);
                }
                let out = browser.run(STICKS_OUT);
                assert_eq!(out, json!([]), "{name}");
                let shown = browser.run("document.body.innerText");
                let shown = shown.as_str().unwrap();
                assert_eq!(shown.contains("DEMO: these numbers are invented"), dataset == "demo", "{name}");
                let parts: &[&str] = if dataset == "demo" {
                    &[
                        "2.45x",
                        "9 of 10",
                        "10 of 10",
                        "10 repetitions",
                        "Timeline by agent",
                        "Where the time went",
                        "What each agent did",
                        "Tool calls",
                        "own process",
                        "native agent",
                        "Heat, worst",
                        "Memory, most",
                    ]
                } else {
                    &["12 of 14", "Every run, by tvc_ms", "task by task", "After each change", "<b onmouseover="]
                };
                for part in parts {
                    assert!(shown.contains(part), "{name}: {part}\n{shown}");
                }
                // Nobody is left with only colours: each drawing has its numbers as a table.
                let alone = "[...document.querySelectorAll('figure')].filter((f) => !f.querySelector('details') && \
                             !f.closest('section').querySelector('details')).length";
                assert_eq!(browser.run(alone), 0, "{name}");
            }
        }
    }

    // Every table opened, on a narrow screen.
    browser.run("document.querySelectorAll('details').forEach((one) => { one.open = true; })");
    browser.until("[...document.querySelectorAll('details')].every((one) => one.childElementCount > 1)");
    assert_eq!(browser.run(STICKS_OUT), json!([]));

    // All the agents, for who asks.
    let rows = "document.querySelectorAll('.people tbody tr').length";
    assert_eq!(browser.run(rows), 12);
    browser.run("document.getElementById('agents').click()");
    browser.until(&format!("{rows} === 49"));
    assert_eq!(browser.run(STICKS_OUT), json!([]));

    // The keyboard gets everywhere that the pointer does.
    let keys = "(() => { const svg = document.getElementById('timeline'); svg.focus(); \
                for (const key of ['ArrowRight', 'ArrowRight', 'ArrowDown', 'ArrowDown']) \
                svg.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true })); \
                return [document.activeElement.id, document.getElementById('tip').hidden, document.getElementById('said').textContent]; })()";
    let told = browser.run(keys);
    assert_eq!((&told[0], &told[1]), (&json!("timeline"), &json!(false)), "{told}");
    assert!(told[2].as_str().unwrap().contains("Explore demo-01"), "{told}");

    for (metric, value, words) in NUMBERS {
        let script = format!("ccLab.number({}, {value:?})", json!(metric));
        assert_eq!(browser.run(&script), json!(words), "{metric} {value}");
    }
    browser.quiet("at the end");
}

/// The same as in `say.rs`.
const NUMBERS: &[(&str, f64, &str)] = cc_report::say::EXAMPLES;

#[test]
fn it_follows_a_run_while_it_goes_on() {
    use lab_core::event::{Body, Event, Source};
    use lab_core::{Clock, SystemClock};
    use std::io::BufRead;
    let Some(program) = browser() else {
        eprintln!("skipped: there is no Chrome or Chromium here");
        return;
    };
    let (_folder, lab) = lab();
    let mut server = command(lab.root())
        .args(["dashboard", "serve", "--port", "0", "--json"])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    BufReader::new(server.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let url = serde_json::from_str::<Value>(&line).unwrap()["url"].as_str().unwrap().to_owned();

    let mut browser = Browser::start(&program);
    browser.look_as(1400, 1000, "light");
    browser.open(&url);
    browser.until("document.body.innerText.includes('Nobody has measured anything yet')");
    let folder = lab.run(&"r-live".into());
    std::fs::create_dir_all(&folder).unwrap();
    let mut events = lab_core::jsonl::Writer::open(folder.join("events.jsonl")).unwrap();
    let start = SystemClock.now();
    events.write(&Event::new(start, Source::Harness, Body::PromptSent)).unwrap();
    events
        .write(&Event::new(start.plus(Duration::from_secs(2)), Source::Cli, Body::RequestStarted { model: None }))
        .unwrap();
    browser.until("document.body.innerText.includes('A run that goes on')");
    // A test that asks nobody for a turn is a build all the same, and how long it waited nobody knows.
    let says = serde_json::json!({ "tool_name": "Bash", "tool_use_id": "t-1", "bash_command_class": "test" });
    let test = Body::Span(lab_core::event::Span {
        name: "claude_code.tool".into(),
        trace_id: "trace".into(),
        span_id: "s-1".into(),
        parent_span_id: None,
        duration_ns: 60_000_000_000,
        failed: false,
        attributes: says.as_object().unwrap().clone().into_iter().collect(),
    });
    events.write(&Event::new(start.plus(Duration::from_secs(3)), Source::Otel, test)).unwrap();
    browser.until(
        "[...document.querySelectorAll('.tiles div')].some((tile) => \
         /^Builds now~1waited /.test(tile.textContent))",
    );
    write(&lab, &[run("r-live", "EXP-0001", "A", 0, 5000.0)]);
    browser.until("document.body.innerText.includes('Time to verified completion')");
    browser.until("!document.body.innerText.includes('A run that goes on')");
    browser.quiet("live");
    let _ = server.kill();
    let _ = server.wait();
}
