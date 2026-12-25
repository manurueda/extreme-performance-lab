//! `cc-bench plan` and `run`, with programs that are not Claude Code.

mod common;

use common::Lab;
use lab_core::run::Outcome;
use std::fs;
use std::path::Path;

const HEAD: &str = r#"
title = "A shell that waits and one that does not"
line = "terminal"
hypothesis = "whoever does not wait ends before"
impact = "low"
owner = "ada"
rollback = "nothing to undo"
"#;

fn experiment(lab: &Lab, id: &str, rest: &str) {
    lab.write(&format!("experiments/{id}.toml"), &format!("id = \"{id}\"{HEAD}{rest}"));
}

const TWO_ARMS: &str = r#"
[workload]
kind = "command"
prepare = ["sh", "-c", "echo prepared"]
command = ["sh", "-c", "{script}"]
[metrics]
primary = "wall_ms"
[schedule]
blocks = 3
warmup = 1
timeout_s = 30
[[arm]]
name = "waits"
role = "baseline"
vars = { script = "echo $WHO; sleep 0.05" }
env = { WHO = "me" }
[[arm]]
name = "does not"
vars = { script = "exit 0" }
"#;

#[test]
fn a_plan_counts_only_what_somebody_wants() {
    let lab = Lab::new();
    experiment(&lab, "EXP-0001", TWO_ARMS);
    let (code, plan, _) = lab.bench(&["--json", "plan", "EXP-0001", "--only", "waits"]);
    let plan: serde_json::Value = serde_json::from_str(&plan).unwrap();
    assert_eq!((code, plan["runs"].as_u64(), plan["longest_s"].as_f64()), (Some(0), Some(4), Some(120.0)));
    let (_, _, said) = lab.bench(&["run", "EXP-0001", "--only", "waits"]);
    assert!(said.contains("  4 runs, 2 min at most"), "{said}");
    let (code, _, why) = lab.bench(&["plan", "EXP-0001", "--only", "nobody"]);
    assert!(code == Some(2) && why.contains("no arm and no task called `nobody`"), "{why}");
}

#[test]
fn one_block_to_look_at_it_and_then_the_others() {
    let lab = Lab::new();
    experiment(&lab, "EXP-0001", TWO_ARMS);
    let run = |more: &[&str]| lab.bench(&[&["run", "EXP-0001"], more].concat());
    let blocks = || lab.records().iter().map(|record| record.block).collect::<Vec<_>>();
    let (code, _, said) = run(&["--blocks", "1"]);
    // Two to warm up, and one of each arm.
    assert!(code == Some(0) && said.contains("  4 runs, 2 min at most"), "{said}");
    assert!(said.contains("with one block the answer"), "{said}");
    assert_eq!(blocks(), [0, 0]);
    // Nobody goes on without saying so, and what is there does not run again.
    assert_eq!(run(&["--blocks", "2"]).0, Some(2));
    assert_eq!(run(&["--blocks", "2", "--resume"]).0, Some(0));
    assert_eq!(blocks(), [0, 0, 1, 1]);
    assert_eq!(run(&["--resume"]).0, Some(0));
    assert_eq!(blocks(), [0, 0, 1, 1, 2, 2]);
    // More than there are is all of them, and none is not a number of blocks.
    assert!(run(&["--blocks", "9", "--resume"]).1.contains("0 runs"));
    assert_eq!(run(&["--blocks", "0"]).0, Some(2));
}

#[test]
fn a_long_order_does_not_hide_what_is_above_it() {
    let lab = Lab::new();
    let lines = |id: &str, blocks: &str| {
        experiment(&lab, id, &TWO_ARMS.replace("blocks = 3", blocks));
        let (code, plan, _) = lab.bench(&["plan", id]);
        assert_eq!(code, Some(0));
        (plan.lines().filter(|line| line.contains("warm")).count(), plan)
    };
    // The first block is to warm up.
    let (shown, plan) = lines("EXP-0001", "blocks = 19");
    assert!(shown == 40 && !plan.contains("--json"), "{plan}");
    let (shown, plan) = lines("EXP-0002", "blocks = 100");
    assert!(shown == 40 && plan.contains("and 162 more. With --json they are all there"), "{plan}");
    let (_, plan, _) = lab.bench(&["--json", "plan", "EXP-0002"]);
    let plan: serde_json::Value = serde_json::from_str(&plan).unwrap();
    assert_eq!(plan["order"].as_array().unwrap().len(), 202);
}

#[test]
fn each_arm_runs_once_in_each_block_and_everything_is_written_down() {
    let lab = Lab::new();
    experiment(&lab, "EXP-0001", TWO_ARMS);
    let (code, plan, _) = lab.bench(&["plan", "EXP-0001"]);
    assert_eq!(code, Some(0));
    assert!(plan.contains("8 runs") && plan.contains("nobody pays") && plan.contains("3 blocks"), "{plan}");
    let (code, plan, _) = lab.bench(&["--json", "plan", "EXP-0001"]);
    let plan: serde_json::Value = serde_json::from_str(&plan).unwrap();
    assert_eq!((code, plan["runs"].as_u64(), plan["longest_s"].as_f64()), (Some(0), Some(8), Some(240.0)));

    let (code, said, _) = lab.bench(&["run", "EXP-0001"]);
    assert_eq!(code, Some(0));
    assert!(said.contains("6 runs, 6 accepted"), "{said}");
    let records = lab.records();
    let order: Vec<_> = plan["order"].as_array().unwrap().iter().filter(|line| line["warmup"] == false).collect();
    assert_eq!(records.len(), 6);
    for (record, line) in records.iter().zip(order) {
        assert_eq!(
            (Some(record.arm.as_str()), Some(u64::from(record.order))),
            (line["arm"].as_str(), line["order"].as_u64())
        );
        assert_eq!(record.outcome, Outcome::Accepted);
        assert_eq!(record.problems, Vec::<String>::new());
        let ms = |name: &str| *record.metrics[name].measured().unwrap();
        assert!(ms("own_ms") < ms("wall_ms") && ms("max_rss_bytes") > 0.0);
        assert_eq!(record.arm == "waits", ms("wall_ms") > 50.0, "{} took {}", record.arm, ms("wall_ms"));
        assert_eq!(record.environment.site.as_deref(), Some("here"));
        let folder = lab.folder_of(record);
        assert_eq!(fs::read_to_string(folder.join("prepare.txt")).unwrap(), "prepared\n");
        assert_eq!(
            fs::read_to_string(folder.join("stdout.txt")).unwrap(),
            if record.arm == "waits" { "me\n" } else { "" }
        );
        for (file, hash) in &record.files {
            assert_eq!(lab_core::private::sha256(&fs::read(folder.join(file)).unwrap()), *hash, "{file}");
        }
        for file in ["events.jsonl", "measures.jsonl", "experiment.json", "stdout.txt"] {
            assert!(record.files.contains_key(file), "{file}");
        }
    }
}

#[test]
fn it_goes_on_where_it_was_and_not_with_another_experiment() {
    let lab = Lab::new();
    experiment(&lab, "EXP-0001", TWO_ARMS);
    assert_eq!(lab.bench(&["run", "EXP-0001", "--only", "waits"]).0, Some(0));
    assert_eq!(lab.records().len(), 3);
    let (code, _, why) = lab.bench(&["run", "EXP-0001"]);
    assert_eq!(code, Some(2));
    assert!(why.contains("has 3 runs already"), "{why}");
    let (code, said, _) = lab.bench(&["run", "EXP-0001", "--resume"]);
    assert_eq!(code, Some(0));
    assert!(said.contains("3 runs, 3 accepted, and 3 that were there"), "{said}");
    assert_eq!(lab.records().iter().map(|record| record.order).collect::<Vec<_>>(), [2, 3, 4, 5, 6, 7]);
    // More blocks are the same experiment, and another command is not.
    experiment(&lab, "EXP-0001", &TWO_ARMS.replace("blocks = 3", "blocks = 4"));
    assert_eq!(lab.bench(&["run", "EXP-0001", "--resume"]).0, Some(0));
    assert_eq!(lab.records().len(), 8);
    assert!(lab.bench(&["run", "EXP-0001", "--resume"]).1.contains("0 runs"));
    experiment(&lab, "EXP-0001", &TWO_ARMS.replace("sleep 0.05", "sleep 0.06"));
    let (code, _, why) = lab.bench(&["run", "EXP-0001", "--resume"]);
    assert_eq!(code, Some(2));
    assert!(why.contains("has changed since"), "{why}");
    assert_eq!(lab.bench(&["run", "EXP-0001", "--only", "nobody"]).0, Some(2));
}

#[test]
fn a_program_that_is_built_again_halfway_is_not_what_was_measured() {
    use std::os::unix::fs::PermissionsExt;
    let lab = Lab::new();
    let build = |text: &str| {
        let made = lab.write("new-tool", text);
        fs::set_permissions(&made, fs::Permissions::from_mode(0o755)).unwrap();
        fs::rename(made, lab.path().join("tool")).unwrap();
    };
    build("#!/bin/sh\nexit 0\n");
    let two = r#"
        workload = { kind = "command", command = ["{program}", "x"] }
        metrics = { primary = "wall_ms" }
        schedule = { blocks = 1 }
        [[arm]]
        name = "sh"
        role = "baseline"
        vars = { program = "echo" }
        [[arm]]
        name = "tool"
        vars = { program = "./tool" }
    "#;
    experiment(&lab, "EXP-0006", two);
    assert_eq!(lab.bench(&["run", "EXP-0006"]).0, Some(0));
    let print = |record: &lab_core::run::RunRecord| record.environment.program.clone().unwrap();
    // Two arms are two programs, and that is what they are for.
    let first = lab.records();
    assert!(first.iter().all(|record| record.problems.is_empty()), "{first:?}");
    let before = first.iter().find(|record| record.arm == "tool").map(print).unwrap();
    assert!(before.starts_with("tool "), "{before}");

    build("#!/bin/sh\n# faster\nexit 0\n");
    experiment(&lab, "EXP-0006", &two.replace("blocks = 1", "blocks = 2"));
    let (code, said, _) = lab.bench(&["run", "EXP-0006", "--resume"]);
    assert_eq!(code, Some(0));
    assert!(said.contains("2 runs, 2 accepted"), "{said}");
    let later: Vec<_> = lab.records().into_iter().filter(|record| record.block == 1).collect();
    assert_eq!(later.len(), 2);
    for record in later {
        if record.arm == "sh" {
            assert_eq!(record.problems, Vec::<String>::new());
        } else {
            let wanted = format!("program is {} and was {before} in the first run of this arm", print(&record));
            assert_eq!(record.problems, [wanted]);
        }
    }
}

#[test]
fn whoever_fails_is_written_down_and_what_never_starts_ends_it() {
    let lab = Lab::new();
    experiment(&lab, "EXP-0002", &TWO_ARMS.replace("exit 0", "exit 7").replace("warmup = 1", "warmup = 0"));
    // An arm whose work is wrong does not stop anybody.
    assert_eq!(lab.bench(&["run", "EXP-0002"]).0, Some(0));
    let records = lab.records();
    let failed: Vec<_> = records.iter().filter(|record| record.arm == "does not").collect();
    assert_eq!((records.len(), failed.len()), (6, 3));
    assert!(failed.iter().all(|record| record.outcome == Outcome::Rejected { failed: vec!["ended with 7".into()] }));
    assert!(failed.iter().all(|record| !record.metrics.contains_key("wall_ms")));

    let lab = Lab::new();
    let gone = TWO_ARMS.replace(r#"command = ["sh", "#, r#"command = ["no-such-program", "#).replace("warmup = 1", "");
    experiment(&lab, "EXP-0003", &gone);
    let (code, said, _) = lab.bench(&["run", "EXP-0003"]);
    assert_eq!(code, Some(1));
    assert!(said.contains("3 runs in a row failed"), "{said}");
    assert_eq!(lab.records().len(), 3);
}

#[test]
fn a_probe_says_its_own_numbers() {
    let lab = Lab::new();
    let line = r#"{"v":1,"probe":"net.tls","metrics":{"handshake_ms":{"unit":"ms","samples":[NUMBER,9,1]}}}"#;
    lab.write("probe.sh", &format!("echo '{}' | sed s/NUMBER/$1/\n", line));
    experiment(
        &lab,
        "EXP-0004",
        r#"
        workload = { kind = "probe", command = ["sh", "probe.sh", "{number}"] }
        metrics = { primary = "handshake_ms" }
        schedule = { blocks = 1 }
        [[arm]]
        name = "a"
        role = "baseline"
        vars = { number = "3" }
        [[arm]]
        name = "b"
        vars = { number = "5" }
        "#,
    );
    assert_eq!(lab.bench(&["run", "EXP-0004"]).0, Some(0));
    let mut said: Vec<_> =
        lab.records().iter().map(|one| (one.arm.clone(), *one.metrics["handshake_ms"].measured().unwrap())).collect();
    said.sort_by(|one, other| one.0.cmp(&other.0));
    assert_eq!(said, [("a".to_owned(), 3.0), ("b".to_owned(), 5.0)]);
    let measures = fs::read_to_string(lab.folder_of(&lab.records()[0]).join("measures.jsonl")).unwrap();
    assert_eq!(measures.lines().count(), 1);
}

#[test]
fn a_probe_that_goes_out_another_way_says_who_gives_that_connection() {
    let line = r#"{"v":1,"probe":"net.path","labels":{"isp":"WHO"},"metrics":{"rtt_ms":{"unit":"ms","samples":[3]}}}"#;
    for (varies, valid) in [("varies = [\"isp\"]", 4), ("", 2)] {
        let lab = Lab::new();
        lab.write("probe.sh", &format!("echo '{line}' | sed s/WHO/$1/\n"));
        experiment(
            &lab,
            "EXP-0006",
            &format!(
                r#"
                {varies}
                workload = {{ kind = "probe", command = ["sh", "probe.sh", "{{who}}"] }}
                metrics = {{ primary = "rtt_ms" }}
                schedule = {{ blocks = 2 }}
                [[arm]]
                name = "one"
                role = "baseline"
                vars = {{ who = "home" }}
                [[arm]]
                name = "unnamed"
                vars = {{ who = "unknown" }}
                "#
            ),
        );
        lab.bench(&["run", "EXP-0006"]);
        let records = lab.records();
        assert_eq!(records.len(), 4);
        for record in &records {
            let isp = (record.arm == "one").then_some("home");
            assert_eq!(record.environment.isp.as_deref(), isp, "{record:?}");
        }
        // If nobody wrote that it changes, two providers are two places.
        assert_eq!(records.iter().filter(|record| record.valid()).count(), valid, "{records:#?}");
    }
}

#[test]
fn load_grows_until_programs_fail() {
    let lab = Lab::new();
    // With more than two at once somebody is there already, and then it fails. A folder is made by one of them only.
    lab.write(
        "few.sh",
        "for seat in 1 2; do if (set -C; : > seat-$seat) 2>/dev/null; then sleep 0.2; rm seat-$seat; exit 0; fi; done; sleep 0.05; exit 1\n",
    );
    experiment(
        &lab,
        "EXP-0005",
        r#"
        workload = { kind = "load", command = ["{shell}", "few.sh"], copies = [8, 1, 16, 32] }
        metrics = { primary = "runs_per_s" }
        schedule = { blocks = 1, stop_after_failures = 2, timeout_s = 20 }
        [[arm]]
        name = "a"
        role = "baseline"
        vars = { shell = "sh" }
        [[arm]]
        name = "b"
        vars = { shell = "sh" }
        "#,
    );
    assert_eq!(lab.bench(&["run", "EXP-0005", "--only", "a"]).0, Some(0));
    let records = lab.records();
    let ends: Vec<_> = records.iter().map(|record| (record.copies, record.outcome.word())).collect();
    assert_eq!(ends, [(1, "accepted"), (8, "rejected"), (16, "rejected"), (32, "stopped")]);
    assert!(matches!(&records[3].outcome, Outcome::Stopped { why } if why.contains("2 levels in a row failed")));
    // The end of a climb is an answer, and nobody climbs again.
    assert!(lab.bench(&["run", "EXP-0005", "--only", "a", "--resume"]).1.contains("0 runs"));
}

#[test]
fn suites_and_what_there_is() {
    let lab = Lab::new();
    experiment(&lab, "EXP-0001", &TWO_ARMS.replace("blocks = 3", "blocks = 1"));
    experiment(&lab, "EXP-0002", &TWO_ARMS.replace("blocks = 3", "blocks = 1"));
    lab.write("suites/b01.toml", "id = \"B01\"\ntitle = \"Starts\"\nexperiments = [\"EXP-0002\", \"EXP-0001\"]\n");
    lab.write("experiments/scenario.toml", "seed = 1\n");
    lab.write("experiments/EXP-0009.toml", "id = 3\n");
    assert_eq!(lab.bench(&["run", "B01"]).0, Some(0));
    assert_eq!(lab.records().len(), 4);
    let (code, all, _) = lab.bench(&["list"]);
    assert_eq!(code, Some(0));
    assert!(all.contains("[2 runs]") && all.contains("B01") && all.contains("EXP-0009.toml"), "{all}");
    assert!(!all.contains("scenario"), "{all}");
    assert_eq!(lab.bench(&["run", "B02"]).0, Some(2));
}

#[test]
fn two_at_once_would_measure_each_other() {
    let lab = Lab::new();
    experiment(&lab, "EXP-0001", TWO_ARMS);
    fs::create_dir_all(lab.path().join("data")).unwrap();
    let file = fs::File::create(lab.path().join("data/bench.lock")).unwrap();
    rustix::fs::flock(&file, rustix::fs::FlockOperation::LockExclusive).unwrap();
    let (code, _, why) = lab.bench(&["run", "EXP-0001"]);
    assert_eq!(code, Some(2));
    assert!(why.contains("another experiment is running"), "{why}");
    assert!(!Path::new(&lab.path().join("data/runs")).exists());
}

const ASKS: &str = r#"
[workload]
kind = "command"
command = ["sh", "-c", "claude -p {what} --model claude-opus-5-6 --effort medium FORMAT"]
[metrics]
primary = "wall_ms"
[schedule]
blocks = 3
timeout_s = 30
[[arm]]
name = "one"
role = "baseline"
vars = { what = "one" }
[[arm]]
name = "two"
vars = { what = "two" }
"#;

#[test]
fn a_command_that_starts_claude_code_costs_money_too() {
    let lab = Lab::new();
    // Something with the same name, that says what it cost as the real one does.
    let program = lab.write(
        "bin/claude",
        "#!/bin/sh\necho x >> asked\n[ \"$CLAUDE_CODE_DISABLE_FAST_MODE\" = 1 ] || exit 9\n\
         case \"$*\" in *json*) echo '{\"type\":\"result\",\"session_id\":\"s\",\"total_cost_usd\":0.4}';; esac\n",
    );
    fs::set_permissions(&program, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let path = format!("env = {{ PATH = \"{}:/usr/bin:/bin\" }}", program.parent().unwrap().display());
    let arms = ASKS.replace("vars =", &format!("{path}\nvars ="));
    let asked = || fs::read_to_string(lab.path().join("asked")).unwrap_or_default().lines().count();

    experiment(&lab, "EXP-0005", &arms.replace("FORMAT", "--output-format json"));
    let (_, plan, _) = lab.bench(&["plan", "EXP-0005"]);
    assert!(plan.contains("somebody pays") && !plan.contains("warning: the arm"), "{plan}");
    let (code, _, why) = lab.bench(&["run", "EXP-0005"]);
    assert_eq!(code, Some(2));
    assert!(why.contains("--spend"), "{why}");
    assert_eq!(asked(), 0);
    // Three of them are more than a dollar, and then nobody asks again.
    let (code, said, _) = lab.bench(&["run", "EXP-0005", "--spend", "--limit-usd", "1"]);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("1.20 USD") && said.contains("are spent"), "{said}");
    assert_eq!(asked(), 3);
    assert!(lab.records().iter().all(|record| record.cost_usd == lab_core::Observed::Known(0.4)));
    // The cost was read, and then what was printed went.
    assert!(lab.records().iter().all(|record| record.gone.contains_key("stdout.txt")));
    assert!(lab.records().iter().all(|record| !lab.folder_of(record).join("stdout.txt").exists()));

    // Whoever does not say what it costs does not even begin.
    experiment(&lab, "EXP-0006", &arms.replace("FORMAT", ""));
    let (code, _, why) = lab.bench(&["run", "EXP-0006", "--spend", "--limit-usd", "1"]);
    assert_eq!(code, Some(2));
    assert!(why.contains("--output-format json"), "{why}");
    // It promises to say it, and does not.
    experiment(&lab, "EXP-0007", &arms.replace("FORMAT", "; echo json"));
    let (code, said, _) = lab.bench(&["run", "EXP-0007", "--spend", "--limit-usd", "1"]);
    assert_eq!(code, Some(1), "{said}");
    assert!(said.contains("nobody can hold the limit"), "{said}");
    assert_eq!(asked(), 4);

    // And if it asks nobody before it does something, that has to be said too.
    for flag in ["--dangerously-skip-permissions", "--permission-mode bypassPermissions"] {
        experiment(&lab, "EXP-0008", &arms.replace("FORMAT", &format!("--output-format json {flag}")));
        let (code, _, why) = lab.bench(&["run", "EXP-0008", "--spend", "--limit-usd", "9"]);
        assert_eq!(code, Some(2));
        assert!(why.contains("--without-permissions") && why.contains("not a sandbox"), "{why}");
        assert_eq!(asked(), 4);
    }
    let words = ["run", "EXP-0008", "--spend", "--limit-usd", "9", "--without-permissions"];
    assert_eq!(lab.bench(&words).0, Some(0));
    assert_eq!(asked(), 10);
}

#[test]
fn whoever_takes_long_says_how_the_machine_was_meanwhile() {
    let lab = Lab::new();
    let text = TWO_ARMS.replace("sleep 0.05", "sleep 3").replace("blocks = 3", "blocks = 1").replace("warmup = 1", "");
    experiment(&lab, "EXP-0008", &text);
    assert_eq!(lab.bench(&["run", "EXP-0008"]).0, Some(0));
    for record in lab.records() {
        let long = record.arm == "waits";
        for name in ["cpu_ratio", "memory_used_bytes"] {
            assert_eq!(record.metrics.contains_key(name), long, "{name} of {}", record.arm);
        }
        let busy = record.metrics.get("cpu_ratio").and_then(|ratio| ratio.measured().copied());
        assert!(busy.is_none_or(|busy| (0.0..=1.0).contains(&busy)), "{busy:?}");
    }
}

/// A program that starts Claude Code by itself gets our provider and nothing of whoever measures.
#[test]
fn a_command_can_have_our_provider() {
    let lab = Lab::new();
    lab.write(
        "experiments/scenario.toml",
        "[[rule]]\nname = \"hello\"\nexpected = true\nanswer = [{ text = \"ok\" }]\n",
    );
    // It does not ask anything, so the scenario does not go as it is written.
    let script = "ls $CLAUDE_CONFIG_DIR; touch $CLAUDE_CONFIG_DIR/been; echo $ANTHROPIC_API_KEY $ANTHROPIC_BASE_URL; \
                  test $0 = sh";
    let with = |more: &str| {
        format!(
            "[workload]\nkind = \"command\"\ncommand = [\"sh\", \"-c\", \"{script}\", \"sh\", \"claude\", \"{{arm}}\"]\n\
             {more}\n[metrics]\nprimary = \"wall_ms\"\n[schedule]\nblocks = 2\n\
             [[arm]]\nname = \"a\"\nrole = \"baseline\"\nvars = {{ arm = \"a\" }}\n\
             [[arm]]\nname = \"b\"\nvars = {{ arm = \"b\" }}\n"
        )
    };
    experiment(&lab, "EXP-0001", &with(""));
    experiment(&lab, "EXP-0002", &with("simulate = \"scenario.toml\""));
    assert!(lab.bench(&["run", "EXP-0001"]).2.contains("--spend"), "without our provider somebody pays");
    assert!(lab.bench(&["plan", "EXP-0002"]).1.contains("nobody pays"));
    // It has the words of who starts Claude Code, so what it prints would go.
    let words = ["run", "EXP-0002", "--keep-conversation"];
    let ran =
        lab.command(&words).env("ANTHROPIC_API_KEY", "sk-of-somebody").env("CLAUDE_CONFIG_DIR", "/theirs").output();
    assert_eq!(common::said(ran.unwrap(), &words).0, Some(0));
    let records = lab.records();
    assert_eq!(records.len(), 4);
    for (at, record) in records.iter().enumerate() {
        assert_eq!((record.dataset, &record.outcome), (lab_core::run::Dataset::Simulated, &Outcome::Accepted));
        assert!(record.problems.iter().any(|one| one.contains("nobody asked for `hello`")), "{:?}", record.problems);
        let said = lab.file_of(record, "stdout.txt");
        assert!(said.contains(&format!("{} http://127.0.0.1:", cc_sim::key::DUMMY)), "{said}");
        assert_eq!(said.contains("been"), at > 0, "all of them share a folder that is not theirs: {said}");
    }
}

/// A probe that compares several things by itself is an experiment with an arm for each.
#[test]
fn an_arm_is_one_of_the_things_that_a_probe_compares() {
    let lab = Lab::new();
    let line = |way: &str, ms: u32| {
        format!(
            r#"{{"v":1,"probe":"t.way","labels":{{"way":"{way}"}},"metrics":{{"wall_ms":{{"unit":"ms","samples":[{ms}]}}}}}}"#
        )
    };
    lab.write("both.txt", &format!("{}\n{}\n", line("one", 3), line("other", 5)));
    let arm = |way: &str, role: &str| format!("[[arm]]\nname = \"{way}\"\n{role}\nvars = {{ way = \"{way}\" }}\n");
    let rest = format!(
        "[workload]\nkind = \"probe\"\ncommand = [\"cat\", \"both.txt\"]\nselect = {{ way = \"{{way}}\" }}\n\
         [metrics]\nprimary = \"wall_ms\"\n[schedule]\nblocks = 1\n{}{}{}",
        arm("one", "role = \"baseline\""),
        arm("other", ""),
        arm("none", "")
    );
    experiment(&lab, "EXP-0001", &rest);
    assert_eq!(lab.bench(&["run", "EXP-0001"]).0, Some(0));
    for record in lab.records() {
        let took = record.metrics.get("wall_ms").and_then(|ms| ms.measured().copied());
        match record.arm.as_str() {
            "one" => assert_eq!(took, Some(3.0)),
            "other" => assert_eq!(took, Some(5.0)),
            _ => assert!(matches!(&record.outcome, Outcome::Failed { why } if why.contains("no measure with"))),
        }
    }
}

#[test]
fn a_program_that_does_not_say_what_decides_does_not_run_for_hours() {
    let line = |way: &str| {
        format!(
            r#"{{"v":1,"probe":"t.way","labels":{{"way":"{way}"}},"metrics":{{"wall_ms":{{"unit":"ms","samples":[3]}}}}}}"#
        )
    };
    let rest = "[workload]\nkind = \"probe\"\ncommand = [\"cat\", \"both.txt\", \"{no}\"]\n[metrics]\nprimary = \"NAME\"\n\
                [[arm]]\nname = \"a\"\nrole = \"baseline\"\nvars = { no = \"/dev/null\" }\n\
                [[arm]]\nname = \"b\"\nvars = { no = \"/dev/null\" }\n";
    for (name, why) in [("wall_ms", "`select` has to say"), ("whole_ms", "did not say `whole_ms`")] {
        let lab = Lab::new();
        lab.write("both.txt", &format!("{}\n{}\n", line("one"), line("other")));
        experiment(&lab, "EXP-0001", &rest.replace("NAME", name));
        let (code, said, _) = lab.bench(&["run", "EXP-0001"]);
        assert_eq!(code, Some(1));
        assert!(said.contains(why), "{said}");
        assert_eq!(lab.records().len(), 3, "it ends after three");
    }
}

#[test]
fn what_is_too_much_runs_if_somebody_asks_and_what_is_missing_is_left_out() {
    let lab = Lab::new();
    let line = r#"{"v":1,"probe":"some.probe","metrics":{"round_trip_ms":{"unit":"ms","samples":[2]}}}"#;
    lab.write("probe.sh", &format!("echo '{line}'\n"));
    lab.write("needs.sh", "echo looking; [ \"$1\" != pine ] || { echo \"$1: not installed\"; exit 1; }\n");
    experiment(
        &lab,
        "EXP-0004",
        r#"
        metrics = { primary = "round_trip_ms" }
        schedule = { blocks = 2 }
        [workload]
        kind = "probe"
        command = ["sh", "probe.sh", "{terminal}", "{windows}"]
        needs = ["sh", "needs.sh", "{terminal}"]
        [[factor]]
        name = "terminal"
        levels = [{ name = "oak", vars = { terminal = "oak" } }, { name = "pine", vars = { terminal = "pine" } }]
        [[factor]]
        name = "windows"
        levels = [
          { name = "1 window", vars = { windows = "1" } },
          { name = "5 windows", vars = { windows = "5" } },
          { name = "100 windows", vars = { windows = "100" }, if_asked = true },
        ]
        "#,
    );
    let runs = |words: &[&str]| {
        let (code, plan, why) = lab.bench(&[&["--json", "plan", "EXP-0004"], words].concat());
        assert_eq!(code, Some(0), "{why}");
        serde_json::from_str::<serde_json::Value>(&plan).unwrap()["runs"].as_u64().unwrap()
    };
    assert_eq!(runs(&[]), 8);
    assert_eq!(runs(&["--with", "100 windows"]), 12);
    assert_eq!(runs(&["--with", "oak + 100 windows"]), 10);
    // Whoever names one has asked for it.
    assert_eq!(runs(&["--only", "oak + 100 windows"]), 2);
    let (_, plan, _) = lab.bench(&["plan", "EXP-0004"]);
    assert!(plan.contains("only if somebody asks, and not in here: --with \"100 windows\""), "{plan}");
    let (code, _, why) = lab.bench(&["plan", "EXP-0004", "--with", "5 windows"]);
    assert!(code == Some(2) && why.contains("nothing of EXP-0004 waits"), "{why}");

    // What is not here is said, and is no failure.
    let (code, said, _) = lab.bench(&["run", "EXP-0004"]);
    assert_eq!(code, Some(0));
    assert!(said.contains("4 runs, 4 accepted"), "{said}");
    assert!(said.contains("`pine + 5 windows` was left out: pine: not installed"), "{said}");
    let arms = || lab.records().into_iter().map(|one| one.arm).collect::<std::collections::BTreeSet<_>>();
    assert_eq!(arms().into_iter().collect::<Vec<_>>(), ["oak + 1 window", "oak + 5 windows"]);
    // Whoever has the memory goes on with what is missing.
    assert_eq!(lab.bench(&["run", "EXP-0004", "--resume", "--with", "100 windows"]).0, Some(0));
    assert_eq!((lab.records().len(), arms().contains("oak + 100 windows")), (6, true));

    // Nobody goes on without knowing what is here.
    let text = fs::read_to_string(lab.path().join("experiments/EXP-0004.toml")).unwrap();
    let nobody = text.replace("needs = [\"sh\"", "needs = [\"no-such-program\"").replace("EXP-0004", "EXP-0005");
    lab.write("experiments/EXP-0005.toml", &nobody);
    let (code, _, why) = lab.bench(&["run", "EXP-0005"]);
    assert!(code == Some(2) && why.contains("cannot be asked"), "{why}");
}
