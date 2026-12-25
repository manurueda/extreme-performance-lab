//! The program from outside, as somebody uses it.

use lab_core::experiment::Experiment;
use std::path::Path;
use std::process::Command;

/// What it ends with, what it answers and what it says to whoever watches.
fn run(folder: &Path, arguments: &[&str]) -> (i32, String, String) {
    let done = Command::new(env!("CARGO_BIN_EXE_cc-prompt")).args(arguments).current_dir(folder).output().unwrap();
    let text = |bytes: Vec<u8>| String::from_utf8(bytes).unwrap();
    (done.status.code().unwrap(), text(done.stdout), text(done.stderr))
}

fn json(text: &str) -> Vec<serde_json::Value> {
    text.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}

fn home(files: &[(&str, &str)]) -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = home.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    home
}

#[test]
fn ablation_first_shows_and_then_writes() {
    let home = home(&[("CLAUDE.md", "# Rules\n\n- Be brief.\n- Never push.\n")]);
    let (code, text, _) = run(home.path(), &["ablate", "CLAUDE.md"]);
    assert_eq!(code, 0);
    assert!(text.contains("without u2") && text.contains("it looks critical: `never`"), "{text}");
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 1);

    let all = [
        "ablate",
        "CLAUDE.md",
        "--out",
        "exp",
        "--id",
        "EXP-0100",
        "--owner",
        "ada",
        "--task",
        "EP-01,EP-02",
        "--model",
        "claude-opus-5-6",
        "--effort",
        "medium",
        "--json",
    ];
    let (code, text, problem) = run(home.path(), &all);
    assert_eq!(code, 0, "{problem}");
    assert_eq!(json(&text)[0]["runs"], 40);
    let made: Experiment = lab_core::read_toml(&home.path().join("exp/EXP-0100.toml")).unwrap();
    assert_eq!(made.problems(), Vec::<String>::new());
    assert_eq!(made.arms.len(), 2);
    // It is there now, and nothing is written over.
    let (code, _, problem) = run(home.path(), &all);
    assert_eq!(code, 2);
    assert!(problem.contains("nothing is written over"), "{problem}");
    assert_eq!(run(home.path(), &all[..4]).0, 2);
}

#[test]
fn a_part_goes_to_a_rule_only_with_its_files() {
    let home = home(&[("CLAUDE.md", "# Rules\n\n- Be brief.\n- Test each reader.\n")]);
    let words = ["ablate", "CLAUDE.md", "--do", "to-rule", "--only", "u3"];
    assert_eq!(run(home.path(), &words).0, 2);
    let (code, text, problem) = run(home.path(), &[&words[..], &["--paths", "src/**", "--paths", "tests/**"]].concat());
    assert!(code == 0 && text.contains("u3 as a rule"), "{text}{problem}");
    assert_eq!(run(home.path(), &["ablate", "CLAUDE.md", "--paths", "src/**"]).0, 2);
}

#[test]
fn the_answer_no_is_a_one_and_a_mistake_is_a_two() {
    let home = home(&[
        ("a.txt", "at 10:15\nthe rest\n"),
        ("b.txt", "at 10:16\nthe rest\n"),
        ("fine.md", "Be brief.\n"),
        ("bad.md", "- Always use tabs.\n- Never use tabs.\n"),
    ]);
    let (code, text, _) = run(home.path(), &["prefix", "a.txt", "b.txt"]);
    assert_eq!(code, 1);
    assert!(text.contains("line 1: time: 10:15 → 10:16"), "{text}");
    assert_eq!(run(home.path(), &["prefix", "a.txt", "a.txt"]).0, 0);
    assert_eq!(run(home.path(), &["prefix", "a.txt"]).0, 2);
    assert_eq!(run(home.path(), &["prefix", "a.txt", "gone.txt"]).0, 2);
    assert_eq!(run(home.path(), &["lint", "fine.md"]).0, 0);
    let (code, text, _) = run(home.path(), &["lint", "bad.md", "--json"]);
    assert_eq!((code, &json(&text)[0]["findings"][0]["what"]), (1, &"contradiction".into()));
    assert_eq!(run(home.path(), &["lint"]).0, 2);
}

#[test]
fn tasks_are_split_only_if_somebody_says_so() {
    let task = |number: u32| {
        format!(
            "id = \"EP-{number:02}\" # its name\ntitle = \"t\"\nsize = \"small\"\nsplit = \"development\"\ntimeout_s = 9\n\
             [[start]]\nfrom = \"folder\"\npath = \"repo\"\n[[check]]\nname = \"c\"\ncommand = [\"true\"]\n"
        )
    };
    let texts: Vec<(String, String)> =
        (0..6).map(|number| (format!("tasks/{number}/task.toml"), task(number))).collect();
    let files: Vec<(&str, &str)> = texts.iter().map(|(name, text)| (name.as_str(), text.as_str())).collect();
    let home = home(&files);
    let kept = || {
        let read = |(name, _): &(&str, &str)| std::fs::read_to_string(home.path().join(name)).unwrap();
        files.iter().filter(|one| read(one).contains("split = \"reserved\"")).count()
    };
    let (code, text, _) = run(home.path(), &["split", "tasks"]);
    assert_eq!((code, kept()), (0, 0));
    assert!(text.contains("--write"), "{text}");
    let (code, text, problem) = run(home.path(), &["split", "tasks", "--write", "--json"]);
    assert_eq!((code, kept(), json(&text).len()), (0, 2, 6), "{problem}");
    // Doing it again changes nothing.
    assert!(!run(home.path(), &["split", "tasks"]).1.contains("it was"));
}

#[test]
fn a_review_from_the_beginning_to_the_end() {
    let home = home(&[("a/1.md", "x"), ("a/2.md", "x"), ("b/1.md", "y"), ("b/2.md", "y")]);
    let make = [
        "review",
        "make",
        "--baseline",
        "old=a",
        "--candidate",
        "new=b",
        "--out",
        "out",
        "--key",
        "key",
        "--seed",
        "3",
    ];
    assert_eq!(run(home.path(), &make).0, 0);
    let open = ["review", "open", "--key", "key", "out/sheet.toml"];
    let (code, _, problem) = run(home.path(), &open);
    assert!(code == 2 && problem.contains("not full"), "{problem}");
    let sheet = home.path().join("out/sheet.toml");
    let full = std::fs::read_to_string(&sheet).unwrap().replace("better = \"\"", "better = \"same\"");
    std::fs::write(&sheet, &full).unwrap();
    // To say which one is better is not enough: each criterion has its score.
    let (code, _, problem) = run(home.path(), &open);
    assert!(code == 2 && problem.contains("001 (correct"), "{problem}");
    std::fs::write(&sheet, full.replace("one = 0.0", "one = 3").replace("two = 0.0", "two = 4")).unwrap();
    let (code, text, problem) = run(home.path(), &open);
    assert_eq!(code, 0, "{problem}");
    assert!(text.contains("neither 2 times") && text.contains("never a better one"), "{text}");
    assert!(text.contains("no more, from 1 to 5: old 3."), "{text}");
}

#[test]
fn a_review_that_was_half_done_before_there_were_criteria_is_opened() {
    let home = home(&[
        ("key.toml", include_str!("data/before-criteria/key.toml")),
        ("sheet.toml", include_str!("data/before-criteria/sheet.toml")),
        ("lab/lab.toml", ""),
        ("lab/data/runs/r-20261225T045300-e4d6bc3f/run.json", "{}"),
    ]);
    let open = ["review", "open", "--key", "key.toml", "sheet.toml", "--lab", "lab"];
    let (code, text, problem) = run(home.path(), &open);
    assert_eq!(code, 0, "{problem}");
    assert!(text.contains("it's C was better 3 times, A 0 times, and neither 1 times"), "{text}");
    assert!(text.contains("As a whole, from 1 to 5: it's C is +1.75"), "{text}");
    assert!(text.contains("It does not count for the experiment: it was prepared before"), "{text}");
}

#[test]
fn facts_go_in_and_are_counted() {
    let home = home(&[("prompt.md", "Do this.\n\nThen that.\n"), ("nothing.txt", "I know none.\n")]);
    let plant =
        ["recall", "plant", "prompt.md", "--facts", "5", "--seed", "9", "--out", "full.md", "--key", "key.toml"];
    let (code, question, problem) = run(home.path(), &plant);
    assert_eq!(code, 0, "{problem}");
    assert!(question.contains("5 numbered facts"));
    let (code, text, _) =
        run(home.path(), &["recall", "score", "--key", "key.toml", "full.md", "nothing.txt", "--json"]);
    let scores = json(&text);
    assert_eq!(
        (code, &scores[0]["score"]["right"]["estimate"], &scores[1]["score"]["right"]["estimate"]),
        (0, &1.0.into(), &0.0.into())
    );
    assert_eq!(scores[1]["forgotten"], serde_json::json!([1, 2, 3, 4, 5]));

    // Two of them change later, and whoever only has the first text gives the old ones.
    let change = [
        "recall",
        "change",
        "nothing.txt",
        "--facts",
        "2",
        "--key",
        "key.toml",
        "--out",
        "later.md",
        "--new-key",
        "now.toml",
    ];
    let (code, question, problem) = run(home.path(), &change);
    assert!(code == 0 && question.contains("changed later"), "{problem}");
    assert_eq!(run(home.path(), &change).0, 2);
    let (_, text, _) = run(home.path(), &["recall", "score", "--key", "now.toml", "full.md", "later.md", "--json"]);
    let scores = json(&text);
    let many = |at: usize, which: &str| scores[at]["score"][which].as_array().unwrap().len();
    assert_eq!((many(0, "right_ones"), many(0, "old_ones"), many(0, "wrong_ones")), (3, 2, 0));
    assert_eq!((many(1, "right_ones"), many(1, "old_ones"), many(1, "lost_ones")), (2, 0, 3));
    assert!(run(home.path(), &["recall", "score", "--key", "now.toml", "full.md"]).1.contains("as it was before"));
}

#[test]
fn versions_are_kept_and_compared() {
    let home = home(&[("live/CLAUDE.md", "one\n")]);
    let keep = ["version", "keep", "live", "--in", "versions", "--note", "first"];
    assert_eq!(run(home.path(), &keep).0, 0);
    std::fs::write(home.path().join("live/CLAUDE.md"), "two\n").unwrap();
    assert_eq!(run(home.path(), &keep).0, 0);
    let (code, text, _) = run(home.path(), &["version", "diff", "v0001", "v0002", "--in", "versions"]);
    assert_eq!(code, 1);
    assert!(text.contains("-one\n+two\n"), "{text}");
    assert_eq!(run(home.path(), &["version", "against", "v0002", "live", "--in", "versions"]).0, 0);
    assert_eq!(run(home.path(), &["version", "list", "--in", "versions"]).1.lines().count(), 2);
    assert_eq!(run(home.path(), &["version", "write", "v0001", "--to", "old", "--in", "versions"]).0, 0);
    assert_eq!(std::fs::read_to_string(home.path().join("old/CLAUDE.md")).unwrap(), "one\n");
    assert_eq!(run(home.path(), &["version", "write", "v0009", "--to", "x", "--in", "versions"]).0, 2);
}
