//! The program, from outside.

use std::path::PathBuf;
use std::process::{Command, Output};

const FILE: &str = "\
# My hours
rate acme 60
round acme 15

2026-03-02
  09:00-12:30 acme #design Sketches, first round
  13:15-17:05 acme #design #meeting Call
2026-03-04
  10:00-11:00 internal Accounts
";

/// A file of its own for each test, that goes away with it.
struct File(PathBuf);

impl File {
    fn new(name: &str, text: &str) -> Self {
        let path = std::env::temp_dir().join(format!("hours-{}-{name}.txt", std::process::id()));
        std::fs::write(&path, text).unwrap();
        Self(path)
    }

    fn run(&self, arguments: &str) -> Output {
        Command::new(env!("CARGO_BIN_EXE_hours")).arg(&self.0).args(arguments.split_whitespace()).output().unwrap()
    }

    fn says(&self, arguments: &str) -> String {
        let output = self.run(arguments);
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    }
}

impl Drop for File {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

#[test]
fn reports() {
    let file = File::new("reports", FILE);
    assert_eq!(file.says("report"), "    7:30  acme\n    1:00  internal\n    8:30  total\n");
    assert_eq!(
        file.says("report --by tag"),
        "    7:30  design\n    4:00  meeting\n    1:00  (none)\n    8:30  total\n"
    );
    let days = "    7:30  2026-03-02\n    0:00  2026-03-03\n    1:00  2026-03-04\n    8:30  total\n";
    assert_eq!(file.says("report --by day"), days);
    assert_eq!(file.says("report --by week --from 2026-03-03"), "    1:00  2026-W10\n    1:00  total\n");
}

#[test]
fn entries() {
    let file = File::new("entries", FILE);
    let shown = "\
2026-03-02 09:00-12:30  3:30  acme      Sketches, first round  #design
2026-03-02 13:15-17:05  4:00  acme      Call                   #design #meeting
2026-03-04 10:00-11:00  1:00  internal  Accounts
";
    assert_eq!(file.says("show"), shown);
    let exported =
        "date,from,to,minutes,project,tags,note\n2026-03-02,09:00,12:30,210,acme,design,\"Sketches, first round\"\n";
    assert_eq!(
        file.says("export --to 2026-03-02").lines().take(2).collect::<Vec<_>>(),
        exported.lines().collect::<Vec<_>>()
    );
}

#[test]
fn an_invoice() {
    let file = File::new("invoice", FILE);
    let expected = "Invoice for acme\n\n2026-03-02    7:30\n\nHours   7:30\nRate    60.00\nTotal   450.00\n";
    assert_eq!(file.says("invoice acme"), expected);
    assert_eq!(file.run("invoice internal").status.code(), Some(2));
}

#[test]
fn adding() {
    let file = File::new("adding", FILE);
    assert_eq!(file.says("add 2026-03-05 9:00-10:00 acme #call With Ana"), "");
    let shown = file.says("show --from 2026-03-05");
    assert_eq!(shown, "2026-03-05 09:00-10:00  1:00  acme  With Ana  #call\n");
    assert_eq!(file.run("add 2026-03-05 9:00 acme").status.code(), Some(2));
}

#[test]
fn mistakes() {
    let file = File::new("mistakes", "2026-03-02\n  9:00-10:00 acme\n  25:00-26:00 acme\n");
    let output = file.run("report");
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8(output.stderr).unwrap().contains("line 3"));
    assert_eq!(file.run("report --by moon").status.code(), Some(2));
    assert_eq!(file.run("nothing").status.code(), Some(2));
}
