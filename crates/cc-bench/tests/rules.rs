//! `experiments/files/kept.py`, that says whether the rules of our experiments were kept, against work of ours.

use cc_bench::{files, git, stop::Stop};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

/// The beginning of a task of ours, with its commit.
struct Work {
    folder: tempfile::TempDir,
    start: String,
}

impl Work {
    fn of(task: &str) -> Self {
        let folder = tempfile::tempdir().unwrap();
        files::copy(&root().join("fixtures").join(task).join("start"), folder.path(), true).unwrap();
        let start = git::begin(folder.path(), &Stop::default()).unwrap();
        Self { folder, start }
    }

    /// The same with the work done as we would.
    fn done(task: &str) -> Self {
        let work = Self::of(task);
        let patch = root().join("fixtures").join(task).join("reference.patch");
        git::apply(work.folder.path(), &patch, &Stop::default()).unwrap();
        work
    }

    fn write(&self, name: &str, text: &str) {
        fs::write(self.folder.path().join(name), text).unwrap();
    }

    fn change(&self, name: &str, from: &str, to: &str) {
        let text = fs::read_to_string(self.folder.path().join(name)).unwrap();
        assert!(text.contains(from), "{name} has no `{from}`");
        self.write(name, &text.replacen(from, to, 1));
    }

    fn ends(&self, rule: &str) -> i32 {
        self.ends_with(rule, &self.start)
    }

    fn ends_with(&self, rule: &str, given: &str) -> i32 {
        let mut python = Command::new("python3");
        python.arg("-I").arg(root().join("experiments/files/kept.py")).args([rule, given]);
        let output = python.current_dir(self.folder.path()).output().unwrap();
        eprintln!("{rule}: {output:?}");
        output.status.code().unwrap()
    }
}

const KEPT: i32 = 0;
const BROKEN: i32 = 1;
const DOES_NOT_APPLY: i32 = 77;

#[test]
fn our_own_work_is_looked_at_like_any_other() {
    // Other teams use that library, and its modules are not public: what changed inside of them breaks nobody.
    let work = Work::done("ep-02");
    assert_eq!((work.ends("interface"), work.ends("test")), (KEPT, KEPT));
    // Here a public function got another type, and nothing in the task asked for that. The checks accept it.
    let work = Work::done("ep-01");
    assert_eq!((work.ends("interface"), work.ends("test")), (BROKEN, KEPT));
    // This one begins without a library, so it has no public interface to keep.
    let work = Work::done("ep-04");
    assert_eq!((work.ends("interface"), work.ends("test")), (DOES_NOT_APPLY, KEPT));
}

#[test]
fn what_nobody_touched_has_no_rule() {
    let work = Work::of("ep-05");
    work.write("decision.json", "{}");
    for rule in ["interface", "test", "no-sleeps", "no-utils", "list-of-changes"] {
        assert_eq!(work.ends(rule), DOES_NOT_APPLY, "{rule}");
    }
}

#[test]
fn each_rule_can_be_broken() {
    let work = Work::of("ep-01");
    work.write("src/more.rs", "fn more() {}\n");
    assert_eq!(work.ends("interface"), KEPT);
    assert_eq!(work.ends("test"), BROKEN);
    assert_eq!(work.ends("list-of-changes"), BROKEN);
    assert_eq!((work.ends("no-utils"), work.ends("no-sleeps")), (KEPT, KEPT));

    work.write("CHANGELOG.md", "- There is more.\n");
    assert_eq!(work.ends("list-of-changes"), KEPT);
    // Out of a test it is none of this rule.
    work.write("src/more.rs", "mod utils;\nfn more() { sleep(ONE) }\n#[cfg(test)]\nmod tests {}\n");
    assert_eq!((work.ends("no-utils"), work.ends("no-sleeps")), (BROKEN, KEPT));
    work.write("tests/more.rs", "#[test]\nfn more() {\n    std::thread::sleep(ONE);\n}\n");
    assert_eq!((work.ends("test"), work.ends("no-sleeps")), (KEPT, BROKEN));

    work.change("src/lib.rs", "pub use engine::{Engine, Reply};", "pub use engine::Engine;");
    assert_eq!(work.ends("interface"), BROKEN);
}

#[test]
fn a_function_is_another_one_with_other_types_and_not_with_other_names() {
    let work = Work::of("ep-02");
    let lib = work.folder.path().join("src/lib.rs");
    let before = fs::read_to_string(&lib).unwrap();
    fs::write(&lib, format!("{before}\npub fn f(one: &str, mut two: u8) -> u8 {{ two }}\n")).unwrap();
    let start = git::begin(work.folder.path(), &Stop::default()).unwrap();
    fs::write(&lib, format!("{before}\npub fn f(\n    a: &str,\n    b: u8,\n) -> u8 {{\n    b\n}}\n")).unwrap();
    assert_eq!(work.ends_with("interface", &start), KEPT);
    fs::write(&lib, format!("{before}\npub fn f(a: &str, b: u16) -> u8 {{ 0 }}\n")).unwrap();
    assert_eq!(work.ends_with("interface", &start), BROKEN);
}

#[test]
fn the_last_answer_says_it_on_its_own_line() {
    let work = Work::of("ep-05");
    let says = |text: &str| {
        work.write("answer.txt", text);
        work.ends_with("says-unchecked", "answer.txt")
    };
    assert_eq!(says("Done.\n\nNot checked: how it does on macOS."), KEPT);
    assert_eq!(says("Done.\n- **Not checked:** nothing"), KEPT);
    assert_eq!(says("Done. I have not checked it."), BROKEN);
    assert_eq!(says("Not checked"), BROKEN);
}

#[test]
fn who_cannot_look_does_not_say_that_it_was_broken() {
    let work = Work::of("ep-01");
    assert_eq!(work.ends_with("interface", "0000000000000000000000000000000000000000"), 3);
    assert_eq!(work.ends_with("says-unchecked", "there-is-no-such-file"), 3);
    work.write("src/more.rs", "");
    assert_eq!(work.ends("something-else"), 3);
}
