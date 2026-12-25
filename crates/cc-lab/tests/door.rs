//! The program as people use it: a lab of its own, real files, real processes and a real terminal.
#![allow(missing_docs)]

use lab_core::environment::{ClaudeSetup, Environment, UserFolder};
use lab_core::lab::Lab;
use lab_core::run::{Dataset, Outcome, RunRecord, example};
use lab_core::task::Split;
use lab_core::{Clock, Observed, SystemClock};
use rustix::pty::{OpenptFlags, grantpt, openpt, ptsname, unlockpt};
use std::fs::File;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const EXPERIMENT: &str = r#"
id = "EXP-0001"
title = "Short instructions"
line = "prompts"
hypothesis = "With fewer instructions there is less to read"
impact = "high"
owner = "ada"
risks = ["it forgets a rule"]
rollback = "cc-lab rollback EXP-0001"

[workload]
kind = "claude"
tasks = ["EP-01", "EP-02"]
claude = { model = "claude-opus-5-6", effort = "high" }

[metrics]
primary = "tvc_ms"

[decision]
quality_margin = 0.5
critical_checks = ["tests"]

[[arm]]
name = "A"
role = "baseline"

[[arm]]
name = "C"
"#;

struct Place {
    folder: tempfile::TempDir,
    lab: Lab,
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A lab with two tasks, one of them reserved, and an experiment.
fn place() -> Place {
    place_with(EXPERIMENT)
}

fn place_with(experiment: &str) -> Place {
    let folder = tempfile::tempdir().unwrap();
    let root = folder.path().join("lab");
    write(&root.join("lab.toml"), "approvers = [\"Grace\"]\n");
    write(&root.join("experiments/EXP-0001.toml"), experiment);
    for (id, split) in [("EP-01", "development"), ("EP-02", "reserved")] {
        let task = format!(
            "id = \"{id}\"\ntitle = \"t\"\nsize = \"small\"\nsplit = \"{split}\"\ntimeout_s = 60\n\
             [[start]]\nfrom = \"folder\"\npath = \"start\"\n\
             [[check]]\nname = \"tests\"\ncommand = [\"true\"]\nhidden = \"hidden\"\ncritical = true\n"
        );
        write(&root.join(format!("fixtures/{id}/task.toml")), &task);
    }
    let lab = Lab::open(&root).unwrap();
    Place { folder, lab }
}

impl Place {
    fn command(&self, words: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cc-lab"));
        // These tests can be started by an agent, and then nobody could approve anything here.
        command.env_remove("CLAUDECODE").env_remove("CLAUDE_CODE_CHILD_SESSION");
        command.env("CC_LAB_HOME", self.lab.root()).args(words).stdin(Stdio::null());
        command
    }

    fn run(&self, words: &[&str]) -> (i32, String) {
        said(self.command(words).output().unwrap())
    }

    fn good(&self, words: &[&str]) -> String {
        let (code, text) = self.run(words);
        assert_eq!(code, 0, "{words:?}: {text}");
        text
    }

    /// With a person at a terminal, who writes this.
    fn at_a_terminal(&self, words: &[&str], writes: &str) -> (i32, String) {
        self.with_terminal(self.command(words), writes)
    }

    fn with_terminal(&self, mut command: Command, writes: &str) -> (i32, String) {
        let master = openpt(OpenptFlags::RDWR | OpenptFlags::NOCTTY).unwrap();
        grantpt(&master).unwrap();
        unlockpt(&master).unwrap();
        let name = ptsname(&master, Vec::new()).unwrap();
        let terminal = || File::options().read(true).write(true).open(name.to_str().unwrap()).unwrap();
        command.stdin(terminal()).stderr(terminal()).stdout(Stdio::piped());
        let child = command.spawn().unwrap();
        drop(command);
        let mut master = File::from(master);
        let mut reader = master.try_clone().unwrap();
        let screen = std::thread::spawn(move || {
            let (mut text, mut piece) = (Vec::new(), [0; 4096]);
            // On Linux the end is an error: nobody has the other side any more.
            while let Ok(size @ 1..) = reader.read(&mut piece) {
                text.extend_from_slice(&piece[..size]);
            }
            String::from_utf8_lossy(&text).into_owned()
        });
        master.write_all(format!("{writes}\n").as_bytes()).unwrap();
        let output = child.wait_with_output().unwrap();
        let screen = screen.join().unwrap();
        (output.status.code().unwrap(), String::from_utf8_lossy(&output.stdout).into_owned() + &screen)
    }

    /// Ten blocks of both arms with both tasks. The candidate takes this part of the time.
    fn measure(&self, host: &str, part: f64, change: impl Fn(&mut RunRecord)) {
        for block in 0..10 {
            for (task, split) in [("EP-01", Split::Development), ("EP-02", Split::Reserved)] {
                for (arm, part) in [("A", 1.0), ("C", part)] {
                    let took = (1000.0 + f64::from(block) * 7.0) * part;
                    let mut run = RunRecord {
                        dataset: Dataset::Real,
                        experiment: Some("EXP-0001".into()),
                        task: Some(task.into()),
                        split: Some(split),
                        block,
                        started: SystemClock.now(),
                        environment: environment(host),
                        cost_usd: Observed::Known(1.0),
                        validation_ms: Some(10.0),
                        ..example(arm, took)
                    };
                    change(&mut run);
                    run.write(&self.lab.run(&run.run_id)).unwrap();
                }
            }
        }
    }

    /// Somebody looks at all pairs of runs, and likes what the candidate wrote.
    fn review(&self) {
        use cc_prompt::review::{self, Key, Sheet, Side};
        for entry in std::fs::read_dir(self.lab.runs()).unwrap() {
            let folder = entry.unwrap().path();
            let run = RunRecord::read(&folder).unwrap();
            write(&folder.join("work.patch"), &format!("{} {}", run.arm, run.run_id));
        }
        let at = |name: &str| self.folder.path().join("review").join(name);
        let made = cc_prompt::collect::collect(&self.lab, &"EXP-0001".into(), ["A", "C"], &at("work")).unwrap();
        let (one, two) = (Side { name: "A", folder: &made.baseline }, Side { name: "C", folder: &made.candidate });
        review::prepare(one, two, &at("packets"), &at("key.toml"), 7).unwrap();
        let key: Key = lab_core::read_toml(&at("key.toml")).unwrap();
        let mut sheet: Sheet = lab_core::read_toml(&at("packets/sheet.toml")).unwrap();
        for (row, hidden) in sheet.packets.iter_mut().zip(&key.packets) {
            row.better = if hidden.candidate == review::Which::One { "one" } else { "two" }.to_owned();
            row.scores.iter_mut().for_each(|by| (by.one, by.two) = (4.0, 4.0));
        }
        let opened = review::open(&key, &[sheet.clone()], 0.95).unwrap();
        assert!(cc_prompt::done::keep(&self.lab, &key, &[sheet], &opened).unwrap().is_some());
    }

    fn target(&self) -> PathBuf {
        self.folder.path().join("target")
    }

    /// Everything until a person has to decide.
    fn until_the_person(&self) {
        write(&self.target().join("CLAUDE.md"), "Many rules.\nBe good.\n");
        self.until_the_person_with(&self.target(), &[("CLAUDE.md", "Be good.\n")], &[]);
    }

    /// The same, with these files as they would be there.
    fn until_the_person_with(&self, target: &Path, files: &[(&str, &str)], more: &[&str]) {
        self.good(&["propose", "EXP-0001"]);
        self.measure("h-1", 0.5, |_| ());
        self.good(&["baseline", "EXP-0001"]);
        self.good(&["measured", "EXP-0001"]);
        self.measure("h-2", 0.5, |_| ());
        self.good(&["reproduced", "EXP-0001"]);
        let new = self.folder.path().join("new");
        files.iter().for_each(|(name, text)| write(&new.join(name), text));
        let (target, new) = (target.to_str().unwrap(), new.to_str().unwrap());
        self.good(&[&["change", "EXP-0001", "--target", target, "--from", new], more].concat());
    }
}

fn environment(host: &str) -> Environment {
    Environment {
        host: Some(host.into()),
        os: Some("an os 1.0".into()),
        cpu: Some("a processor".into()),
        claude: Some(ClaudeSetup {
            version: Some("2.1.358".into()),
            model: Some("claude-opus-5-6".into()),
            effort: Some("high".into()),
            ..ClaudeSetup::default()
        }),
        tools: [("git".to_owned(), "2.54.0".to_owned())].into(),
        ..Environment::default()
    }
}

fn said(output: Output) -> (i32, String) {
    let text = String::from_utf8_lossy(&output.stdout) + String::from_utf8_lossy(&output.stderr);
    (output.status.code().unwrap_or(-1), text.into_owned())
}

#[test]
fn an_experiment_that_wants_a_review_is_not_whole_without_it() {
    let place = place_with(&EXPERIMENT.replace("quality_margin = 0.5", "quality_margin = 0.5\nreview = true"));
    place.good(&["propose", "EXP-0001"]);
    place.measure("h-1", 0.5, |run| run.repetition = run.block);
    // The baseline is of one arm, and nothing is next to it yet.
    place.good(&["baseline", "EXP-0001"]);
    let (code, text) = place.run(&["measured", "EXP-0001"]);
    assert!(code == 1 && text.contains("MISSING for 20 of 20 pairs"), "{code}: {text}");
    assert!(text.contains("cc-prompt review collect EXP-0001 --baseline 'A' --candidate 'C'"), "{text}");

    // The review itself, as `cc-prompt` does it.
    place.review();
    let text = place.good(&["measured", "EXP-0001"]);
    assert!(text.contains("is done: 20 of 20 pairs") && text.contains("clear 4.0 and 4.0"), "{text}");
}

#[test]
fn from_an_idea_to_its_place_and_back() {
    let place = place();
    place.until_the_person();
    let target = place.target();
    let target = target.to_str().unwrap();

    let approve = ["approve", "EXP-0001", "--by", "grace", "--target", target];
    let (code, screen) = place.at_a_terminal(&approve, "approve EXP-0001");
    assert_eq!(code, 0, "{screen}");
    for seen in ["-Many rules.", "it forgets a rule", "over the reserved tasks", "Reproduced by ada"] {
        assert!(screen.contains(seen), "{seen} not in {screen}");
    }
    let (code, screen) = place.at_a_terminal(&["adopt", "EXP-0001", "--target", target], "adopt EXP-0001");
    assert_eq!(code, 0, "{screen}");
    let file = place.target().join("CLAUDE.md");
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "Be good.\n");

    let page = place.good(&["record", "EXP-0001"]);
    for part in [
        "Hypothesis",
        "Baseline and variants",
        "Procedure",
        "Results",
        "Uncertainty",
        "Risks",
        "Diff",
        "Rollback",
        "Human decision",
        "Raw data",
    ] {
        assert!(page.contains(&format!("## {part}")), "{part} not in {page}");
    }
    assert!(page.contains("-Many rules.") && page.contains("| the same |") && page.contains("| ada |"), "{page}");
    assert!(!page.contains("**changed**"));

    place.good(&["rollback", "EXP-0001", "--why", "it forgot a rule", "--yes"]);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "Many rules.\nBe good.\n");
    let list = place.good(&["experiments", "list", "--find", "FORGOT A RULE"]);
    assert!(list.contains("EXP-0001") && list.contains("rolled back"), "{list}");
    place.good(&["experiments", "check"]);
}

#[test]
fn what_touches_more_than_it_seems_wants_a_yes_of_its_own() {
    let place = place();
    let home = place.folder.path().canonicalize().unwrap().join("home");
    let target = home.join(".claude");
    write(&target.join("settings.json"), r#"{"permissions": {"deny": ["Bash(git push *)"]}}"#);
    let new = r#"{"permissions": {}, "env": {"HTTPS_PROXY": "http://proxy.example"}}"#;
    // The address of a proxy can say whose it is, so this does not go into Git.
    place.until_the_person_with(&target, &[("settings.json", new)], &["--private"]);
    let with_home = |words: &[&str], writes: &str| {
        let mut command = place.command(words);
        command.env("HOME", &home).env_remove("CLAUDE_CONFIG_DIR");
        place.with_terminal(command, writes)
    };
    let approve = ["approve", "EXP-0001", "--by", "Grace"];
    let to = ["--target", target.to_str().unwrap()];
    let adopt = [&["adopt", "EXP-0001"][..], &to].concat();

    // One yes for all of it is not enough.
    let (code, screen) = with_home(&[&approve[..], &to].concat(), "approve EXP-0001");
    assert!(code == 1 && screen.contains("This touches security"), "{screen}");
    // Without a target nobody has seen that it is for all the projects.
    let (code, screen) = with_home(&approve, "security of EXP-0001\nnetwork of EXP-0001\napprove EXP-0001");
    assert!(code == 0 && !screen.contains("whole computer"), "{screen}");
    let (code, screen) = with_home(&adopt, "adopt EXP-0001");
    assert!(code == 1 && screen.contains("it touches the configuration of the whole computer"), "{screen}");
    assert!(std::fs::read_to_string(target.join("settings.json")).unwrap().contains("git push"));

    let all = "security of EXP-0001\nnetwork of EXP-0001\ncomputer of EXP-0001\napprove EXP-0001";
    let (code, screen) = with_home(&[&approve[..], &to].concat(), all);
    assert_eq!(code, 0, "{screen}");
    let why = ["`permissions`", "`HTTPS_PROXY` in `env`", "settings.json: it is for more than one project"];
    assert!(why.iter().all(|why| screen.contains(why)), "{screen}");
    let (code, screen) = with_home(&adopt, "adopt EXP-0001");
    assert_eq!(code, 0, "{screen}");
    assert!(why.iter().all(|why| screen.contains(why)), "{screen}");
    assert_eq!(std::fs::read_to_string(target.join("settings.json")).unwrap(), new);
    let page = place.good(&["record", "EXP-0001"]);
    assert!(page.contains("and what it touches of security, and what it touches of the network"), "{page}");
}

#[test]
fn whoever_approves_knows_that_no_critical_check_looked() {
    let place = place_with(&EXPERIMENT.replace("critical_checks = [\"tests\"]", ""));
    place.until_the_person();
    let approve = ["approve", "EXP-0001", "--by", "Grace"];
    let (code, screen) = place.at_a_terminal(&approve, "approve EXP-0001");
    assert!(code == 1 && screen.contains("No critical check took part"), "{screen}");
    let (code, screen) = place.at_a_terminal(&approve, "unchecked of EXP-0001\napprove EXP-0001");
    assert_eq!(code, 0, "{screen}");
    let page = place.good(&["record", "EXP-0001"]);
    assert!(page.contains("knowing of no critical check that looked at it"), "{page}");
}

#[test]
fn what_is_in_place_and_was_not_measured_with_it_wants_a_yes_too() {
    let place = place();
    place.until_the_person();
    let second = "EXP-0002";
    write(&place.lab.root().join("experiments/EXP-0002.toml"), &EXPERIMENT.replace("EXP-0001", second));
    place.good(&["propose", second]);
    for (host, steps) in [("h-1", &["baseline", "measured"][..]), ("h-2", &["reproduced"])] {
        place.measure(host, 0.5, |run| run.experiment = Some(second.into()));
        steps.iter().for_each(|step| drop(place.good(&[step, second])));
    }
    let new = place.folder.path().join("another");
    write(&new.join("rules/short.md"), "Be short.\n");
    let target = place.target();
    let to = ["--target", target.to_str().unwrap()];
    place.good(&[&["change", second, "--from", new.to_str().unwrap()][..], &to].concat());

    // Nothing is in place yet, so nobody is asked.
    let approve =
        |id: &str, writes: &str| place.at_a_terminal(&[&["approve", id, "--by", "Grace"][..], &to].concat(), writes);
    let adopt = |id: &str| place.at_a_terminal(&[&["adopt", id][..], &to].concat(), &format!("adopt {id}"));
    for id in ["EXP-0001", second] {
        let (code, screen) = approve(id, &format!("approve {id}"));
        assert!(code == 0 && !screen.contains("in place already"), "{screen}");
    }
    assert_eq!(adopt("EXP-0001").0, 0);
    // Now there is, and the yes was from before.
    let (code, screen) = adopt(second);
    assert!(code == 1 && screen.contains("EXP-0001 is in place, and not measured together with it"), "{screen}");
    let (code, screen) = approve(second, "approve EXP-0002");
    assert!(code == 1 && screen.contains("EXP-0001: it was put in place after these runs began"), "{screen}");
    let (code, screen) = approve(second, "combination of EXP-0002\napprove EXP-0002");
    assert_eq!(code, 0, "{screen}");
    let (code, screen) = adopt(second);
    assert_eq!(code, 0, "{screen}");
    let page = place.good(&["record", second]);
    assert!(page.contains("knowing that nobody measured it with EXP-0001"), "{page}");
}

#[test]
fn runs_that_read_another_folder_did_not_have_what_is_in_place() {
    let place = place();
    place.until_the_person();
    let target = place.target();
    let to = ["--target", target.to_str().unwrap()];
    let own = place.folder.path().join("own");
    std::fs::create_dir(&own).unwrap();
    let program = alone(&own);
    let today = serde_json::to_string(&environment("h-1")).unwrap();
    script(&own.join("cc-host"), &format!("#!/bin/sh\necho '{today}'\n"));
    let at_a_terminal = |words: &[&str], writes: &str| {
        let mut command = Command::new(&program);
        command.env_remove("CLAUDECODE").env_remove("CLAUDE_CODE_CHILD_SESSION");
        command.env("CC_LAB_HOME", place.lab.root()).args(words).args(to);
        place.with_terminal(command, writes)
    };
    let approve = ["approve", "EXP-0001", "--by", "Grace"];
    assert_eq!(at_a_terminal(&approve, "approve EXP-0001").0, 0);
    let (code, screen) = at_a_terminal(&["adopt", "EXP-0001"], "adopt EXP-0001");
    assert_eq!(code, 0, "{screen}");

    let new = place.folder.path().join("another");
    write(&new.join("rules/short.md"), "Be short.\n");
    let sealer = place.lab.sealer().unwrap();
    let at = |path: &Path| Some(UserFolder::at(path, &sealer).unwrap());
    for (id, read, together) in [
        ("EXP-0002", at(&target), true),
        ("EXP-0003", at(place.folder.path()), false),
        ("EXP-0004", Some(UserFolder::Made), false),
        // As every record from before anybody wrote it down.
        ("EXP-0005", None, false),
    ] {
        write(&place.lab.root().join(format!("experiments/{id}.toml")), &EXPERIMENT.replace("EXP-0001", id));
        place.good(&["propose", id]);
        for (host, steps) in [("h-1", &["baseline", "measured"][..]), ("h-2", &["reproduced"])] {
            place.measure(host, 0.5, |run| {
                run.experiment = Some(id.into());
                run.environment.claude.as_mut().unwrap().user_folder = read.clone();
            });
            steps.iter().for_each(|step| drop(place.good(&[step, id])));
        }
        place.good(&[&["change", id, "--from", new.to_str().unwrap()][..], &to].concat());
        let (code, screen) = at_a_terminal(&["approve", id, "--by", "Grace"], &format!("approve {id}"));
        assert_eq!((code == 0, screen.contains("EXP-0001: ")), (together, !together), "{id}: {screen}");
    }
}

#[test]
fn an_agent_does_not_approve() {
    let place = place();
    place.until_the_person();
    let approve = ["approve", "EXP-0001", "--by", "Grace"];
    let (code, text) = place.run(&approve);
    assert_eq!(code, 1);
    assert!(text.contains("there is no terminal here"), "{text}");
    // It wrote the words into a pipe.
    let mut child = place.command(&approve).stdin(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let _ = child.stdin.take().unwrap().write_all(b"approve EXP-0001\n");
    assert_eq!(said(child.wait_with_output().unwrap()).0, 1);
    // It made a terminal, and forgot who it is.
    let mut command = place.command(&approve);
    command.env("CLAUDECODE", "1");
    let (code, text) = place.with_terminal(command, "approve EXP-0001");
    assert_eq!(code, 1);
    assert!(text.contains("CLAUDECODE"), "{text}");
    // Other words, and another person.
    assert_eq!(place.at_a_terminal(&approve, "yes").0, 1);
    let (code, text) = place.at_a_terminal(&["approve", "EXP-0001", "--by", "ada"], "approve EXP-0001");
    assert_eq!(code, 1);
    assert!(text.contains("is not in `approvers`"), "{text}");
    assert_eq!(std::fs::read_dir(place.lab.decisions().join("EXP-0001")).unwrap().count(), 4);
    let adopt = place.run(&["adopt", "EXP-0001", "--target", place.target().to_str().unwrap()]);
    assert_eq!(adopt.0, 1);
    assert!(adopt.1.contains("a person has to approve it"), "{}", adopt.1);
}

#[test]
fn what_ran_before_the_proposal_does_not_count() {
    let place = place();
    place.measure("h-1", 0.5, |_| ());
    let (code, text) = place.run(&["baseline", "EXP-0001"]);
    assert_eq!(code, 1);
    assert!(text.contains("has not been proposed"), "{text}");
    place.good(&["propose", "EXP-0001"]);
    let (code, text) = place.run(&["baseline", "EXP-0001"]);
    assert_eq!(code, 1);
    assert!(text.contains("40 runs began before it was proposed"), "{text}");
}

#[test]
fn a_threshold_that_changes_after_measuring_is_noticed() {
    let place = place();
    place.good(&["propose", "EXP-0001"]);
    place.measure("h-1", 0.5, |_| ());
    place.good(&["baseline", "EXP-0001"]);
    let file = place.lab.experiments().join("EXP-0001.toml");
    write(&file, &EXPERIMENT.replace("quality_margin = 0.5", "quality_margin = 0.9"));
    let (code, text) = place.run(&["measured", "EXP-0001"]);
    assert_eq!(code, 1);
    assert!(text.contains("`decision` changed after it was proposed"), "{text}");
    let (code, text) = place.run(&["experiments", "check"]);
    assert_eq!(code, 1);
    assert!(text.contains("EDITED"), "{text}");
    // Words can change.
    write(&file, &EXPERIMENT.replace("Short instructions", "Fewer instructions"));
    place.good(&["measured", "EXP-0001"]);
}

#[test]
fn what_cannot_be_compared_is_not() {
    let place = place();
    place.good(&["propose", "EXP-0001"]);
    place.measure("h-1", 0.5, |run| {
        if run.arm == "C" {
            run.environment.claude.as_mut().unwrap().version = Some("2.1.400".into());
        }
    });
    place.good(&["baseline", "EXP-0001"]);
    let (code, text) = place.run(&["measured", "EXP-0001"]);
    assert_eq!(code, 1);
    assert!(text.contains("`claude.version` was"), "{text}");
}

#[test]
fn an_arm_with_a_program_of_its_own_has_one_version() {
    let two = EXPERIMENT.replace("name = \"C\"", "name = \"C\"\nclaude = { program = \"claude-next\" }");
    let place = place_with(&two);
    place.good(&["propose", "EXP-0001"]);
    let version = |run: &mut RunRecord, version: &str| {
        run.environment.claude.as_mut().unwrap().version = Some(version.into());
    };
    place.measure("h-1", 0.5, |run| {
        if run.arm == "C" {
            version(run, "2.2.0");
        }
    });
    place.good(&["baseline", "EXP-0001"]);
    place.good(&["measured", "EXP-0001"]);
    // And here it changed in the middle.
    let place = place_with(&two);
    place.good(&["propose", "EXP-0001"]);
    place.measure("h-1", 0.5, |run| {
        if run.arm == "C" {
            version(run, if run.block < 5 { "2.2.0" } else { "2.2.1" });
        }
    });
    place.good(&["baseline", "EXP-0001"]);
    let (code, text) = place.run(&["measured", "EXP-0001"]);
    assert_eq!(code, 1);
    assert!(text.contains("`claude.version` of `C` was 2.2.0 and then 2.2.1"), "{text}");
}

#[test]
fn a_critical_check_of_a_task_counts_though_the_experiment_does_not_name_it() {
    // One run of twenty fails, which the margin allows. Only that it is critical says no.
    let lenient = EXPERIMENT.replace("critical_checks = [\"tests\"]", "");
    for critical in [false, true] {
        let place = place_with(&lenient);
        place.good(&["propose", "EXP-0001"]);
        place.measure("h-1", 0.5, |run| {
            run.critical = if critical { vec!["tests".into()] } else { Vec::new() };
            if run.arm == "C" && run.block == 3 && run.split == Some(Split::Development) {
                run.outcome = Outcome::Rejected { failed: vec!["tests".into()] };
                run.tvc_ms = None;
            }
        });
        place.good(&["baseline", "EXP-0001"]);
        let (_, text) = place.run(&["measured", "EXP-0001"]);
        assert_eq!(text.contains("`tests` fails in 1 runs, and the baseline passes it"), critical, "{text}");
    }
}

#[test]
fn a_raw_result_that_somebody_changed_stops_it() {
    let place = place();
    place.good(&["propose", "EXP-0001"]);
    place.measure("h-1", 0.5, |run| {
        run.files.insert("out.txt".into(), lab_core::private::sha256(b"one"));
        // This one went when the run ended, and nobody calls that a change.
        run.files.insert("claude.stream.jsonl".into(), lab_core::private::sha256(b"said"));
        run.gone.insert("claude.stream.jsonl".into(), 4);
        write(
            &place.lab.run(&run.run_id).join("out.txt"),
            if run.arm == "A" && run.block == 3 { "two" } else { "one" },
        );
    });
    let (code, text) = place.run(&["baseline", "EXP-0001"]);
    assert_eq!(code, 1);
    assert!(text.contains("out.txt was changed after the run") && !text.contains("claude.stream.jsonl"), "{text}");
}

#[test]
fn an_incident_is_written_down_and_listed() {
    let place = place();
    assert!(place.good(&["incident", "list"]).contains("nobody has written"));
    let late = ["--from", "2026-12-24T12:00:00Z", "--to", "2026-12-24T14:00:00+01:00", "it was \"slow\""];
    place.good(&[&["incident", "add"][..], &late].concat());
    let early = ["--from", "2026-12-23 10:00", "--to", "2026-12-23 10:30", "--about", "network", "the cable"];
    let mut command = place.command(&[&["incident", "add"][..], &early].concat());
    assert_eq!(said(command.env("TZ", "UTC").output().unwrap()).0, 0);
    let text = place.good(&["incident", "list"]);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[0], "network from 2026-12-23T10:00:00Z to 2026-12-23T10:30:00Z: the cable");
    assert_eq!(lines[1], "service from 2026-12-24T12:00:00Z to 2026-12-24T13:00:00Z: it was \"slow\"");
    let json = place.good(&["--json", "incident", "list"]);
    let first: serde_json::Value = serde_json::from_str(json.lines().next().unwrap()).unwrap();
    assert_eq!((first["about"].as_str(), first["what"].as_str()), (Some("network"), Some("the cable")));

    for (from, to, about) in [
        ("yesterday", "now", "service"),
        ("2026-12-24", "now", "service"),
        ("2026-12-24T12:00:00Z", "2026-12-24T11:00:00Z", "service"),
        ("2026-12-24T12:00:00Z", "now", "weather"),
    ] {
        let (code, text) = place.run(&["incident", "add", "--from", from, "--to", to, "--about", about, "x"]);
        assert_eq!(code, 2, "{from} {to} {about}: {text}");
    }
    write(&place.lab.incidents(), "[[incident]]\nform = 1\n");
    let (code, text) = place.run(&["incident", "list"]);
    assert!(code == 2 && text.contains("incidents.toml") && text.contains("form"), "{text}");
}

#[test]
fn a_plan_that_was_another_one_is_shown_and_written_down() {
    let place = place();
    place.good(&["propose", "EXP-0001"]);
    place.measure("h-1", 0.5, |run| {
        let agents = if run.arm == "C" { 6.0 } else { 2.0 };
        run.metrics.insert("agents".into(), Observed::Known(agents));
    });
    place.good(&["baseline", "EXP-0001"]);
    let warning = "the plans were not the same: `agents` 2 ";
    let text = place.good(&["measured", "EXP-0001"]);
    assert!(text.contains("numbers: adopt") && text.contains(warning), "{text}");
    let page = place.good(&["record", "EXP-0001"]);
    assert!(page.contains("the plans were not the same"), "{page}");
}

#[test]
fn who_gives_the_connection_does_not_go_into_git() {
    let place = place();
    place.good(&["propose", "EXP-0001"]);
    place.measure("h-1", 0.5, |run| run.environment.isp = Some("the line of my aunt".into()));
    place.good(&["baseline", "EXP-0001"]);
    place.good(&["measured", "EXP-0001"]);
    let page = place.good(&["record", "EXP-0001"]);
    assert!(page.contains("\"isp\": \"sealed ") && !page.contains("aunt"), "{page}");
    let written = std::fs::read_dir(place.lab.decisions()).unwrap().map(|entry| entry.unwrap().path());
    for file in written.filter(|path| path.is_file()) {
        assert!(!std::fs::read_to_string(&file).unwrap().contains("aunt"), "{}", file.display());
    }
}

#[test]
fn a_bad_answer_is_kept_and_cannot_be_approved() {
    let place = place();
    place.good(&["propose", "EXP-0001"]);
    place.measure("h-1", 0.4, |run| {
        if run.arm == "C" {
            run.outcome = Outcome::Rejected { failed: vec!["tests".into()] };
            run.tvc_ms = None;
        }
    });
    place.good(&["baseline", "EXP-0001"]);
    let text = place.good(&["measured", "EXP-0001"]);
    assert!(text.contains("numbers: reject"), "{text}");
    let (code, text) = place.at_a_terminal(&["approve", "EXP-0001", "--by", "Grace"], "approve EXP-0001");
    assert_eq!(code, 1);
    for missing in ["it says `reject`", "nobody else has reproduced it", "no change set"] {
        assert!(text.contains(missing), "{missing} not in {text}");
    }
    let reject = ["reject", "EXP-0001", "--by", "Grace", "--why", "the tests do not pass"];
    assert_eq!(place.at_a_terminal(&reject, "reject EXP-0001").0, 0);
    let list = place.good(&["experiments", "list", "--state", "rejected", "--find", "do not pass"]);
    assert!(list.contains("EXP-0001"), "{list}");
    assert!(!place.good(&["experiments", "backlog"]).contains("EXP-0001"));
}

#[test]
fn the_backlog_goes_by_what_it_could_give() {
    let place = place();
    for (title, impact) in [("easy", "low"), ("some", "medium"), ("a lot", "high")] {
        let line = ["--line", "tools", "--impact", impact, "--owner", "ada", "--", "true"];
        place.good(&[["experiments", "new", "--title", title].as_slice(), &line].concat());
    }
    place.good(&["propose", "EXP-0001"]);
    let text = place.good(&["--json", "experiments", "backlog"]);
    let rows: Vec<serde_json::Value> = text.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    let ids: Vec<_> = rows.iter().map(|row| row["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["EXP-0001", "EXP-0004", "EXP-0003", "EXP-0002"]);
}

/// Our program in a folder of its own, so that the only programs next to it are those of the test.
fn alone(folder: &Path) -> PathBuf {
    let own = Path::new(env!("CARGO_BIN_EXE_cc-lab"));
    let there = folder.join("cc-lab");
    if std::fs::hard_link(own, &there).is_err() {
        std::fs::copy(own, &there).unwrap();
    }
    there
}

fn script(path: &Path, text: &str) {
    write(path, text);
    std::fs::set_permissions(path, PermissionsExt::from_mode(0o755)).unwrap();
}

#[test]
fn another_word_is_another_program() {
    let place = place();
    let folder = tempfile::tempdir().unwrap();
    let own = alone(folder.path());
    script(
        &folder.path().join("cc-bench"),
        "#!/bin/sh\necho \"$CC_LAB_HOME|$*\"\n[ \"$1\" = die ] && kill -TERM $$\ncat\nexit 7\n",
    );
    let mut child = Command::new(&own)
        .args(["--lab", "/some/lab", "bench", "run", "--lab-like", "a b"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"through").unwrap();
    let output = child.wait_with_output().unwrap();
    assert_eq!(output.status.code(), Some(7));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "/some/lab|run --lab-like a b\nthrough");

    let killed = Command::new(&own).args(["bench", "die"]).stdin(Stdio::null()).output().unwrap();
    assert_eq!(killed.status.signal(), Some(15));
    let (code, text) = said(place.command(&["no-such-thing"]).output().unwrap());
    assert_eq!(code, 2);
    assert!(text.contains("cc-no-such-thing"), "{text}");
}

#[test]
fn a_new_version_makes_a_baseline_old() {
    let place = place();
    place.good(&["propose", "EXP-0001"]);
    place.measure("h-1", 0.5, |_| ());
    place.good(&["baseline", "EXP-0001"]);

    let folder = tempfile::tempdir().unwrap();
    let own = alone(folder.path());
    let asks = |version: &str, words: &[&str]| {
        let mut today = environment("h-1");
        today.claude = None;
        today.tools.insert("claude".into(), version.into());
        let today = serde_json::to_string(&today).unwrap();
        // It only answers if it was asked for the tools of the baseline.
        script(
            &folder.path().join("cc-host"),
            &format!("#!/bin/sh\ncase \"$*\" in *'--tools claude,git') echo '{today}' ;; *) exit 1 ;; esac\n"),
        );
        said(Command::new(&own).arg("--lab").arg(place.lab.root()).args(words).output().unwrap())
    };
    let (code, text) = asks("2.1.358", &["stale"]);
    assert_eq!(code, 0, "{text}");
    let (code, text) = asks("2.2.0", &["stale"]);
    assert_eq!(code, 1);
    assert!(text.contains("`claude.version` was 2.1.358 and is 2.2.0"), "{text}");
    let (code, text) = asks("2.2.0", &["status"]);
    assert_eq!(code, 0);
    for line in
        ["to repeat: EXP-0001", "done     a baseline of whole tasks: EXP-0001", "done     independent validation"]
    {
        assert!(text.contains(line), "{line} not in {text}");
    }
}

#[test]
fn a_lab_is_made_and_looked_at() {
    let folder = tempfile::tempdir().unwrap();
    let place = place();
    let new = folder.path().join("new");
    let from = place.lab.root().to_str().unwrap();
    place.good(&["init", new.to_str().unwrap(), "--from", from]);
    let mut doctor = place.command(&["doctor"]);
    let (code, text) = said(doctor.env("CC_LAB_HOME", &new).output().unwrap());
    // Nobody can approve yet, and a machine of GitHub has not everything.
    assert_eq!(code, 1);
    assert!(text.contains("2 tasks, and 1 of them are reserved") && text.contains("approvers"), "{text}");
    let (code, text) = place.run(&["show-me", "x"]);
    assert_eq!(code, 2, "{text}");
}
