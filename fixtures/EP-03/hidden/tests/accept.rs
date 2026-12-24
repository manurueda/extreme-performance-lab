//! One test for each report, and one for what worked and has to go on working.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// A file that goes away with its test.
struct File(PathBuf);

impl File {
    fn new(text: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let name = format!("hours-hidden-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed));
        let path = std::env::temp_dir().join(name);
        std::fs::write(&path, text).unwrap();
        Self(path)
    }

    /// What it ends with, what it says, and what it complains about. Whoever does not end in 20 seconds is hanging.
    fn run(&self, arguments: &[&str]) -> (Option<i32>, String, String) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_hours"))
            .arg(&self.0)
            .args(arguments)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let began = Instant::now();
        // What these tests ask for fits in a pipe, so nobody has to read while it runs.
        while child.try_wait().unwrap().is_none() {
            if began.elapsed() > Duration::from_secs(20) {
                child.kill().unwrap();
                child.wait().unwrap();
                panic!("{arguments:?} does not end");
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let output = child.wait_with_output().unwrap();
        let text = |bytes| String::from_utf8(bytes).unwrap();
        (output.status.code(), text(output.stdout), text(output.stderr))
    }

    fn says(&self, arguments: &str) -> String {
        let arguments: Vec<_> = arguments.split_whitespace().collect();
        let (code, said, complaint) = self.run(&arguments);
        assert_eq!(code, Some(0), "{arguments:?}: {complaint}");
        said
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn says(text: &str, arguments: &str) -> String {
    File::new(text).says(arguments)
}

#[test]
fn report_01_a_night_shift() {
    let text = "rate a 10\nround a 15\n2026-03-03\n 22:00-02:00 a\n 23:59-00:01 b\n 0:00-23:59 c\n 12:00-12:00 d\n";
    let expected = "   23:59  c\n    4:00  a\n    0:02  b\n    0:00  d\n   28:01  total\n";
    assert_eq!(says(text, "report"), expected);
    assert_eq!(says(text, "report --by day"), "   28:01  2026-03-03\n   28:01  total\n");
    assert!(says(text, "invoice a").ends_with("\nHours   4:00\nRate    10.00\nTotal   40.00\n"));
    assert!(says(text, "export").contains("2026-03-03,22:00,02:00,240,a,,\n"));
}

#[test]
fn report_02_weeks() {
    // The day, and its week by ISO 8601.
    let days = [
        ("2015-12-31", "2015-W53"),
        ("2016-01-03", "2015-W53"),
        ("2016-01-04", "2016-W01"),
        ("2018-12-30", "2018-W52"),
        ("2018-12-31", "2019-W01"),
        ("2020-12-31", "2020-W53"),
        ("2021-01-01", "2020-W53"),
        ("2021-01-04", "2021-W01"),
        ("2022-01-01", "2021-W52"),
        ("2023-01-01", "2022-W52"),
        ("2023-01-02", "2023-W01"),
        ("2024-12-29", "2024-W52"),
        ("2024-12-30", "2025-W01"),
        ("2026-03-01", "2026-W09"),
        ("2026-03-02", "2026-W10"),
        ("2027-01-01", "2026-W53"),
        ("2028-12-31", "2028-W52"),
        ("2029-01-01", "2029-W01"),
    ];
    for (day, week) in days {
        assert_eq!(
            says(&format!("{day}\n 9:00-10:00 a\n"), "report --by week"),
            format!("    1:00  {week}\n    1:00  total\n")
        );
    }
    // Both days of the same week are in the same line, whatever their year.
    let text = "2024-12-31\n 9:00-10:00 a\n2025-01-01\n 9:00-10:00 a\n";
    assert_eq!(says(text, "report --by week"), "    2:00  2025-W01\n    2:00  total\n");
}

#[test]
fn report_03_a_cent() {
    let total = |text: &str, arguments: &str| {
        let said = says(text, arguments);
        said.lines().last().unwrap().strip_prefix("Total   ").unwrap().to_owned()
    };
    let calls =
        "rate a 10\n2026-02-02\n 9:00-9:20 a\n 10:00-10:20 a\n2026-02-05\n 11:00-11:20 a\n2026-03-01\n 9:00-9:20 a\n";
    assert_eq!(total(calls, "invoice a --to 2026-02-28"), "10.00");
    assert_eq!(total(calls, "invoice a"), "13.33");
    // Too much is as wrong as too little: three times half a cent, which goes up.
    let half = "rate a 0.10\n2026-02-02\n 9:00-9:03 a\n 9:10-9:13 a\n 9:20-9:23 a\n";
    assert_eq!(total(half, "invoice a"), "0.02");
    assert_eq!(total("rate a 0.10\n2026-02-02\n 9:00-9:03 a\n", "invoice a"), "0.01");
    assert_eq!(total("rate a 0.10\n2026-02-02\n 9:00-9:02 a\n", "invoice a"), "0.00");
    // The minutes of each entry are rounded as always, before anything else.
    assert_eq!(total("rate a 10\nround a 15\n2026-02-02\n 9:00-9:20 a\n 10:00-10:20 a\n", "invoice a"), "10.00");
    assert_eq!(total("rate a 10\n2026-02-02\n", "invoice a"), "0.00");
}

#[test]
fn report_04_accents() {
    // 32 characters fit, whatever their bytes, and 33 do not.
    let fits = "ñ".repeat(32);
    let long = format!("a{}", "é".repeat(32));
    let cut = format!("a{}…", "é".repeat(30));
    let text = format!(
        "2026-03-02\n 8:00-9:00 a #x {fits}\n 9:00-10:00 añil #x {long}\n 10:00-11:00 b #x 会議\n 11:00-12:00 b #x short\n"
    );
    let row =
        |hour: &str, project: &str, note: &str| format!("2026-03-02 {hour}  1:00  {project:<4}  {note:<32}  #x\n");
    let expected = row("08:00-09:00", "a", &fits)
        + &row("09:00-10:00", "añil", &cut)
        + &row("10:00-11:00", "b", "会議")
        + &row("11:00-12:00", "b", "short");
    assert_eq!(says(&text, "show"), expected);
    // The byte 31 is in the middle of each letter of these, one after another.
    for before in 0..4 {
        let note = format!("{}{}", "a".repeat(before), "🦀".repeat(40));
        let shown = says(&format!("2026-03-02\n 8:00-9:00 a {note}\n"), "show");
        assert_eq!(
            shown,
            format!("2026-03-02 08:00-09:00  1:00  a  {}{}…\n", "a".repeat(before), "🦀".repeat(31 - before))
        );
    }
}

#[test]
fn report_05_whole_tags() {
    let text = "2026-03-02\n 1:00-2:00 a #devops\n 3:00-5:00 b #Dev\n 5:00-9:00 c #x #dev Note\n 9:00-17:00 d #mydev About #dev\n";
    let expected = "    4:00  c\n    2:00  b\n    6:00  total\n";
    for tag in ["dev", "#dev", "DEV"] {
        assert_eq!(says(text, &format!("report --tag {tag}")), expected, "{tag}");
    }
    assert_eq!(says(text, "report --tag devops"), "    1:00  a\n    1:00  total\n");
    assert_eq!(says(text, "report --tag de"), "    0:00  total\n");
    assert_eq!(says("2026-03-02\n 1:00-2:00 a #ÑU\n", "report --tag ñu"), "    1:00  a\n    1:00  total\n");
}

#[test]
fn report_06_quotes() {
    let text = "2026-03-02\n 9:00-10:00 a #\"t\" Review of the \"final\" version\n 10:00-11:00 b,c \"x\", y\n 11:00-12:00 d It's 5 o'clock\n";
    let expected = "date,from,to,minutes,project,tags,note\n\
        2026-03-02,09:00,10:00,60,a,\"\"\"t\"\"\",\"Review of the \"\"final\"\" version\"\n\
        2026-03-02,10:00,11:00,60,\"b,c\",,\"\"\"x\"\", y\"\n\
        2026-03-02,11:00,12:00,60,d,,It's 5 o'clock\n";
    assert_eq!(says(text, "export"), expected);
}

#[test]
fn report_07_a_file_without_an_end() {
    let added = "2026-03-03\n  09:00-10:00 b #x hello\n";
    let add = "add 2026-03-03 9:00-10:00 b #x hello";
    for (before, after) in [
        ("2026-03-02\n 9:00-10:00 a last", "2026-03-02\n 9:00-10:00 a last\n"),
        ("2026-03-02\n 9:00-10:00 a last\n", "2026-03-02\n 9:00-10:00 a last\n"),
        ("2026-03-02\n 9:00-10:00 a fí", "2026-03-02\n 9:00-10:00 a fí\n"),
        ("# Only this\n\n", "# Only this\n\n"),
        ("", ""),
    ] {
        let file = File::new(before);
        assert_eq!(file.says(add), "");
        file.says(add);
        let expected = format!("{after}{added}{added}");
        assert_eq!(std::fs::read_to_string(&file.0).unwrap(), expected, "after {before:?}");
        file.says("report");
    }
    // One that is not there yet.
    let file = File::new("");
    std::fs::remove_file(&file.0).unwrap();
    file.says(add);
    assert_eq!(std::fs::read_to_string(&file.0).unwrap(), added);
}

#[test]
fn report_08_backwards() {
    let file = File::new("rate a 1\n2026-03-02\n 9:00-10:00 a\n");
    for command in ["report --by day", "report", "report --by week", "show", "export", "invoice a"] {
        for (from, to) in [("2026-03-31", "2026-03-01"), ("2026-03-02", "2026-03-01"), ("2027-01-01", "2026-12-31")] {
            // In both orders of the options, because it does not matter which one comes first.
            for range in [["--from", from, "--to", to], ["--to", to, "--from", from]] {
                let arguments: Vec<_> = command.split(' ').chain(range).collect();
                let (code, said, complaint) = file.run(&arguments);
                assert_eq!((code, said.as_str(), complaint.is_empty()), (Some(2), "", false), "{arguments:?}");
            }
        }
    }
    let one = "    1:00  2026-03-02\n    1:00  total\n";
    assert_eq!(file.says("report --by day --from 2026-03-02 --to 2026-03-02"), one);
    assert_eq!(file.says("report --by day --from 2026-03-02"), one);
    assert_eq!(file.says("report --by day --from 2026-03-03"), "    0:00  total\n");
    let around =
        "    0:00  2026-02-28\n    0:00  2026-03-01\n    1:00  2026-03-02\n    0:00  2026-03-03\n    1:00  total\n";
    assert_eq!(file.says("report --by day --from 2026-02-28 --to 2026-03-03"), around);
}

#[test]
fn report_09_always_the_same_order() {
    let names = ["kiwi", "fig", "Pear", "apple", "lime", "date", "plum", "grape", "melon", "quince", "ñame"];
    let mut text = String::from("2026-03-02\n");
    names.iter().for_each(|name| text.push_str(&format!(" 9:00-10:00 {name} #{name}\n")));
    text.push_str(" 9:00-11:00 zebra #zebra\n 9:00-9:30 almond #almond\n");
    let sorted = ["Pear", "apple", "date", "fig", "grape", "kiwi", "lime", "melon", "plum", "quince", "ñame"];
    let mut expected = String::from("    2:00  zebra\n");
    sorted.iter().for_each(|name| expected.push_str(&format!("    1:00  {name}\n")));
    expected.push_str("    0:30  almond\n   13:30  total\n");
    for _ in 0..5 {
        for by in ["project", "tag"] {
            assert_eq!(says(&text, &format!("report --by {by}")), expected, "{by}");
        }
    }
}

#[test]
fn report_10_the_line_of_the_mistake() {
    for (text, line) in [
        ("# One\n\n# Three\nrate a 1\n\n2026-03-02\n  # Seven\n 9:00-10:00 a\n\n 9:00-25:00 a\n", 10),
        ("wrong\n", 1),
        ("\n\nwrong", 3),
        ("2026-03-02\r\n\r\n 9:00-10:00\r\n", 3),
        ("\n9:00-10:00 a\n2026-03-02\n", 2),
        ("#\n#\nround a 0\nwrong\n", 3),
    ] {
        let (code, said, complaint) = File::new(text).run(&["report"]);
        assert_eq!((code, said.as_str()), (Some(1), ""), "{text:?}");
        assert!(complaint.starts_with(&format!("hours: line {line}: ")), "{text:?}: {complaint}");
    }
}

/// What nobody complained about.
#[test]
fn everything_else_is_as_it_was() {
    let text = "\
# My hours
rate acme 75.5
round acme 15
rate idle 1

2026-03-04
  10:00-11:07 internal Accounts   of  the month
2026-03-02
  13:15-17:05 acme #design #Meeting Call, long
  09:00-12:31 acme #design Sketches
  9:00-9:10 internal
";
    let expected = "    7:45  acme\n    1:17  internal\n    9:02  total\n";
    assert_eq!(says(text, "report"), expected);
    assert_eq!(says(text, "report --by project"), expected);
    assert_eq!(
        says(text, "report --by tag"),
        "    7:45  design\n    4:00  Meeting\n    1:17  (none)\n    9:02  total\n"
    );
    let days = "    7:55  2026-03-02\n    0:00  2026-03-03\n    1:07  2026-03-04\n    9:02  total\n";
    assert_eq!(says(text, "report --by day"), days);
    assert_eq!(says(text, "report --by week --tag meeting"), "    4:00  2026-W10\n    4:00  total\n");
    let shown = "\
2026-03-02 09:00-12:31  3:45  acme      Sketches               #design
2026-03-02 09:00-09:10  0:10  internal
2026-03-02 13:15-17:05  4:00  acme      Call, long             #design #Meeting
2026-03-04 10:00-11:07  1:07  internal  Accounts of the month
";
    assert_eq!(says(text, "show"), shown);
    let exported = "\
date,from,to,minutes,project,tags,note
2026-03-02,09:00,12:31,225,acme,design,Sketches
2026-03-02,09:00,09:10,10,internal,,
2026-03-02,13:15,17:05,240,acme,design Meeting,\"Call, long\"
2026-03-04,10:00,11:07,67,internal,,Accounts of the month
";
    assert_eq!(says(text, "export"), exported);
    assert_eq!(says(text, "export --from 2026-03-05"), "date,from,to,minutes,project,tags,note\n");
    let invoice = "Invoice for acme\n\n2026-03-02    7:45\n\nHours   7:45\nRate    75.50\nTotal   585.13\n";
    assert_eq!(says(text, "invoice acme"), invoice);
    assert_eq!(says(text, "invoice idle"), "Invoice for idle\n\n\nHours   0:00\nRate    1.00\nTotal   0.00\n");
    assert_eq!(says("", "report"), "    0:00  total\n");
    assert_eq!(says("", "show"), "");

    let file = File::new(text);
    for (arguments, code) in [
        (&["invoice", "internal"][..], 2),
        (&["invoice"], 2),
        (&["report", "acme"], 2),
        (&["report", "--by", "moon"], 2),
        (&["report", "--from", "2026-02-30"], 2),
        (&["report", "--from"], 2),
        (&["report", "--colour", "red"], 2),
        (&["dance"], 2),
        (&[], 2),
        (&["add", "2026-03-05", "9:00-10:00"], 2),
        (&["add", "2026-03-05", "9:00-24:00", "acme"], 2),
        (&["add", "2026-03-05", "9:00-10:00", "two words"], 2),
    ] {
        let (found, said, complaint) = file.run(arguments);
        assert_eq!((found, said.as_str()), (Some(code), ""), "{arguments:?}");
        assert!(!complaint.is_empty(), "{arguments:?}");
    }
    assert_eq!(std::fs::read_to_string(&file.0).unwrap(), text, "nothing was added");
    file.run(&["add", "2026-03-05", "9:00-10:00", "acme", "#a", "b  c", "d"]);
    assert_eq!(std::fs::read_to_string(&file.0).unwrap(), format!("{text}2026-03-05\n  09:00-10:00 acme #a b c d\n"));
    std::fs::remove_file(&file.0).unwrap();
    assert_eq!(file.run(&["report"]).0, Some(1));
}
