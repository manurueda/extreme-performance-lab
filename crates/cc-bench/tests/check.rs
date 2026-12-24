//! `cc-bench check`, as whoever writes a task uses it.

use std::fs;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

const TASK: &str = r#"
id = "EP-90"
title = "Say hello"
size = "small"
split = "development"
reference = "reference.patch"
timeout_s = 60

[[start]]
from = "folder"
path = "start"

[[setup]]
command = ["sh", "-c", "mkdir out && echo ready > out/ready"]

[[check]]
name = "it was ready"
command = ["test", "-f", "out/ready"]

[[check]]
name = "it says hello"
command = ["sh", "tests/hello.sh"]
hidden = "hidden"
"#;

const PATCH: &str = "\
--- a/hello.txt
+++ b/hello.txt
@@ -1 +1 @@
-bye
+hello
";

/// A lab with a good task, for each test to break it.
struct Fixture {
    folder: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let made = Self { folder: tempfile::tempdir().unwrap() };
        made.write("lab.toml", "");
        for (name, text) in [
            ("task.toml", TASK),
            ("prompt.md", "Make hello.txt say hello."),
            ("reference.patch", PATCH),
            ("start/hello.txt", "bye\n"),
            ("start/.gitignore", "out/\n"),
            ("start/tests/hello.sh", "exit 0\n"),
            ("hidden/tests/hello.sh", "# nobody was shown this one\ntest \"$(cat hello.txt)\" = hello\n"),
        ] {
            made.write(&format!("fixtures/ep-90/{name}"), text);
        }
        made
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.folder.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    fn replace(&self, from: &str, to: &str) {
        assert!(TASK.contains(from));
        self.write("fixtures/ep-90/task.toml", &TASK.replace(from, to));
    }

    fn check(&self, more: &[&str]) -> (Option<i32>, String) {
        let Output { status, stdout, stderr } = command(self.folder.path(), more).output().unwrap();
        let text = String::from_utf8(stdout).unwrap();
        eprintln!("{text}{}", String::from_utf8_lossy(&stderr));
        (status.code(), text)
    }
}

fn command(lab: &Path, more: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cc-bench"));
    command.arg("--lab").arg(lab).arg("check").args(more);
    command
}

#[test]
fn a_good_task_fails_before_and_passes_after() {
    let lab = Fixture::new();
    let (code, text) = lab.check(&["--repeat", "2"]);
    assert_eq!(code, Some(0));
    assert!(text.contains("good EP-90"), "{text}");
    assert!(text.contains("fails 1 of 2 (it says hello)"), "{text}");
    assert_eq!(text.matches("passes 2 of 2").count(), 2, "{text}");
    assert!(!text.contains("warning"), "{text}");
    for only in ["--beginning-only", "--reference-only", "--read-only"] {
        assert_eq!(lab.check(&["EP-90", only]).0, Some(0), "{only}");
    }
    let (code, json) = lab.check(&["--json", "ep-90"]);
    let report: serde_json::Value = serde_json::from_str(json.trim()).unwrap();
    assert_eq!(code, Some(0));
    assert_eq!(report["ok"], true);
    assert_eq!(report["beginning"][1]["passed"], false);
    assert_eq!(report["reference"][0][1]["passed"], true);
}

#[test]
fn a_task_with_nothing_to_do_is_bad() {
    let lab = Fixture::new();
    lab.write("fixtures/ep-90/start/hello.txt", "hello\n");
    let (code, text) = lab.check(&[]);
    assert_eq!(code, Some(1));
    assert!(text.contains("the beginning passes every check"), "{text}");
}

#[test]
fn a_reference_that_does_not_do_it_is_bad() {
    let lab = Fixture::new();
    lab.write("fixtures/ep-90/reference.patch", &PATCH.replace("+hello", "+hullo"));
    let (code, text) = lab.check(&[]);
    assert_eq!(code, Some(1));
    assert!(text.contains("with the reference, the check `it says hello` ended with 1"), "{text}");
    lab.write("fixtures/ep-90/reference.patch", &PATCH.replace("-bye", "-something else"));
    assert!(lab.check(&[]).1.contains("is not a patch over the beginning"));
}

#[test]
fn what_is_hidden_is_not_shown() {
    let lab = Fixture::new();
    let hidden = "# nobody was shown this one\ntest \"$(cat hello.txt)\" = hello\n";
    lab.write("fixtures/ep-90/start/notes/copy.txt", hidden);
    let (code, text) = lab.check(&[]);
    assert_eq!(code, Some(1));
    assert!(text.contains("Claude Code gets notes/copy.txt, which is the hidden hidden/tests/hello.sh"), "{text}");

    let lab = Fixture::new();
    lab.replace("path = \"start\"", "path = \".\"");
    let (code, text) = lab.check(&["--read-only"]);
    assert_eq!(code, Some(1));
    for file in ["hidden", "reference.patch", "prompt.md", "task.toml"] {
        assert!(text.contains(&format!("{file} is inside of")), "{file}: {text}");
    }
}

#[test]
fn files_that_make_no_sense_are_said_all_at_once() {
    let lab = Fixture::new();
    lab.write("fixtures/ep-90/prompt.md", "\n");
    lab.write("fixtures/ep-90/reference.patch", "");
    lab.write("fixtures/ep-90/start/target/x", "");
    lab.replace("timeout_s = 60", "timeout_s = 1e9");
    let (code, text) = lab.check(&["--read-only"]);
    assert_eq!(code, Some(1));
    for problem in ["prompt.md is empty", "reference.patch is empty", "1000000000 seconds", "left behind"] {
        assert!(text.contains(problem), "{problem}: {text}");
    }
    lab.write("fixtures/ep-90/task.toml", "id = 3");
    assert_eq!(lab.check(&[]).0, Some(1));
}

#[test]
fn a_check_or_a_setup_that_cannot_run_is_not_a_failure_of_the_work() {
    let lab = Fixture::new();
    lab.replace(r#"["sh", "tests/hello.sh"]"#, r#"["no-such-program"]"#);
    let (code, text) = lab.check(&[]);
    assert_eq!(code, Some(1));
    assert!(text.contains("`no-such-program` cannot be started"), "{text}");
    lab.replace("mkdir out", "echo nothing here && false");
    let (code, text) = lab.check(&[]);
    assert_eq!(code, Some(1));
    assert!(text.contains("of the setup ended with 1") && text.contains("nothing here"), "{text}");
}

#[test]
fn the_checks_do_not_get_our_secrets() {
    let lab = Fixture::new();
    lab.replace(
        r#"["test", "-f", "out/ready"]"#,
        r#"["sh", "-c", "test -z \"$SOME_API_KEY$ANTHROPIC_BASE_URL$CARGO_TARGET_DIR\" && test \"$PLAIN\" = yes"]"#,
    );
    let mut command = command(lab.folder.path(), &[]);
    command.env("SOME_API_KEY", "x").env("ANTHROPIC_BASE_URL", "x").env("CARGO_TARGET_DIR", "x").env("PLAIN", "yes");
    let output = command.output().unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", String::from_utf8_lossy(&output.stdout));
}

#[test]
fn what_is_not_there_is_an_error() {
    let lab = Fixture::new();
    assert_eq!(lab.check(&["EP-91"]).0, Some(2));
    assert_eq!(lab.check(&["--no-such-option"]).0, Some(2));
    let empty = tempfile::tempdir().unwrap();
    assert_eq!(command(empty.path(), &[]).output().unwrap().status.code(), Some(2));
}

#[test]
fn copies_are_not_inside_of_another_repository() {
    let lab = Fixture::new();
    fs::create_dir(lab.folder.path().join(".git")).unwrap();
    let inside = lab.folder.path().join("work");
    let output = command(lab.folder.path(), &["--work", inside.to_str().unwrap()]).output().unwrap();
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("has a say in them"));
}

#[test]
fn ctrl_c_ends_everything_and_leaves_nothing() {
    let lab = Fixture::new();
    let work = tempfile::tempdir().unwrap();
    let there = lab.folder.path().join("there");
    lab.replace("mkdir out", &format!("echo $$ > '{}' && sleep 600", there.display()));
    let mut command = command(lab.folder.path(), &["--work", work.path().to_str().unwrap()]);
    let mut child = command.stdout(Stdio::null()).stderr(Stdio::null()).process_group(0).spawn().unwrap();
    let until = Instant::now() + Duration::from_secs(60);
    while !fs::read_to_string(&there).is_ok_and(|pid| pid.ends_with('\n')) {
        assert!(Instant::now() < until, "the setup never began");
        std::thread::sleep(Duration::from_millis(10));
    }
    let pid = rustix::process::Pid::from_child(&child);
    rustix::process::kill_process(pid, rustix::process::Signal::INT).unwrap();
    assert_eq!(child.wait().unwrap().code(), Some(130));
    assert_eq!(fs::read_dir(work.path()).unwrap().count(), 0);
    let setup: i32 = fs::read_to_string(there).unwrap().trim().parse().unwrap();
    let setup = rustix::process::Pid::from_raw(setup).unwrap();
    assert!(rustix::process::test_kill_process(setup).is_err());
}
