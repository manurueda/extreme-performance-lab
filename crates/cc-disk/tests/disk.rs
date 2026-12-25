//! The program on temporary folders: what it measures, what it leaves behind, and what it refuses.

use lab_core::measure::Measure;
use serde_json::Value;
use std::os::unix::fs::{MetadataExt, symlink};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};
use tempfile::TempDir;

fn command(arguments: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cc-disk"));
    command.args(arguments).stdin(Stdio::null());
    // Neither Git nor Cargo has anything of whoever runs the tests.
    command.env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_NOSYSTEM", "1").env_remove("CARGO_TARGET_DIR");
    command
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn run(arguments: &[&str], ends: i32) -> Output {
    let output = command(arguments).output().unwrap();
    let (out, errors) = (String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.status.code(), Some(ends), "{arguments:?}\n{out}\n{errors}");
    output
}

fn measures(output: &Output) -> Vec<Measure> {
    let text = String::from_utf8(output.stdout.clone()).unwrap();
    text.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}

fn json(output: &Output) -> Vec<Value> {
    let text = String::from_utf8(output.stdout.clone()).unwrap();
    text.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}

fn samples<'a>(measure: &'a Measure, metric: &str) -> &'a [f64] {
    measure.metrics.get(metric).map_or(&[], |series| &series.samples)
}

fn names(folder: &Path) -> Vec<String> {
    let mut all: Vec<_> =
        std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    all.sort();
    all
}

fn git(folder: &Path, arguments: &[&str]) -> String {
    let mut command = Command::new("git");
    command.arg("-C").arg(folder).args(arguments).stdin(Stdio::null());
    command.env("GIT_CONFIG_GLOBAL", "/dev/null").env("GIT_CONFIG_NOSYSTEM", "1");
    for who in ["AUTHOR", "COMMITTER"] {
        command.env(format!("GIT_{who}_NAME"), "Test").env(format!("GIT_{who}_EMAIL"), "test@example.com");
    }
    let output = command.output().unwrap();
    assert!(output.status.success(), "git {arguments:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap().trim_end().to_owned()
}

fn write(path: &Path, text: impl AsRef<[u8]>) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A repository with two folders, a lock file, and an ignored folder that looks like the one of a build.
struct Repository {
    _root: TempDir,
    root: PathBuf,
    path: PathBuf,
}

fn repository() -> Repository {
    let temporary = tempfile::tempdir().unwrap();
    // A Mac has its temporary folders behind a link, and Git says where they really are.
    let root = std::fs::canonicalize(temporary.path()).unwrap();
    let path = root.join("repo");
    std::fs::create_dir(&path).unwrap();
    git(&path, &["init", "--quiet", "--initial-branch", "main"]);
    for number in 0..40 {
        write(&path.join(format!("large/{number}.txt")), "a line\n".repeat(number * 50));
    }
    write(&path.join("small/one.txt"), "one\n");
    write(&path.join("poetry.lock"), "version 1\n");
    write(&path.join(".gitignore"), "/made\n/secret.env\n");
    git(&path, &["add", "."]);
    git(&path, &["commit", "--quiet", "-m", "first"]);
    write(&path.join("made/deep/result.o"), vec![7; 200_000]);
    write(&path.join("made/note"), "made\n");
    Repository { _root: temporary, root, path }
}

#[test]
fn reading_and_writing_are_measured_and_nothing_stays() {
    let folder = tempfile::tempdir().unwrap();
    let arguments = ["probe", "io", text(folder.path()), "--size", "8m", "--blocks", "4k,64k", "--depths", "1,2"];
    let output = run(&[&arguments[..], &["--time", "15ms", "--rounds", "2", "--name", "test"]].concat(), 0);
    let all = measures(&output);
    // Four ways with two sizes and two depths, and waiting for the disk only with the smallest size.
    assert_eq!(all.len(), 16 + if cfg!(target_os = "macos") { 4 } else { 2 });
    for one in &all {
        assert_eq!((one.probe.as_str(), one.labels["volume"].as_str()), ("disk.io", "test"));
        assert!(one.failures.is_empty(), "{one:?}");
        assert_eq!(samples(one, "bytes_per_s").len(), 2, "{one:?}");
        let latency = samples(one, "latency_ms");
        assert!(!latency.is_empty() && latency.len() <= 1000 && latency.iter().all(|time| *time > 0.0));
        let block: f64 = one.labels["block"].parse().unwrap();
        for (operations, bytes) in samples(one, "operations_per_s").iter().zip(samples(one, "bytes_per_s")) {
            assert!((operations * block - bytes).abs() < bytes * 1e-9);
        }
        let many = samples(one, "operations")[0];
        assert_eq!(samples(one, "latency_ms_p95").is_empty(), many < 20.0);
        assert_eq!(samples(one, "latency_ms_p99").is_empty(), many < 100.0);
        if let (Some(half), Some(most)) =
            (samples(one, "latency_ms_p50").first(), samples(one, "latency_ms_p99").first())
        {
            assert!(half <= most);
        }
    }
    let durable = if cfg!(target_os = "macos") { "full_fsync" } else { "fsync" };
    assert!(all.iter().any(|one| one.labels["sync"] == durable));
    assert!(names(folder.path()).is_empty());
}

#[test]
fn a_disk_is_not_filled() {
    let folder = tempfile::tempdir().unwrap();
    let output = run(&["probe", "io", text(folder.path()), "--size", "4096t"], 2);
    assert!(String::from_utf8_lossy(&output.stderr).contains("have to stay free"));
    assert!(output.stdout.is_empty() && names(folder.path()).is_empty());
    run(&["probe", "io", text(&folder.path().join("missing"))], 2);
}

#[test]
fn whoever_stops_it_finds_the_disk_as_it_was() {
    let folder = tempfile::tempdir().unwrap();
    let arguments = ["probe", "io", text(folder.path()), "--size", "8m", "--time", "100ms", "--rounds", "10000"];
    let mut child = command(&arguments).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let limit = Instant::now() + Duration::from_secs(20);
    while names(folder.path()).is_empty() {
        assert!(Instant::now() < limit && child.try_wait().unwrap().is_none(), "it does not begin");
        std::thread::sleep(Duration::from_millis(5));
    }
    rustix::process::kill_process(rustix::process::Pid::from_child(&child), rustix::process::Signal::INT).unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(130), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(names(folder.path()).is_empty());
}

#[test]
fn every_probe_says_what_a_killed_one_left() {
    let repository = repository();
    let left = ".cc-disk-r-20261224T000000-00000000";
    std::fs::create_dir(repository.root.join(left)).unwrap();
    let (root, path) = (text(&repository.root), text(&repository.path));
    for arguments in [
        &["probe", "io", root, "--size", "8m", "--blocks", "64k", "--depths", "1", "--time", "15ms", "--rounds", "1"][..],
        &["probe", "clone", path, "--rounds", "1"],
        &["probe", "worktree", path, "--at-once", "1", "--rounds", "1"],
        &["probe", "search", root, "--files", "150", "--size", "1k", "--watch", "600ms"],
    ] {
        let said = String::from_utf8(run(arguments, 0).stderr).unwrap();
        assert!(said.contains(&format!("{left} is of a probe that is still running or that was killed")), "{said}");
    }
    // Nobody has asked to remove it, and it can be of somebody who is still there.
    assert_eq!(names(&repository.root), [left, "repo"]);
}

#[test]
fn space_counts_names_once_and_says_the_sum() {
    let root = tempfile::tempdir().unwrap();
    let (one, two) = (root.path().join("one"), root.path().join("two"));
    write(&one.join("a"), vec![1; 500_000]);
    std::fs::hard_link(one.join("a"), one.join("b")).unwrap();
    write(&two.join("a"), vec![2; 500_000]);
    let lines = json(&run(&["space", "--json", text(&one), text(&two)], 0));
    assert_eq!(lines.len(), 3);
    assert_eq!(lines[0]["files"], 1);
    let number = |line: &Value, name: &str| line[name].as_u64().unwrap();
    assert!((500_000..700_000).contains(&number(&lines[0], "real_bytes")), "{lines:?}");
    assert_eq!(number(&lines[2], "real_bytes"), number(&lines[0], "real_bytes") + number(&lines[1], "real_bytes"));
    let said = String::from_utf8(run(&["space", text(&one)], 0).stdout).unwrap();
    assert_eq!(said.lines().count(), 1);
    run(&["space", text(&root.path().join("missing"))], 2);
}

#[test]
fn ways_to_copy_are_compared_and_the_repository_stays_as_it_was() {
    let repository = repository();
    let before = (names(&repository.root), std::fs::read(repository.path.join(".git/config")).unwrap());
    let all = measures(&run(&["probe", "clone", text(&repository.path), "--rounds", "2"], 0));
    let find = |way: &str| all.iter().find(|one| one.labels["way"] == way);
    let copy = find("copy").unwrap();
    let whole = find("worktree").unwrap();
    let sparse = find("worktree_sparse").unwrap();
    for one in &all {
        assert_eq!(samples(one, "wall_ms").len(), 2, "{one:?}");
        assert_eq!(samples(one, "new_bytes").len(), 2);
        assert!(one.failures.is_empty(), "{one:?}");
    }
    assert!(samples(copy, "new_bytes")[0] >= 200_000.0);
    // All that is in Git and the file that says where the repository is; and without the small folder, one less.
    assert_eq!(samples(whole, "files"), [44.0; 2]);
    assert_eq!(samples(sparse, "files"), [43.0; 2]);
    match find("clone") {
        Some(clone) => assert!(samples(clone, "new_bytes")[0] * 4.0 < samples(copy, "new_bytes")[0], "{all:?}"),
        None if cfg!(target_os = "macos") => panic!("every disk of a Mac can clone"),
        None => {}
    }
    assert_eq!((names(&repository.root), std::fs::read(repository.path.join(".git/config")).unwrap()), before);
    assert!(!repository.path.join(".git/worktrees").exists());
}

#[test]
fn worktrees_are_measured_one_alone_and_several_at_once() {
    let repository = repository();
    let output = run(&["probe", "worktree", text(&repository.path), "--at-once", "1,3", "--rounds", "2"], 0);
    let all = measures(&output);
    assert_eq!(all.len(), 2);
    for (one, many) in all.iter().zip([1, 3]) {
        assert_eq!(one.labels["at_once"], many.to_string());
        if one.failures.is_empty() {
            for step in ["create_ms", "checkout_ms", "status_ms", "remove_ms"] {
                assert_eq!(samples(one, step).len(), 2 * many, "{step}");
            }
            assert_eq!(samples(one, "whole_ms").len(), 2);
        } else {
            // Git may refuse two that touch the same file at the same time, and that is an answer too.
            assert!(many > 1, "{one:?}");
        }
    }
    assert_eq!(names(&repository.root), ["repo"]);
    assert!(!repository.path.join(".git/worktrees").exists());
    let empty = tempfile::tempdir().unwrap();
    run(&["probe", "worktree", text(empty.path())], 2);
}

fn add(repository: &Repository, name: &str, more: &[&str]) -> (PathBuf, Value) {
    let path = repository.root.join(name);
    let output = run(&[&["worktree", "add", "--json", text(&repository.path), text(&path)], more].concat(), 0);
    (path, json(&output).remove(0))
}

#[test]
fn a_worktree_is_warm_and_shares_nothing_that_changes() {
    let repository = repository();
    let (path, made) = add(&repository, "new", &["--branch", "work", "--warm", "made", "--or-copy"]);
    assert_eq!(made["warm"][0]["why_not"], Value::Null, "{made}");
    assert_eq!(made["branch"], "work");
    assert!(made["notes"][0].as_str().unwrap().contains("the same for all worktrees"));
    let (ours, theirs) = (path.join("made/deep/result.o"), repository.path.join("made/deep/result.o"));
    assert_eq!(std::fs::read(&ours).unwrap(), std::fs::read(&theirs).unwrap());
    let time = |path: &Path| std::fs::metadata(path).map(|facts| (facts.mtime(), facts.mtime_nsec())).unwrap();
    assert_eq!(time(&ours), time(&theirs), "tools of building look at the time");
    std::fs::write(&ours, "changed").unwrap();
    assert_eq!(std::fs::metadata(&theirs).unwrap().len(), 200_000);
    assert_eq!(git(&path, &["status", "--porcelain"]), "");

    let list = json(&run(&["worktree", "list", "--json", text(&repository.path)], 0));
    assert_eq!(list.len(), 2);
    assert_eq!((&list[0]["main"], &list[1]["main"]), (&Value::Bool(true), &Value::Bool(false)));
    assert_eq!((list[1]["branch"].as_str(), list[1]["not_committed"].as_u64()), (Some("work"), Some(0)));
}

/// What Claude Code gets from its hook, and what the hook wrote down of it.
fn hook(repository: &Repository, asked: &Value, more: &[&str], ends: i32) -> (String, Vec<lab_core::Event>) {
    let events = repository.root.join("events.jsonl");
    let _ = std::fs::remove_file(&events);
    let mut command = command(&[&["worktree", "hook"], more].concat());
    command.env("CC_LAB_EVENTS", &events).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    std::io::Write::write_all(&mut child.stdin.take().unwrap(), asked.to_string().as_bytes()).unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(ends), "{asked}: {}", String::from_utf8_lossy(&output.stderr));
    let seen = lab_core::jsonl::read_all(&events).map(|(all, _)| all).unwrap_or_default();
    (String::from_utf8(output.stdout).unwrap(), seen)
}

#[test]
fn the_worktrees_of_claude_code_are_warm() {
    use lab_core::event::Body;
    let repository = repository();
    let create = |name: &str| serde_json::json!({"hook_event_name": "WorktreeCreate", "session_id": "s", "cwd": repository.path.join("small"), "name": name});
    let used = |events: &[lab_core::Event]| match &events.last().unwrap().body {
        Body::HookFinished { hook_event, name, ok, .. } => (hook_event.clone(), name.clone().unwrap(), ok.unwrap()),
        other => panic!("{other:?}"),
    };
    let warm = ["--warm", "made", "--or-copy"];

    let (said, events) = hook(&repository, &create("agent-1"), &warm, 0);
    let path = repository.root.join("repo.worktrees/agent-1");
    assert_eq!(said, format!("{}\n", path.display()), "only the path");
    assert!(path.join("made/deep/result.o").is_file() && path.join("small/one.txt").is_file());
    assert_eq!(git(&path, &["branch", "--show-current"]), "worktree-agent-1");
    assert_eq!(used(&events), ("WorktreeCreate".to_owned(), "cc-disk".to_owned(), true));
    // The same name again is the same worktree, with what is in it.
    write(&path.join("work.txt"), "mine\n");
    assert_eq!(hook(&repository, &create("agent-1"), &warm, 0).0, said);

    // What cannot be warm is there all the same, and it is written down that it is cold and why.
    let (said, events) = hook(&repository, &create("agent-2"), &["--warm", "lost", "--in", "trees"], 0);
    let other = repository.path.join("trees/agent-2");
    assert_eq!(said, format!("{}\n", other.display()));
    assert_eq!(used(&events).1, "cc-disk, cold");
    assert!(matches!(&events[0].body, Body::Note { text } if text.contains("lost was not brought")), "{events:?}");

    // One with work inside stays, and one without goes with its branch.
    let remove =
        |path: &Path| serde_json::json!({"hook_event_name": "WorktreeRemove", "cwd": "/", "worktree_path": path});
    hook(&repository, &remove(&path), &[], 1);
    assert!(path.join("work.txt").is_file());
    let (said, events) = hook(&repository, &remove(&other), &[], 0);
    assert!(said.is_empty() && !other.exists());
    assert_eq!(used(&events).0, "WorktreeRemove");
    assert_eq!(git(&repository.path, &["branch", "--format=%(refname:short)"]), "main\nworktree-agent-1");

    hook(&repository, &create("../out"), &[], 2);
    hook(&repository, &serde_json::json!({"hook_event_name": "Stop"}), &[], 2);
}

#[test]
fn a_folder_is_not_brought_when_what_made_it_may_be_another() {
    let repository = repository();
    let why = |name: &str, more: &[&str]| {
        let (path, made) = add(&repository, name, &[&["--or-copy", "--warm", "made"], more].concat());
        assert!(!path.join("made").exists());
        made["warm"][0]["why_not"].as_str().unwrap().to_owned()
    };
    // Changed and not committed: what is there was made with something that the new one does not have.
    write(&repository.path.join("poetry.lock"), "version 2\n");
    assert_eq!(why("one", &[]), "poetry.lock is not the same in both");
    git(&repository.path, &["commit", "--quiet", "-am", "second"]);
    assert_eq!(why("two", &["--from", "HEAD~1"]), "poetry.lock is not the same in both");

    // One that Git does not have.
    write(&repository.path.join(".tool-versions"), "x 1\n");
    assert_eq!(why("three", &[]), ".tool-versions is not in the new worktree");
    std::fs::remove_file(repository.path.join(".tool-versions")).unwrap();

    // One that a folder above gives.
    write(&repository.root.join("elsewhere/.npmrc"), "a=b\n");
    assert_eq!(why("elsewhere/four", &[]), "the folders above the two have other configuration");

    // One that goes back.
    symlink(repository.path.join("small"), repository.path.join("made/back")).unwrap();
    assert!(why("five", &[]).contains("points into the other worktree"));
    std::fs::remove_file(repository.path.join("made/back")).unwrap();

    write(&repository.path.join("made/pyvenv.cfg"), "home = /usr\n");
    assert!(why("six", &[]).contains("environment of Python"));
    std::fs::remove_file(repository.path.join("made/pyvenv.cfg")).unwrap();

    // With all that out of the way, it is brought. And work is never brought as if it could be made again.
    let (path, made) = add(&repository, "seven", &["--or-copy", "--warm", "made", "--warm", "small"]);
    assert!(path.join("made/note").exists(), "{made}");
    assert!(made["warm"][1]["why_not"].as_str().unwrap().contains("Git does not ignore it"));
    run(&["worktree", "add", text(&repository.path), text(&repository.root.join("eight")), "--warm", "../made"], 2);
}

#[test]
fn a_build_of_another_compiler_is_not_brought() {
    let repository = repository();
    write(&repository.path.join("Cargo.toml"), "[package]\nname = \"x\"\nversion = \"0.1.0\"\n");
    write(&repository.path.join("Cargo.lock"), "version = 4\n");
    git(&repository.path, &["add", "."]);
    git(&repository.path, &["commit", "--quiet", "-m", "rust"]);
    let info = repository.path.join("made/.rustc_info.json");
    write(&info, r#"{"outputs":{"1":{"stdout":"rustc 1.0.0 (old)\n"}}}"#);
    let (_, made) = add(&repository, "one", &["--or-copy", "--warm", "made"]);
    assert_eq!(made["warm"][0]["why_not"], "it was built with another rustc");
    let version = Command::new("rustc").arg("-vV").current_dir(&repository.path).output().unwrap();
    let version = String::from_utf8(version.stdout).unwrap();
    write(&info, serde_json::json!({"outputs": {"1": {"stdout": version}}}).to_string());
    let (_, made) = add(&repository, "two", &["--or-copy", "--warm", "made"]);
    assert_eq!(made["warm"][0]["why_not"], Value::Null, "{made}");
}

#[test]
fn a_sparse_worktree_has_only_what_was_asked() {
    let repository = repository();
    let (path, made) = add(&repository, "few", &["--sparse", "small", "--warm", "made", "--or-copy"]);
    assert!(path.join("small/one.txt").exists() && path.join("poetry.lock").exists());
    assert!(!path.join("large").exists());
    assert!(path.join("made/note").exists(), "{made}");
    assert!(made["notes"].to_string().contains("extensions.worktreeConfig"));
    assert_eq!(git(&path, &["status", "--porcelain"]), "");

    // The same for the hook of Claude Code, and it goes as any other.
    let asked = serde_json::json!({"hook_event_name": "WorktreeCreate", "cwd": repository.path, "name": "agent"});
    let (said, _) = hook(&repository, &asked, &["--sparse", "small", "--warm", "made", "--or-copy"], 0);
    let path = repository.root.join("repo.worktrees/agent");
    assert_eq!(said, format!("{}\n", path.display()));
    assert!(path.join("small/one.txt").exists() && path.join("made/note").exists() && !path.join("large").exists());
    let asked = serde_json::json!({"hook_event_name": "WorktreeRemove", "cwd": "/", "worktree_path": path});
    hook(&repository, &asked, &["--sparse", "small"], 0);
    assert!(!path.exists());
}

#[test]
fn what_cannot_be_made_leaves_nothing() {
    let repository = repository();
    let to = repository.root.join("new");
    let arguments = ["worktree", "add", text(&repository.path), text(&to)];
    git(&repository.path, &["branch", "taken"]);
    run(&[&arguments[..], &["--branch", "taken"]].concat(), 2);
    assert_eq!(git(&repository.path, &["branch", "--list", "taken"]).trim(), "taken", "it is not ours to remove");
    run(&[&arguments[..], &["--from", "nothing"]].concat(), 2);
    run(&[&arguments[..], &["--branch", "fresh", "--sparse", "/../bad"]].concat(), 2);
    assert_eq!(git(&repository.path, &["branch", "--list", "fresh"]), "");
    assert!(!to.exists());
    write(&to.join("mine"), "mine");
    run(&arguments, 2);
    assert_eq!(std::fs::read(to.join("mine")).unwrap(), b"mine");
    assert_eq!(git(&repository.path, &["worktree", "list"]).lines().count(), 1);
}

#[test]
fn what_somebody_else_makes_meanwhile_is_not_ours_to_remove() {
    let repository = repository();
    let to = repository.root.join("new");
    // A Git that lets somebody else be faster, after we have looked and before the worktree is made.
    let bin = repository.root.join("bin");
    let real = Command::new("sh").args(["-c", "command -v git"]).output().unwrap();
    let real = String::from_utf8(real.stdout).unwrap();
    let script = format!(
        "#!/bin/sh\ncase \"$*\" in *'rev-parse --verify'*) mkdir -p '{to}'; echo work > '{to}/work';; esac\nexec '{real}' \"$@\"\n",
        to = text(&to),
        real = real.trim()
    );
    write(&bin.join("git"), script);
    std::fs::set_permissions(bin.join("git"), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let path =
        std::env::join_paths(std::iter::once(bin).chain(std::env::split_paths(&std::env::var_os("PATH").unwrap())));
    let output =
        command(&["worktree", "add", text(&repository.path), text(&to)]).env("PATH", path.unwrap()).output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert_eq!(std::fs::read(to.join("work")).unwrap(), b"work\n");
}

#[test]
fn a_worktree_with_work_inside_stays() {
    let repository = repository();
    let (path, _) = add(&repository, "new", &[]);
    let refuses = |why: &str| {
        let answer = json(&run(&["worktree", "remove", "--json", text(&path)], 1)).remove(0);
        assert!(answer["why_not"].as_str().unwrap().contains(why), "{answer}");
        assert!(path.exists());
        answer
    };
    write(&path.join("small/new file.txt"), "work");
    // Even if whoever asks has told Git not to show them.
    git(&repository.path, &["config", "status.showUntrackedFiles", "no"]);
    assert_eq!(refuses("1 files are not committed")["not_committed"][0], "small/new file.txt");
    git(&path, &["add", "."]);
    refuses("1 files are not committed");
    git(&path, &["commit", "--quiet", "-m", "on no branch"]);
    refuses("commits that are on no branch");
    git(&path, &["branch", "kept"]);
    git(&path, &["update-index", "--assume-unchanged", "small/one.txt"]);
    write(&path.join("small/one.txt"), "hidden work");
    refuses("told not to look");
    git(&path, &["update-index", "--no-assume-unchanged", "small/one.txt"]);
    git(&path, &["checkout", "--quiet", "small/one.txt"]);
    git(&path, &["worktree", "lock", text(&path), "--reason", "mine"]);
    refuses("somebody locked it: mine");
    git(&path, &["worktree", "unlock", text(&path)]);

    write(&path.join("secret.env"), "A=1");
    write(&path.join("made/x"), "again");
    let answer = json(&run(&["worktree", "remove", "--json", text(&path)], 0)).remove(0);
    assert_eq!(answer["ignored"], serde_json::json!(["secret.env"]));
    assert!(!path.exists());
    let answer = json(&run(&["worktree", "remove", "--json", text(&repository.path)], 1)).remove(0);
    assert!(answer["why_not"].as_str().unwrap().contains("main worktree"));
}

#[test]
fn many_files_are_made_looked_at_and_removed() {
    let folder = tempfile::tempdir().unwrap();
    let arguments = ["probe", "search", text(folder.path()), "--files", "150", "--size", "1k", "--watch", "600ms"];
    let all = measures(&run(&arguments, 0));
    for metric in ["create_ms", "indexer_before_ms", "indexer_during_ms", "indexer_after_ms", "settle_ms"] {
        assert_eq!(samples(&all[0], metric).len(), 1, "{metric}");
    }
    let known: &[&str] = if cfg!(target_os = "macos") { &["on", "off"] } else { &["unknown"] };
    assert!(known.contains(&all[0].labels["indexing"].as_str()), "{:?}", all[0].labels);
    assert!(names(folder.path()).is_empty());
}

/// With several agents, Git finds worktrees that others have not finished making, and gives up.
#[test]
fn a_worktree_that_somebody_else_is_making_is_waited_for() {
    let repository = repository();
    let bin = tempfile::tempdir().unwrap();
    let there = bin.path().join("git");
    // The first two times it says what Git says then, word for word, and after that it is Git.
    let script = "#!/bin/sh\ncase \" $* \" in *\" worktree add \"*)\n  echo x >> \"$0.times\"\n  \
                  if [ $(wc -l < \"$0.times\") -le 2 ]; then\n    \
                  echo 'fatal: failed to read .git/worktrees/w3/commondir: Success' >&2; exit 128\n  fi;;\nesac\n\
                  PATH=\"$REAL\" exec git \"$@\"\n";
    write(&there, script);
    std::fs::set_permissions(&there, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let real = std::env::var("PATH").unwrap();
    let to = repository.root.join("new");
    let mut command = command(&["worktree", "add", text(&repository.path), text(&to), "--branch", "mine"]);
    let output = command.env("PATH", format!("{}:{real}", text(bin.path()))).env("REAL", &real).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(std::fs::read_to_string(bin.path().join("git.times")).unwrap().lines().count(), 3);
    assert_eq!(git(&to, &["branch", "--show-current"]), "mine");
    assert_eq!(git(&to, &["status", "--porcelain"]), "");
}
