//! What the program answers about labs whose numbers are known.

mod common;

use common::*;
use lab_core::event::{Body, Event, RequestFinished, Source};
use lab_core::jsonl::Writer;
use lab_core::run::{Dataset, Outcome};
use lab_core::{Clock, Observed, SystemClock, clock::ManualClock};
use serde_json::json;
use std::time::Duration;

/// Eight blocks where C takes half the time of A.
fn half(experiment: &str) -> Vec<lab_core::run::RunRecord> {
    let near = [0.97, 1.02, 1.0, 0.99, 1.03, 0.98, 1.01, 1.0];
    let blocks = near.iter().enumerate();
    blocks
        .flat_map(|(block, near)| {
            let name = |arm: &str| format!("{experiment}-{arm}-{block}");
            let block = block as u32;
            [
                run(&name("a"), experiment, "A", block, 600_000.0 * near),
                run(&name("c"), experiment, "C", block, 300_000.0 * near),
            ]
        })
        .collect()
}

#[test]
fn an_experiment_says_who_won_and_shows_every_failure() {
    let (_folder, lab) = lab();
    experiment(&lab, "EXP-0001", TWO_ARMS);
    let mut runs = half("EXP-0001");
    let lost = run("EXP-0001-a-late", "EXP-0001", "A", 8, 1.0);
    runs.push(failed(lost, Outcome::Rejected { failed: vec!["hidden tests".into()] }));
    write(&lab, &runs);

    let answer = &lines(&lab, &["experiment", "EXP-0001", "--gate"], 0)[0];
    let verdict = &answer["against"][0]["verdict"];
    assert_eq!(verdict["answer"], "adopt", "{verdict:#}");
    let speedup = verdict["comparison"]["speedup"]["estimate"].as_f64().unwrap();
    assert!((speedup - 2.0).abs() < 1e-9, "{speedup}");
    let baseline = &answer["arms"][0];
    assert_eq!((baseline["side"]["accepted"].as_u64(), baseline["side"]["runs"].as_u64()), (Some(8), Some(9)));
    // All that was spent, failures too: nine dollars for eight.
    assert_eq!(baseline["side"]["cost_per_accepted_usd"]["known"], 1.125);
    assert_eq!(baseline["tokens_per_accepted"]["known"], 2250.0);
    let rmst = baseline["rmst_ms"]["known"].as_f64().unwrap();
    assert!((rmst - (600_000.0 * 8.0 + 3_600_000.0) / 9.0).abs() < 1e-3, "{rmst}");

    let text = said(&lab, &["experiment", "EXP-0001"], 0);
    assert!(text.contains("8 of 9") && text.contains("fails hidden tests"), "{text}");
    assert!(text.contains("8 of 20 runs"), "a p95 needs 20 runs:\n{text}");
    assert!(text.contains("Checks that said no") && text.contains("1 of 9") && text.contains("0 of 8"), "{text}");
    let markdown = said(&lab, &["experiment", "EXP-0001", "--markdown"], 0);
    assert!(markdown.starts_with("## EXP-0001") && markdown.contains("|---|"), "{markdown}");
}

#[test]
fn a_task_is_not_lost_in_the_median_of_all_of_them() {
    let (_folder, lab) = lab();
    experiment(&lab, "EXP-0001", "[[arm]]\nname = \"A\"\nrole = \"baseline\"\n");
    let mut runs = Vec::new();
    for block in 0..3 {
        // One where the model writes nearly all the time, and one that waits for its tools.
        for (task, ms, writes, tools) in [("EP-01", 100_000.0, 0.9, 0.0), ("EP-07", 400_000.0, 0.4, 0.5)] {
            let mut run = run(&format!("{task}-{block}"), "EXP-0001", "A", block, ms + 1000.0 * f64::from(block));
            run.task = Some(task.into());
            let whole = run.tvc_ms.unwrap();
            run.metrics.insert("phase_generation_ms".into(), Observed::Known(whole * writes));
            run.metrics.insert("phase_tools_ms".into(), Observed::Known(whole * tools));
            run.metrics.insert("phase_hooks_ms".into(), Observed::Known(0.0));
            runs.push(run);
        }
    }
    let lost = run("EP-07-late", "EXP-0001", "A", 3, 1.0);
    let mut lost = failed(lost, Outcome::Rejected { failed: vec!["work".into()] });
    lost.task = Some("EP-07".into());
    runs.push(lost);
    write(&lab, &runs);

    let text = said(&lab, &["experiment", "EXP-0001", "--markdown"], 0);
    let rows = |heading: &str| -> Vec<Vec<String>> {
        let (_, table) = text.split_once(heading).unwrap_or_else(|| panic!("no `{heading}` in\n{text}"));
        let rows = table.trim_start().lines().skip(2).take_while(|line| line.starts_with('|'));
        rows.map(|line| line.trim_matches('|').split('|').map(|cell| cell.trim().to_owned()).collect()).collect()
    };
    let each = rows("### Each task, by tvc\\_ms\n");
    assert_eq!(each.len(), 2, "{text}");
    assert_eq!((each[0][0].as_str(), each[0][2].as_str(), each[0][4].as_str()), ("EP-01", "3 of 3", "1m 40s"));
    assert_eq!(each[0][3], "1m 41s \\[too few for an interval\\]");
    // What failed is in what an accepted one cost, and in no time.
    assert_eq!((each[1][2].as_str(), each[1][5].as_str(), each[1][6].as_str()), ("3 of 4", "6m 42s", "\\$1.33"));
    assert!(text.contains("| task | arm | generation | tools | the rest |"), "without what nobody had:\n{text}");
    let parts = rows("### Where the time of accepted runs went, in the mean\n");
    assert_eq!(parts, [["EP-01", "A", "90%", "0%", "10%"], ["EP-07", "A", "40%", "50%", "10%"]]);

    // With one task the first tables say it all.
    write(&lab, &half("EXP-0002"));
    experiment(&lab, "EXP-0002", TWO_ARMS);
    let one = said(&lab, &["experiment", "EXP-0002"], 0);
    assert!(!one.contains("Each task") && !one.contains("Where the time"), "{one}");
}

#[test]
fn a_review_that_is_wanted_is_missing_until_somebody_does_it() {
    use cc_prompt::done::{Better, Done, Of};
    use cc_prompt::review::{Key, Sheet, open, rubric};
    let (_folder, lab) = lab();
    experiment(&lab, "EXP-0001", TWO_ARMS);
    let mut runs = half("EXP-0001");
    runs.iter_mut().for_each(|run| run.repetition = run.block);
    write(&lab, &runs);
    let answer = &lines(&lab, &["experiment", "EXP-0001"], 0)[0];
    assert_eq!(answer["reviews"].as_array().unwrap().len(), 0, "nobody asked for one");

    let path = lab.experiments().join("EXP-0001.toml");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("quality_margin = 0.5", "quality_margin = 0.5, review = true")).unwrap();
    let said_before = said(&lab, &["experiment", "EXP-0001"], 0);
    assert!(said_before.contains("MISSING for 8 of 8 pairs"), "{said_before}");

    let of = Of {
        experiment: "EXP-0001".into(),
        arms: ["A".into(), "C".into()],
        without_patch: Vec::new(),
        runs: (0..8)
            .map(|block| {
                let id = |arm: &str| format!("EXP-0001-{arm}-{block}").as_str().into();
                (format!("EP-01-{block:03}"), [id("a"), id("c")])
            })
            .collect(),
        tasks: Default::default(),
        criteria: Vec::new(),
    };
    let criteria = lab_core::experiment::Decision::default().criteria();
    let rubric = rubric(&criteria);
    let (baseline, candidate) = ("A".to_owned(), "C".to_owned());
    let key = Key {
        review: "ab".into(),
        seed: 1,
        baseline,
        candidate,
        criteria,
        rubric: rubric.clone(),
        identical: Vec::new(),
        of: None,
        packets: Vec::new(),
    };
    let sheet = Sheet { review: "ab".into(), rubric: rubric.clone(), reviewer: "ada".into(), packets: Vec::new() };
    let better = of.runs.keys().enumerate();
    let better = better.map(|(at, name)| (name.clone(), if at < 6 { Better::Baseline } else { Better::Candidate }));
    let done = Done {
        v: 1,
        review: "ab".into(),
        rubric,
        better: better.collect(),
        of,
        at: SystemClock.now().utc,
        reviewers: vec!["ada".into()],
        opened: open(&key, &[sheet], 0.95).unwrap(),
    };
    let folder = lab.data().join("reviews/EXP-0001");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("ab.json"), serde_json::to_vec(&done).unwrap()).unwrap();
    let state = &lines(&lab, &["experiment", "EXP-0001"], 0)[0]["reviews"][0];
    assert_eq!((state["baseline_better"].as_u64(), state["candidate_better"].as_u64()), (Some(6), Some(2)));
    let text = said(&lab, &["experiment", "EXP-0001"], 0);
    assert!(text.contains("is done: 8 of 8 pairs") && text.contains("`C` was better 2 times"), "{text}");
    assert!(!text.contains("ada"), "it names nobody: {text}");
}

#[test]
fn each_candidate_has_to_be_surer_and_each_group_of_tasks_has_its_verdict() {
    use lab_core::task::Split;
    let (_folder, lab) = lab();
    let four =
        format!("{TWO_ARMS}[[arm]]\nname = \"D\"\n[[arm]]\nname = \"E\"\n[[arm]]\nname = \"B\"\nrole = \"current\"\n");
    experiment(&lab, "EXP-0001", &four);
    let mut runs = half("EXP-0001");
    for run in &mut runs {
        run.split = Some(Split::Development);
    }
    // In the tasks that were kept apart nothing is gained.
    for (n, mut kept) in half("EXP-0001").into_iter().enumerate() {
        kept.run_id = format!("kept-{n}").into();
        kept.task = Some("EP-09".into());
        kept.split = Some(Split::Reserved);
        kept.tvc_ms = Some(600_000.0 + f64::from(kept.block));
        runs.push(kept);
    }
    write(&lab, &runs);
    // C is the only one that ran, and there are three that somebody proposes. B is how things are, and not one of them.
    let answer = &lines(&lab, &["experiment", "EXP-0001", "--gate"], 1)[0];
    let against = answer["against"].as_array().unwrap();
    let said: Vec<_> = against.iter().map(|one| (one["split"].as_str(), one["verdict"]["answer"].as_str())).collect();
    assert_eq!(said, [(Some("development"), Some("adopt")), (Some("reserved"), Some("reject"))]);
    let confidence = against[0]["verdict"]["comparison"]["speedup"]["confidence"].as_f64().unwrap();
    assert!((confidence - (1.0 - 0.05 / 3.0)).abs() < 1e-12, "{confidence}");
    // Whoever asks for the two arms gets the same.
    let two = &lines(&lab, &["compare", "EXP-0001/A", "EXP-0001/C"], 0)[0];
    assert_eq!(two["verdicts"][0][1], against[0]["verdict"]);
    assert_eq!(two["verdicts"][1][1], against[1]["verdict"]);
    assert_eq!(lines(&lab, &["scoreboard"], 0)[0]["rows"][1]["answer"], "reject");
}

#[test]
fn a_run_with_another_version_is_left_out_and_said() {
    let (_folder, lab) = lab();
    experiment(&lab, "EXP-0001", TWO_ARMS);
    let mut runs = half("EXP-0001");
    runs[3].environment.claude.as_mut().unwrap().version = Some("2.1.400".into());
    write(&lab, &runs);
    let answer = &lines(&lab, &["experiment", "EXP-0001"], 0)[0];
    let row = answer["results"].as_array().unwrap().iter().find(|row| row["run_id"] == "EXP-0001-c-1").unwrap();
    assert_eq!(row["valid"], false);
    assert!(row["left_out"][0].as_str().unwrap().contains("claude.version is 2.1.400"), "{row}");
    assert_eq!(answer["arms"][1]["side"]["runs"], 7);

    // If that is what the experiment is about, it counts.
    let file = lab.experiments().join("EXP-0001.toml");
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::write(&file, format!("varies = [\"claude.version\"]\n{text}")).unwrap();
    assert_eq!(lines(&lab, &["experiment", "EXP-0001"], 0)[0]["arms"][1]["side"]["runs"], 8);
}

#[test]
fn another_metric_and_work_that_went_back_do_not_look_better_than_they_are() {
    let (_folder, lab) = lab();
    experiment(&lab, "EXP-0001", TWO_ARMS);
    let mut runs = half("EXP-0001");
    for run in &mut runs {
        run.first_delivery_ms = run.tvc_ms.map(|time| time / 2.0);
    }
    // It was wrong at once, and then went back and forth until its hour was over.
    let mut lost = failed(runs[0].clone(), Outcome::Rejected { failed: vec!["hidden tests".into()] });
    lost.run_id = "EXP-0001-a-back".into();
    lost.block = 8;
    lost.first_delivery_ms = Some(1_000.0);
    lost.metrics.insert("sent_back".into(), lab_core::Observed::Known(3.0));
    runs.push(lost);
    write(&lab, &runs);
    let answer = &lines(&lab, &["experiment", "EXP-0001"], 0)[0];
    let each_hour = answer["arms"][0]["goodput_per_h"]["estimated"]["value"].as_f64();
    let each_hour = each_hour.unwrap_or_else(|| panic!("{:#}", answer["arms"][0]["goodput_per_h"]));
    // Eight that took ten minutes each, and one that took its whole hour.
    assert!((each_hour - 8.0 / (8.0 / 6.0 + 1.0)).abs() < 1e-6, "{each_hour}");
    let notes = |answer: &serde_json::Value| answer["notes"].to_string();
    assert!(!notes(answer).contains("not the verdict"));
    let other = &lines(&lab, &["experiment", "EXP-0001", "--metric", "first_delivery_ms"], 0)[0];
    assert!(notes(other).contains("not the verdict of the experiment"), "{}", notes(other));
}

#[test]
fn an_offer_that_nobody_took_is_said() {
    let note = |uses: &[Option<f64>]| {
        let (_folder, lab) = lab();
        experiment(&lab, "EXP-0001", &TWO_ARMS.replace("name = \"C\"", "name = \"C\"\noffers = [\"cc-cache\"]"));
        let mut runs = half("EXP-0001");
        for (run, uses) in runs.iter_mut().filter(|run| run.arm == "C").zip(uses.iter().cycle()) {
            let uses = uses.map_or_else(|| lab_core::Observed::unknown("a terminal"), lab_core::Observed::Known);
            run.metrics.insert("offered_uses".into(), uses);
        }
        write(&lab, &runs);
        lines(&lab, &["experiment", "EXP-0001"], 0)[0]["notes"].to_string()
    };
    assert!(
        note(&[Some(0.0)]).contains("and none of the 8 runs where that is known used it"),
        "{}",
        note(&[Some(0.0)])
    );
    let some = note(&[Some(0.0), Some(3.0)]);
    assert!(some.contains("C used what it was offered (cc-cache) in 4 of 8 runs"), "{some}");
    assert!(note(&[None]).contains("nobody knows whether C used"), "{}", note(&[None]));
}

#[test]
fn how_often_each_rule_was_broken_counts_the_work_that_was_rejected_too() {
    use lab_core::Observed::{self, Known};
    use lab_core::run::RuleWas::{Broken, DoesNotApply, Kept};
    let (_folder, lab) = lab();
    experiment(&lab, "EXP-0001", TWO_ARMS);
    let was = [Known(Broken), Known(Kept), Known(DoesNotApply), Observed::unknown("its command cannot be started")];
    let mut runs: Vec<_> = (0..4).map(|n| run(&format!("r-{n}"), "EXP-0001", "A", n, 5.0)).collect();
    for (run, was) in runs.iter_mut().zip(was) {
        run.rules.insert("a test comes with it".into(), was);
    }
    runs[0] = failed(runs[0].clone(), Outcome::Rejected { failed: vec!["tests".into()] });
    // This one is of before there were rules.
    runs.push(run("r-old", "EXP-0001", "C", 0, 5.0));
    write(&lab, &runs);
    let report = &lines(&lab, &["experiment", "EXP-0001"], 0)[0];
    let rule = &report["arms"][0]["rules"]["a test comes with it"];
    assert_eq!(*rule, serde_json::json!({ "kept": 1, "broken": 1, "does_not_apply": 1, "unknown": 1 }));
    assert_eq!(report["arms"][1]["rules"], serde_json::json!({}));
    let text = said(&lab, &["experiment", "EXP-0001"], 0);
    assert!(text.contains("1 of 2, 1 without anything to keep, 1 unknown"), "{text}");
    let one = said(&lab, &["run", "r-3"], 0);
    assert!(one.contains("a test comes with it") && one.contains("its command cannot be started"), "{one}");
}

#[test]
fn what_was_written_before_measuring_decides_whatever_the_file_says_now() {
    let (_folder, lab) = lab();
    experiment(&lab, "EXP-0001", TWO_ARMS);
    let runs = half("EXP-0001");
    write(&lab, &runs);
    let file = lab.experiments().join("EXP-0001.toml");
    let then: lab_core::experiment::Experiment = lab_core::read_toml(&file).unwrap();
    // As `cc-bench` leaves it. The first run has lost it already, as after `prune`.
    for run in &runs[1..] {
        std::fs::write(lab.run(&run.run_id).join("experiment.json"), serde_json::to_vec(&then).unwrap()).unwrap();
    }
    let ask = |arguments: &[&str]| lines(&lab, arguments, 0).remove(0);
    let before = ask(&["experiment", "EXP-0001"]);
    assert_eq!(before["against"][0]["verdict"]["answer"], "adopt");
    assert!(!before["notes"].to_string().contains("changed"), "{}", before["notes"]);

    // Somebody has seen the numbers, and wants more than they have. It can be less too, and that is worse.
    let text = std::fs::read_to_string(&file).unwrap();
    let edited = text.replace("quality_margin = 0.5", "quality_margin = 0.5, min_improvement = 0.9");
    assert_ne!(edited, text);
    std::fs::write(&file, edited).unwrap();
    let after = ask(&["experiment", "EXP-0001"]);
    assert_eq!(after["against"], before["against"]);
    let notes = after["notes"].to_string();
    assert!(notes.contains("`decision.min_improvement` was 0.0 and is 0.9"), "{notes}");
    let two = ask(&["compare", "EXP-0001/A", "EXP-0001/C"]);
    assert_eq!(two["verdicts"][0][1], before["against"][0]["verdict"]);
    assert_eq!(two["notes"].as_array().unwrap().len(), 1);
    assert_eq!(ask(&["scoreboard"])["rows"][1]["answer"], "adopt");

    std::fs::remove_file(&file).unwrap();
    let gone = ask(&["experiment", "EXP-0001"]);
    assert_eq!(gone["against"], before["against"]);
    assert!(gone["notes"].to_string().contains("not in the folder of experiments any more"), "{}", gone["notes"]);

    // What nobody can read is said, and then there is only what the file says.
    std::fs::write(&file, text).unwrap();
    std::fs::write(lab.run(&runs[1].run_id).join("experiment.json"), "{").unwrap();
    let broken = ask(&["experiment", "EXP-0001"]);
    assert!(broken["notes"].to_string().contains("cannot be read"), "{}", broken["notes"]);
    assert_eq!(broken["against"], before["against"]);
}

#[test]
fn a_table_for_another_program_has_one_kind_of_numbers() {
    let (_folder, lab) = lab();
    experiment(&lab, "EXP-0001", TWO_ARMS);
    let mut runs = half("EXP-0001");
    let mut simulated = runs[0].clone();
    simulated.run_id = "simulated".into();
    simulated.dataset = Dataset::Simulated;
    runs.push(simulated);
    write(&lab, &runs);

    let table = said(&lab, &["table", "runs"], 0);
    assert!(table.starts_with("run_id,dataset,experiment,arm,task,"), "{table}");
    assert_eq!(table.lines().count(), 17);
    assert!(!table.contains("simulated"));
    assert_eq!(said(&lab, &["table", "runs", "--dataset", "simulated"], 0).lines().count(), 2);
    assert_eq!(said(&lab, &["table", "runs", "--experiment", "EXP-0002"], 0).lines().count(), 1);
    // With --json there is all of each run.
    let all = lines(&lab, &["table", "runs"], 0);
    let mut back: Vec<lab_core::run::RunRecord> =
        all.into_iter().map(|line| serde_json::from_value(line).unwrap()).collect();
    back.sort_by(|one, other| one.run_id.cmp(&other.run_id));
    runs.pop();
    runs.sort_by(|one, other| one.run_id.cmp(&other.run_id));
    assert_eq!(back, runs);
    assert!(said(&lab, &["table", "metrics"], 0).contains(",tvc_ms,known,"));
    assert_eq!(said(&lab, &["table", "experiments"], 0).lines().count(), 2);
    // An empty table would say that nothing happened, and what happened is that nobody wrote it.
    let nobody = ask(&lab, &["table", "events", "--run", "EXP-0001-a-0"]);
    assert_eq!((nobody.status.code(), nobody.stdout.len()), (Some(2), 0));
    assert!(String::from_utf8_lossy(&nobody.stderr).contains("nobody wrote any"));
    assert_eq!(ask(&lab, &["table", "events"]).status.code(), Some(2));
    let clock = ManualClock::new();
    let mut events = Writer::open(lab.run(&"EXP-0001-a-1".into()).join("events.jsonl")).unwrap();
    for body in [Body::PromptSent, Body::PromptSent] {
        clock.advance(Duration::from_millis(5));
        events.write(&Event::new(clock.now(), Source::Cli, body)).unwrap();
    }
    drop(events);
    assert_eq!(said(&lab, &["table", "events", "--run", "EXP-0001-a-1"], 0).lines().count(), 3);
}

#[test]
fn numbers_of_different_kinds_are_never_together() {
    let (_folder, lab) = lab();
    experiment(&lab, "EXP-0001", TWO_ARMS);
    let real = half("EXP-0001");
    let mut simulated = real.clone();
    for run in &mut simulated {
        run.run_id = format!("sim-{}", run.run_id).into();
        run.dataset = Dataset::Simulated;
        run.tvc_ms = Some(1.0);
    }
    write(&lab, &real);
    write(&lab, &simulated);
    said(&lab, &["demo"], 0);

    for command in [vec!["experiment", "EXP-0001"], vec!["scoreboard"]] {
        let answers = lines(&lab, &command, 0);
        let kinds: Vec<&str> = answers.iter().map(|one| one["dataset"].as_str().unwrap()).collect();
        assert!(kinds.starts_with(&["real", "simulated"]), "{kinds:?}");
        assert_eq!(answers[0]["warning"], serde_json::Value::Null);
        assert!(answers[1]["warning"].as_str().unwrap().starts_with("SIMULATED"));
        let text = answers[0].to_string();
        assert!(!text.contains("sim-") && !text.contains("demo-"));
    }
    let mixed = ask(&lab, &["compare", "EXP-0001-a-0", "sim-EXP-0001-a-0"]);
    assert_eq!(mixed.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&mixed.stderr).contains("never compared"));

    let metrics = said(&lab, &["metrics"], 0);
    assert!(metrics.contains("cc_lab_tasks_total{dataset=\"real\",outcome=\"accepted\"} 16"), "{metrics}");
    assert!(metrics.contains("arm=\"C\",bound=\"estimate\"} 2\n"), "{metrics}");
    assert!(!metrics.contains("simulated") && !metrics.contains("EXP-DEMO"));
}

#[test]
fn the_demo_says_that_it_is_invented_wherever_it_is() {
    let (_folder, lab) = lab();
    said(&lab, &["demo"], 0);
    for command in [
        &["scoreboard"][..],
        &["experiment", "EXP-DEMO"],
        &["run", "demo-breakdown"],
        &["compare", "EXP-DEMO/baseline", "EXP-DEMO/candidate", "--dataset", "demo"],
        &["compare", "demo-baseline-01", "demo-candidate-01"],
        &["regressions", "--dataset", "demo"],
    ] {
        for style in [None, Some("--markdown")] {
            let arguments: Vec<&str> = command.iter().copied().chain(style).collect();
            let text = said(&lab, &arguments, 0);
            assert!(text.contains("DEMO: these numbers are invented"), "{arguments:?}\n{text}");
            // Every table says it too, for whoever copies only one.
            let headings = text.lines().zip(text.lines().skip(1));
            let bare = headings.filter(|(name, below)| {
                let plain = below.len() > 2 && below.chars().all(|one| one == '-');
                (plain || name.starts_with("### ")) && !name.contains("DEMO, INVENTED")
            });
            assert_eq!(bare.map(|(name, _)| name).collect::<Vec<_>>(), Vec::<&str>::new(), "{arguments:?}");
        }
    }
    // The main agent called two tools, and one more for each agent that it launched.
    let many = lines(&lab, &["run", "demo-candidate-03"], 0);
    assert_eq!(many[0]["agents"]["rows"][0]["tool_calls"], json!({"known": 50.0}), "{}", many[0]["agents"]["rows"][0]);
    let run = said(&lab, &["run", "demo-breakdown"], 0);
    for time in ["71.2 s", "29.4 s", "18.2 s", "12.1 s", "6.4 s", "3.1 s", "1.9 s", "500.0 ms", "142.8 s"] {
        assert!(run.contains(time), "{time}\n{run}");
    }
    let answer = said(&lab, &["experiment", "EXP-DEMO"], 0);
    assert!(answer.contains("takes 12m 40s on average, against 33m 54s of the baseline"), "{answer}");
    let board = said(&lab, &["scoreboard"], 0);
    for part in ["31m 00s", "12m 40s", "2.45x", "9 of 10", "10 of 10", "48", "2,840/s"] {
        assert!(board.contains(part), "{part}\n{board}");
    }

    said(&lab, &["demo", "--remove"], 0);
    assert!(lab.run(&"demo-breakdown".into()).exists());
    said(&lab, &["demo", "--remove", "--yes"], 0);
    assert_eq!(std::fs::read_dir(lab.runs()).unwrap().count(), 0);
    assert_eq!(said(&lab, &["scoreboard"], 0), "");
}

#[test]
fn what_got_worse_is_told_apart_from_noise() {
    let (_folder, lab) = lab();
    experiment(&lab, "EXP-0001", TWO_ARMS);
    let near = [0.9, 1.1, 1.0, 0.95, 1.05, 0.98, 1.02, 1.0];
    let mut runs = Vec::new();
    for (n, near) in near.iter().chain(&near).enumerate() {
        let after = n >= 8;
        for (arm, slower) in [("A", 1.0), ("C", if after { 1.5 } else { 1.0 })] {
            let mut run = run(&format!("{arm}-{n:02}"), "EXP-0001", arm, n as u32, 100_000.0 * near * slower);
            if after {
                run.environment.claude.as_mut().unwrap().version = Some("2.1.360".into());
            }
            runs.push(run);
        }
    }
    // An arm that nobody measured with the new version.
    runs.extend((0..3).map(|n| run(&format!("old-{n}"), "EXP-0002", "A", n, 5.0)));
    write(&lab, &runs);

    let answer = &lines(&lab, &["regressions"], 1)[0];
    let change = |arm: &str| {
        let histories = answer["histories"].as_array().unwrap();
        let of = |one: &&serde_json::Value| one["experiment"] == "EXP-0001" && one["arm"] == arm;
        histories.iter().find(of).unwrap()["eras"][1]["change"].clone()
    };
    assert_eq!(change("A")["verdict"], "cannot_tell", "{:#}", change("A"));
    assert_eq!(change("C")["verdict"], "worse", "{:#}", change("C"));
    let versions = &change("C")["versions"][0];
    assert_eq!((versions["one"].as_str(), versions["other"].as_str()), (Some("2.1.358"), Some("2.1.360")));
    let stale = answer["stale"].as_array().unwrap();
    assert_eq!(stale.len(), 1, "{stale:?}");
    assert_eq!(stale[0]["experiment"], "EXP-0002");

    // Asked only about the system, nothing has changed, until somebody says that there is a new one.
    let quiet = &lines(&lab, &["regressions", "--by", "os"], 0)[0];
    assert_eq!((quiet["comparisons"].as_u64(), quiet["stale"].as_array().unwrap().len()), (Some(0), 0));
    let new = &lines(&lab, &["regressions", "--by", "os", "--now", "os=another"], 0)[0];
    assert_eq!(new["stale"].as_array().unwrap().len(), 3);
}

#[test]
fn a_factorial_finds_what_each_factor_does() {
    let (_folder, lab) = lab();
    let factors = r#"
        [[factor]]
        name = "shell"
        levels = [{ name = "zsh" }, { name = "bare" }]
        [[factor]]
        name = "cache"
        levels = [{ name = "none" }, { name = "shared" }]
    "#;
    experiment(&lab, "EXP-0003", factors);
    let mut runs = Vec::new();
    for block in 0..6 {
        // The shell takes a fifth off, the cache a half, and both together as much as each promises.
        for (arm, times) in [("zsh + none", 1.0), ("zsh + shared", 0.5), ("bare + none", 0.8), ("bare + shared", 0.4)] {
            let luck = 1.0 + 0.01 * f64::from(block);
            let name = format!("f-{block}-{}", arm.replace([' ', '+'], ""));
            runs.push(run(&name, "EXP-0003", arm, block, 100_000.0 * times * luck));
        }
    }
    // In a task that was kept apart it is the other way around. Nobody chooses with that one.
    for block in 0..6 {
        for (arm, times) in [("zsh + none", 1.0), ("zsh + shared", 3.0), ("bare + none", 0.5), ("bare + shared", 2.0)] {
            let name = format!("k-{block}-{}", arm.replace([' ', '+'], ""));
            let mut kept = run(&name, "EXP-0003", arm, block, 100_000.0 * times);
            kept.task = Some("EP-09".into());
            kept.split = Some(lab_core::task::Split::Reserved);
            runs.push(kept);
        }
    }
    for run in runs.iter_mut().filter(|run| run.split.is_none()) {
        run.split = Some(lab_core::task::Split::Development);
    }
    write(&lab, &runs);
    let answer = &lines(&lab, &["factorial", "EXP-0003"], 0)[0];
    let effect = |name: &str| {
        let effects = answer["effects"].as_array().unwrap();
        let found = effects.iter().find(|one| one["name"] == name).unwrap_or_else(|| panic!("{name}: {answer:#}"));
        (found["effect"]["ratio"]["estimate"].as_f64().unwrap(), found["better"].as_bool())
    };
    let (shell, better) = effect("shell = bare");
    assert!((shell - 0.8).abs() < 1e-9 && better == Some(true));
    assert!((effect("cache = shared").0 - 0.5).abs() < 1e-9);
    assert!((effect("shell = bare and cache = shared").0 - 1.0).abs() < 1e-9);
    let text = said(&lab, &["factorial", "EXP-0003"], 0);
    assert!(text.contains("the best combination that was measured is `bare + shared`"), "{text}");
    said(&lab, &["factorial", "EXP-DEMO"], 2);
}

#[test]
fn a_run_that_goes_on_can_be_looked_at() {
    let (_folder, lab) = lab();
    let folder = lab.run(&"r-live".into());
    std::fs::create_dir_all(&folder).unwrap();
    let mut out = Writer::open(folder.join("events.jsonl")).unwrap();
    let start = SystemClock.now();
    out.write(&Event::new(start, Source::Harness, Body::PromptSent)).unwrap();
    let asked = Event::new(start.plus(Duration::from_secs(1)), Source::Sim, Body::RequestStarted { model: None });
    out.write(&asked).unwrap();
    let answer = &lines(&lab, &["run", "r-live"], 0)[0];
    assert_eq!(answer["goes_on"], true);
    assert_eq!(answer["dataset"], "simulated");
    assert!(answer["notes"][0].as_str().unwrap().contains("nobody has accepted"));
    said(&lab, &["run", "r-dead"], 2);
}

/// What the report of a run that goes on says of its builds and of its commands, with these events after the prompt.
fn live(events: &[(u64, Source, Body)]) -> (serde_json::Value, String) {
    let (_folder, lab) = lab();
    let folder = lab.run(&"r-live".into());
    std::fs::create_dir_all(&folder).unwrap();
    let mut out = Writer::open(folder.join("events.jsonl")).unwrap();
    let start = SystemClock.now();
    out.write(&Event::new(start, Source::Harness, Body::PromptSent)).unwrap();
    for (ms, source, body) in events {
        out.write(&Event::new(start.plus(Duration::from_millis(*ms)), *source, body.clone())).unwrap();
    }
    (lines(&lab, &["run", "r-live"], 0).remove(0), said(&lab, &["run", "r-live"], 0))
}

/// A command as the telemetry tells of it, that lasted a second.
fn command(id: &str, class: Option<&str>) -> Body {
    let mut says = serde_json::json!({ "tool_name": "Bash", "tool_use_id": id });
    if let Some(class) = class {
        says["bash_command_class"] = class.into();
    }
    let serde_json::Value::Object(says) = says else { panic!("it is an object") };
    Body::Span(lab_core::event::Span {
        name: "claude_code.tool".into(),
        trace_id: "trace".into(),
        span_id: id.into(),
        parent_span_id: None,
        duration_ns: 1_000_000_000,
        failed: false,
        attributes: says.into_iter().collect(),
    })
}

#[test]
fn builds_are_counted_where_somebody_tells_of_them() {
    let why = |value: &serde_json::Value| value["unknown"].as_str().unwrap_or_else(|| panic!("{value}")).to_owned();
    let sum = |list: &serde_json::Value| list.as_array().unwrap().iter().map(|one| one.as_f64().unwrap()).sum::<f64>();

    // Two tests at once, that asked nobody for a turn.
    let two = [1000, 1500].map(|at| (at, Source::Otel, command(&format!("t-{at}"), Some("test"))));
    let builds = &live(&two).0["builds"];
    assert_eq!(builds["peak"]["estimated"]["value"], 2, "{builds}");
    assert!(sum(&builds["active"]["estimated"]["value"]) > 0.0, "{builds}");
    assert!(why(&builds["waiting"]).contains("when a run ends"), "{builds}");

    // A command of which nobody says what it is.
    let builds = &live(&[(1000, Source::Otel, command("t-1", None))]).0["builds"];
    assert!(why(&builds["active"]).contains("which commands are builds"), "{builds}");
    assert_eq!(why(&builds["active"]), why(&builds["peak"]));

    // No command at all, and somebody would have told.
    let started = (1000, Source::Otel, Body::RequestStarted { model: None });
    let builds = &live(&[started]).0["builds"];
    assert_eq!((&builds["peak"]["known"], sum(&builds["active"]["known"])), (&0.into(), 0.0), "{builds}");

    // One that had its turn. The command that asked for it is the same build, and not another one.
    let label = || "cargo test".to_owned();
    let mut turn = vec![(1000, Source::Otel, command("t-1", Some("test")))];
    turn.extend(
        [
            (1100, Body::BuildQueued { ticket: 1, label: label() }),
            (1500, Body::BuildStarted { ticket: 1, label: label(), cpus: 1, memory_bytes: 0 }),
            (1900, Body::BuildFinished { ticket: 1, label: label(), exit_code: Some(101) }),
        ]
        .map(|(ms, body)| (ms, Source::Resources, body)),
    );
    let (report, text) = live(&turn);
    let builds = &report["builds"];
    assert_eq!(builds["peak"]["known"], 1, "{builds}");
    assert!(sum(&builds["waiting"]["known"]) > 0.0, "{builds}");
    assert!((report["metrics"]["queue_ms"]["known"].as_f64().unwrap() - 400.0).abs() < 1e-6);
    let line = text.lines().find(|line| line.contains("cargo test") && line.contains("101"));
    assert!(text.contains("Commands that failed") && line.is_some_and(|line| line.contains("measured")), "{text}");
}

#[test]
fn a_command_that_failed_is_said_with_its_return_code() {
    let tool = || "Bash".to_owned();
    let events = [(1000, 3), (2000, 0)].into_iter().flat_map(|(at, code)| {
        let exit_code = (code != 0).then(|| Observed::estimated(code, "read from its words"));
        let ok = Some(code == 0);
        let ends = Body::ToolFinished { tool: tool(), ok, duration_ms: Some(10.0), output: None, exit_code };
        [
            (at, Source::Cli, Body::ToolStarted { tool: tool(), mcp_server: None, input: None }),
            (at + 10, Source::Cli, ends),
        ]
    });
    let (report, text) = live(&events.collect::<Vec<_>>());
    let pieces = report["view"]["lanes"][0]["pieces"].as_array().unwrap();
    let codes: Vec<_> = pieces.iter().filter(|one| one["kind"] == "tool").map(|one| &one["exit_code"]).collect();
    assert_eq!(codes[0]["estimated"]["value"], 3, "{pieces:?}");
    assert!(codes.len() == 2 && codes[1]["unknown"].is_string(), "{pieces:?}");
    let table: Vec<_> = text.lines().skip_while(|line| !line.contains("Commands that failed")).take(8).collect();
    assert_eq!(table.iter().filter(|line| line.contains("read from its words")).count(), 1, "{text}");
}

#[test]
fn each_program_has_its_processor_and_its_memory_and_the_largest_goes_first() {
    use lab_core::event::{ProcessSample, ProgramSample};
    let program = |name: Option<&str>, branch: Option<&str>, processes, cpu_ms, rss_bytes| ProgramSample {
        name: name.map(Into::into),
        own: branch.is_none(),
        branch: branch.map(Into::into),
        waited_by: name.is_none().then(|| "cargo".into()),
        processes,
        cpu_ms: Some(cpu_ms),
        rss_bytes,
    };
    let look = |processes, programs| {
        Body::ProcessSample(ProcessSample { label: "claude".into(), pid: 7, processes, programs, ..Default::default() })
    };
    let there = vec![
        program(Some("claude"), None, 1, 2000.0, Some(300 << 20)),
        program(Some("my-server"), Some("my-server"), 1, 100.0, Some(50 << 20)),
        program(Some("rustc"), Some("bash"), 4, 8000.0, Some(2 << 30)),
    ];
    let gone = vec![program(Some("rustc"), Some("bash"), 0, 9000.0, None), program(None, Some("bash"), 0, 500.0, None)];
    let (report, text) = live(&[(1000, Source::Host, look(6, there)), (2000, Source::Host, look(2, gone))]);
    let names: Vec<_> = report["programs"].as_array().unwrap().iter().map(|one| one["name"].as_str()).collect();
    assert_eq!(names, [Some("rustc"), Some("claude"), None, Some("my-server")]);
    let table: Vec<_> = text.lines().skip_while(|line| !line.contains("What each program used")).collect();
    let row = |name: &str| *table.iter().find(|line| line.contains(name)).unwrap_or_else(|| panic!("{name}: {text}"));
    for (name, says) in [
        ("rustc", ["compilers", "9 s", "2 GiB", "4"]),
        ("claude ", ["Claude Code", "2 s", "300 MiB", "1"]),
        ("my-server", ["server of MCP", "100 ms", "50 MiB", "1"]),
        ("cargo waited", ["others", "500 ms", "unknown", "unknown"]),
    ] {
        assert!(says.iter().all(|word| row(name).contains(word)), "{}", row(name));
    }
}

#[test]
fn each_agent_has_its_figures_and_the_longest_ones_go_first() {
    let (_folder, lab) = lab();
    let folder = lab.run(&"r-live".into());
    std::fs::create_dir_all(&folder).unwrap();
    let mut out = Writer::open(folder.join("events.jsonl")).unwrap();
    let start = SystemClock.now();
    let mut write = |ms: u64, agent: Option<usize>, body: Body| {
        let mut event = Event::new(start.plus(Duration::from_millis(ms)), Source::Hook, body);
        event.session_id = Some("the-session".into());
        event.agent_id = agent.map(|n| format!("agent-{n:03}-of-many").into());
        out.write(&event).unwrap();
    };
    write(0, None, Body::PromptSent);
    for n in 0..120 {
        write(10, Some(n), Body::AgentStarted { agent_type: Some("Explore".into()), background: None });
    }
    for n in 0..120 {
        let ends =
            Body::AgentFinished { agent_type: None, ok: Some(true), duration_ms: None, tool_uses: None, tokens: None };
        write(1000 + 10 * n as u64, Some(n), ends);
    }

    let agents = &lines(&lab, &["run", "r-live"], 0)[0]["agents"];
    let rows = agents["rows"].as_array().unwrap();
    assert_eq!((rows.len(), agents["left_out"].as_u64()), (100, Some(21)));
    assert_eq!((rows[0]["name"].as_str(), rows[0]["runs"].as_str()), (Some("main"), Some("process")));
    // As short as it can be told from the others, and with its whole name next to it.
    assert_eq!(rows[1]["name"], "Explore agent-119");
    assert_eq!(rows[1]["who"]["agent"], "agent-119-of-many");
    assert_eq!((rows[1]["parent"].as_str(), rows[1]["runs"].as_str()), (Some("main"), Some("native")));
    let life = |row: &serde_json::Value| row["life_ms"]["known"].as_f64().unwrap();
    assert!((life(&rows[1]) - 2180.0).abs() < 1e-6, "{}", rows[1]);
    assert!(rows[1..].windows(2).all(|two| life(&two[0]) >= life(&two[1])));

    let text = said(&lab, &["run", "r-live"], 0);
    assert!(text.contains("Explore agent-119"), "{text}");
    assert!(text.contains("101 agents that lived less are not shown"), "{text}");
}

#[test]
fn each_agent_has_its_calls_or_why_nobody_knows_them() {
    let (_folder, lab) = lab();
    let start = SystemClock.now();
    let write = |run: &str, events: Vec<(Source, Option<&str>, Option<&str>, Body)>| {
        let folder = lab.run(&run.into());
        std::fs::create_dir_all(&folder).unwrap();
        let mut out = Writer::open(folder.join("events.jsonl")).unwrap();
        out.write(&Event::new(start, Source::Harness, Body::PromptSent)).unwrap();
        for (n, (source, agent, call, body)) in events.into_iter().enumerate() {
            let mut event = Event::new(start.plus(Duration::from_millis(10 * (n as u64 + 1))), source, body);
            event.agent_id = agent.map(Into::into);
            event.tool_call_id = call.map(Into::into);
            out.write(&event).unwrap();
        }
    };
    let begins = |tool: &str| Body::ToolStarted { tool: tool.into(), mcp_server: None, input: None };
    let ends = |tool: &str| Body::ToolFinished {
        tool: tool.into(),
        ok: Some(true),
        duration_ms: None,
        output: None,
        exit_code: None,
    };
    let launched = || {
        vec![
            (Source::Cli, None, Some("t-1"), begins("Agent")),
            (Source::Hook, Some("one"), None, Body::AgentStarted { agent_type: None, background: None }),
            // Two saw this one.
            (Source::Cli, Some("one"), Some("t-2"), begins("Read")),
            (Source::Hook, Some("one"), Some("t-2"), begins("Read")),
            (Source::Hook, Some("one"), Some("t-2"), ends("Read")),
            (Source::Cli, Some("one"), Some("t-3"), begins("Bash")),
            (Source::Cli, Some("one"), Some("t-3"), ends("Bash")),
        ]
    };
    let calls = |run: &str| {
        let rows = lines(&lab, &["run", run], 0)[0]["agents"]["rows"].clone();
        rows.as_array().unwrap().iter().map(|row| row["tool_calls"].clone()).collect::<Vec<_>>()
    };
    write("r-seen", launched());
    assert_eq!(calls("r-seen"), [json!({"known": 1.0}), json!({"known": 2.0})]);
    let text = said(&lab, &["run", "r-seen"], 0);
    assert!(text.contains("tool calls"), "{text}");

    // The telemetry does not say whose this one was, so any of them can have one more.
    let mut more = launched();
    more.push((Source::Otel, None, Some("t-4"), ends("Bash")));
    write("r-unsaid", more);
    let method = "calls of the run of which nobody says whose they are: 1";
    let about = |value: f64| json!({"estimated": {"value": value, "method": method}});
    assert_eq!(calls("r-unsaid"), [about(1.0), about(2.0)]);

    // The provider sees no tools, and that is not a zero.
    write("r-silent", vec![(Source::Sim, None, None, Body::RequestStarted { model: None })]);
    assert_eq!(calls("r-silent"), [json!({"unknown": "no source tells of tools"})]);
}

#[test]
fn one_run_that_was_hot_or_short_of_memory_is_not_hidden_by_the_others() {
    let (_folder, lab) = lab();
    experiment(&lab, "EXP-0001", TWO_ARMS);
    let mut runs = half("EXP-0001");
    for one in runs.iter_mut().filter(|one| one.arm == "C") {
        let hot = one.block == 3;
        for (name, value) in [
            ("cpu_ratio", 0.5),
            ("memory_used_bytes", 8.0 * 1024.0 * 1024.0 * 1024.0),
            ("memory_pressure_worst", 0.0),
            ("memory_pressure_ratio", 0.0),
            ("thermal_worst", if hot { 2.0 } else { 0.0 }),
            ("thermal_ratio", if hot { 0.25 } else { 0.0 }),
            ("temperature_c", if hot { 101.0 } else { 60.0 }),
        ] {
            one.metrics.insert(name.into(), lab_core::Observed::Known(value));
        }
    }
    write(&lab, &runs);
    let answer = &lines(&lab, &["experiment", "EXP-0001"], 0)[0];
    let arms = answer["arms"].as_array().unwrap();
    let arm = |name: &str| arms.iter().find(|arm| arm["name"] == name).unwrap();
    assert_eq!(arm("C")["heat"], serde_json::json!({ "worst": 2.0, "over": 1, "runs": 8, "share": 0.25 }));
    assert_eq!(arm("C")["temperature_c"], 101.0);
    assert!(arm("A")["heat"].is_null() && arm("A")["temperature_c"].is_null());
    let text = said(&lab, &["experiment", "EXP-0001"], 0);
    assert!(text.contains("serious: over normal in 1 of 8, up to 25"), "{text}");
    assert!(text.contains("normal in all 8") && text.contains("101 °C"), "{text}");

    let board = lines(&lab, &["scoreboard"], 0);
    let rows = board[0]["rows"].as_array().unwrap();
    let row = |name: &str| rows.iter().find(|row| row["arm"] == name).unwrap();
    assert_eq!((row("C")["cpu_ratio"].as_f64(), row("A")["cpu_ratio"].as_f64()), (Some(0.5), None));
    let board = said(&lab, &["scoreboard"], 0);
    assert!(board.contains("processors") && board.contains("memory, the most"), "{board}");
}

#[test]
fn a_run_says_why_it_does_not_know() {
    let (_folder, lab) = lab();
    let mut late = run("r-1", "EXP-0009", "A", 0, 5.0);
    late.usage = lab_core::Observed::unknown("the stream broke");
    write(&lab, &[failed(late, Outcome::TimedOut)]);
    let text = said(&lab, &["run", "last"], 0);
    assert!(text.contains("the stream broke") && text.contains("the work was not accepted: timed out"), "{text}");
    assert!(text.contains("there is no timeline"), "{text}");
}

#[test]
fn nothing_is_deleted_or_put_away_until_somebody_says_yes() {
    let (_folder, lab) = lab();
    let mut old = run("r-old", "EXP-0001", "A", 0, 5.0);
    old.started.utc = "2020-01-01T00:00:00Z".parse().unwrap();
    let mut new = run("r-new", "EXP-0001", "A", 0, 5.0);
    new.started = SystemClock.now();
    write(&lab, &[old, new]);
    let event = Event::new(ManualClock::new().now(), Source::Harness, Body::PromptSent);
    for name in ["r-old", "r-new"] {
        Writer::open(lab.run(&name.into()).join("events.jsonl")).unwrap().write(&event).unwrap();
    }
    let events = |name: &str| lab.run(&name.into()).join("events.jsonl").exists();

    // Without anybody who could open it again, nothing is put away.
    said(&lab, &["archive"], 2);
    let key = "age1lvyvwawkr0mcnnnncaghunadrqkmuf9e6507x9y920xxpp866cnql7dp2z";
    std::fs::write(lab.root().join("lab.toml"), format!("encrypt_to = [\"{key}\"]\n")).unwrap();
    let plan = &lines(&lab, &["archive", "r-new"], 0)[0];
    assert_eq!(plan["goes"], serde_json::json!(["r-new"]));
    assert!(events("r-new"));
    said(&lab, &["archive", "r-new", "--yes"], 0);
    assert!(!events("r-new") && lab.run(&"r-new".into()).join("events.jsonl.age").exists());

    let plan = &lines(&lab, &["prune"], 0)[0];
    assert_eq!((plan["goes"].as_array().unwrap().len(), &plan["deleted"]), (1, &serde_json::Value::Null));
    assert!(events("r-old"));
    said(&lab, &["prune", "--yes"], 0);
    assert!(!lab.run(&"r-old".into()).exists() && lab.run(&"r-new".into()).exists());

    // A log has an end too, and before that it can be put away. Not while somebody runs an experiment.
    let log = lab.data().join("logs/a.log");
    std::fs::create_dir_all(log.parent().unwrap()).unwrap();
    std::fs::write(&log, "all of it").unwrap();
    let holds = lab.alone().unwrap();
    assert!(said(&lab, &["archive", "--yes"], 0).contains("Somebody runs an experiment") && log.exists());
    drop(holds);
    assert_eq!(lines(&lab, &["archive"], 0)[0]["rest"]["goes"][0]["path"], "data/logs/a.log");
    said(&lab, &["archive", "--yes"], 0);
    assert!(!log.exists() && lab.data().join("logs/a.log.age").exists());
    std::fs::write(&log, "more").unwrap();
    assert_eq!(lines(&lab, &["prune"], 0)[0]["rest"]["goes"], serde_json::json!([]));
    std::fs::write(lab.root().join("lab.toml"), "keep = { raw_days = 0 }\n").unwrap();
    assert!(said(&lab, &["prune"], 0).contains("data/logs/a.log") && log.exists());
    assert!(said(&lab, &["prune", "--yes"], 0).contains("data/logs/a.log") && !log.exists());
    assert!(lab.data().join("logs/a.log.age").exists());
}

#[test]
fn a_damaged_record_is_said_and_the_rest_goes_on() {
    let (_folder, lab) = lab();
    write(&lab, &half("EXP-0001"));
    let broken = lab.run(&"r-broken".into());
    std::fs::create_dir_all(&broken).unwrap();
    std::fs::write(broken.join("run.json"), "{\"v\": 1").unwrap();
    assert!(said(&lab, &["import"], 1).contains("r-broken"));
    let output = ask(&lab, &["scoreboard"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(String::from_utf8_lossy(&output.stderr).contains("r-broken"));
    // The lab does not have the experiment, so nobody can say who won.
    let answer = &lines(&lab, &["experiment", "EXP-0001"], 0)[0];
    assert_eq!(answer["against"].as_array().unwrap().len(), 0);
    assert_eq!(answer["arms"].as_array().unwrap().len(), 2);
    said(&lab, &["experiment", "EXP-0404"], 2);
}

/// A run whose time went to these phases, in seconds.
fn spent(name: &str, task: &str, phases: &[(&str, f64)]) -> lab_core::run::RunRecord {
    let total: f64 = phases.iter().map(|(_, seconds)| seconds * 1000.0).sum();
    let mut run = run(name, "EXP-0001", "A", 0, total);
    run.task = Some(task.into());
    for (phase, seconds) in phases {
        run.metrics.insert(format!("phase_{phase}_ms"), lab_core::Observed::Known(seconds * 1000.0));
    }
    run
}

#[test]
fn each_part_of_a_task_has_a_limit() {
    let (_folder, lab) = lab();
    experiment(&lab, "EXP-0001", TWO_ARMS);
    // In one task what is local is 10% and in the other one 30%, however long each one takes.
    write(
        &lab,
        &[
            spent("r-1", "EP-01", &[("generation", 80.0), ("waiting", 10.0), ("build", 10.0)]),
            spent("r-2", "EP-02", &[("generation", 6.0), ("waiting", 1.0), ("build", 3.0)]),
        ],
    );
    let found = &lines(&lab, &["limits", "EXP-0001", "--faster", "build=10"], 0)[0];
    let build = found["parts"].as_array().unwrap().iter().find(|part| part["phase"] == "phase_build_ms").unwrap();
    let near = |value: &serde_json::Value, wanted: f64| {
        let value = value.as_f64().unwrap();
        assert!((value - wanted).abs() < 1e-9, "{value} and not {wanted}");
    };
    near(&build["share"], 0.2);
    near(&build["between"][1], 0.3);
    // The example of a part of 20% that goes 10 times faster.
    near(&build["ten_times"], 1.0 / 0.82);
    near(&build["limit"], 1.25);
    near(&found["asked"]["speedup"]["whole"], 1.0 / 0.82);
    near(&found["inference"], 0.8);
    near(&found["without_the_rest"], 1.25);
    let text = said(&lab, &["limits", "r-1", "--redundant", "0.5"], 0);
    assert!(text.contains("no measurement") && text.contains("2.22x"), "{text}");
    said(&lab, &["limits", "r-1", "--faster", "magic=2"], 2);
    said(&lab, &["limits", "r-1", "--faster", "build=0"], 2);
    said(&lab, &["limits", "EXP-0001/C"], 2);
}

#[test]
fn an_account_has_room_for_so_many_agents() {
    let (_folder, lab) = lab();
    let call =
        ["--uncached", "2000", "--output", "500", "--between-ms", "4000", "--first-ms", "1000", "--decode-tps", "100"];
    let ask: Vec<&str> = ["capacity", "--agents", "1,64", "--otpm", "80000"].into_iter().chain(call).collect();
    let found = &lines(&lab, &ask, 0)[0];
    let levels = found["levels"].as_array().unwrap();
    assert_eq!((levels[0][1]["binds"].as_str(), levels[1][1]["binds"].as_str()), (Some("agents"), Some("otpm")));
    said(&lab, &["capacity"], 2);
}

#[test]
fn more_at_once_is_only_better_while_more_gets_done() {
    let (_folder, lab) = lab();
    experiment(&lab, "EXP-0001", TWO_ARMS);
    let mut runs = Vec::new();
    // Alone each one takes ten minutes. Four at once take twenty, and one of them fails over a limit.
    for (copies, minutes) in [(1, 10.0), (4, 20.0)] {
        for n in 0..copies {
            let mut one = run(&format!("r-{copies}-{n}"), "EXP-0001", "A", n, minutes * 60_000.0);
            one.copies = copies;
            one.metrics.insert("throttled".into(), lab_core::Observed::Known(f64::from(copies - 1)));
            runs.push(one);
        }
    }
    // Nobody tried eight in two blocks, for the same reason.
    for block in 0..2 {
        let mut one = run(&format!("r-8-{block}"), "EXP-0001", "A", block, 1.0);
        (one.copies, one.outcome, one.tvc_ms) = (8, Outcome::Stopped { why: "that is enough".into() }, None);
        one.metrics.insert("climb_ended_at_copies".into(), lab_core::Observed::Known(4.0));
        runs.push(one);
    }
    write(&lab, &runs);
    let found = &lines(&lab, &["experiment", "EXP-0001"], 0)[0];
    let levels = found["at_once"].as_array().unwrap();
    let goodput = |n: usize| levels[n]["goodput_per_h"]["estimated"]["value"].as_f64().unwrap();
    let ends = found["ends"].as_array().unwrap();
    assert_eq!((ends.len(), &ends[0]["copies"], &ends[0]["blocks"]), (1, &4.into(), &2.into()), "{ends:?}");
    assert_eq!((levels.len(), levels[1]["copies"].as_u64(), levels[1]["runs"].as_u64()), (2, Some(4), Some(4)));
    assert!((goodput(0) - 6.0).abs() < 1e-9 && (goodput(1) - 12.0).abs() < 1e-9, "{levels:?}");
    assert_eq!(levels[1]["others"]["throttled"], 3.0);
    let text = said(&lab, &["experiment", "EXP-0001"], 0);
    assert!(text.contains("By how many ran at once") && text.contains("that is enough"), "{text}");
    // With one number of them there is nothing to say.
    write(&lab, &half("EXP-0002"));
    experiment(&lab, "EXP-0002", TWO_ARMS);
    assert!(lines(&lab, &["experiment", "EXP-0002"], 0)[0]["at_once"].as_array().unwrap().is_empty());
}

#[test]
fn who_can_take_more_does_not_lose_for_it() {
    let (_folder, lab) = lab();
    experiment(&lab, "EXP-0001", TWO_ARMS);
    let mut runs = Vec::new();
    for block in 0..8 {
        // In the last two blocks A could not go on after one alone. C did, and all of it went wrong.
        let bad = block >= 6;
        for (arm, copies) in [("A", 1), ("C", 1), ("A", 2), ("C", 2), ("C", 4)] {
            for n in 0..copies {
                let mut one = run(&format!("r-{arm}-{block}-{copies}-{n}"), "EXP-0001", arm, block, 600_000.0);
                (one.copies, one.repetition) = (copies, n);
                if copies == 2 && bad {
                    (one.outcome, one.tvc_ms) = (Outcome::Rejected { failed: vec!["tests".into()] }, None);
                }
                let over = arm == "A" && copies == 2 && bad;
                if over {
                    one.outcome = Outcome::Stopped { why: "that is enough".into() };
                    one.metrics.insert("climb_ended_at_copies".into(), lab_core::Observed::Known(1.0));
                }
                if n == 0 || !over {
                    runs.push(one);
                }
            }
        }
        if !bad {
            let mut one = run(&format!("r-A-{block}-4"), "EXP-0001", "A", block, 1.0);
            (one.copies, one.outcome, one.tvc_ms) = (4, Outcome::Stopped { why: "that is enough".into() }, None);
            one.metrics.insert("climb_ended_at_copies".into(), lab_core::Observed::Known(2.0));
            runs.push(one);
        }
    }
    write(&lab, &runs);
    let found = &lines(&lab, &["experiment", "EXP-0001"], 0)[0];
    let verdict = &found["against"][0]["verdict"];
    let compared = &verdict["comparison"];
    // Eight alone, and two at once in six blocks: the same of both, and nothing with four at once.
    assert_eq!((&compared["baseline"]["runs"], &compared["candidate"]["runs"]), (&20.into(), &20.into()), "{verdict}");
    assert_eq!((&compared["candidate"]["accepted"], compared["alone"].as_array().unwrap().len()), (&20.into(), 0));
    let text = said(&lab, &["experiment", "EXP-0001"], 0);
    // Two at once in two blocks, and four at once in all eight.
    assert!(
        text.contains("nothing is compared of 36 runs") && text.contains("not all arms went equally far"),
        "{text}"
    );
}

#[test]
fn a_level_says_what_all_of_them_wrote_together_and_its_slowest_requests() {
    let (_folder, lab) = lab();
    experiment(&lab, "EXP-0001", TWO_ARMS);
    for (copies, order, requests) in [(1_u32, 0_u32, 6_u64), (2, 1, 15)] {
        for copy in 0..copies {
            // Two at once that begin a minute after each other, and take ten.
            let name = format!("r-{copies}-{copy}");
            let mut one = run(&name, "EXP-0001", "A", 0, 600_000.0);
            (one.copies, one.order, one.repetition) = (copies, order, copy);
            one.started = one.started.plus(Duration::from_secs(u64::from(copy) * 60));
            write(&lab, &[one]);
            let mut out = Writer::open(lab.run(&name.as_str().into()).join("events.jsonl")).unwrap();
            let clock = ManualClock::new();
            for n in 0..requests {
                let mut say = |body: Body| {
                    let mut event = Event::new(clock.now(), Source::Otel, body);
                    event.run_id = Some(name.as_str().into());
                    event.request_id = Some(format!("{name}-{n}").as_str().into());
                    out.write(&event).unwrap();
                };
                say(Body::RequestStarted { model: None });
                clock.advance(Duration::from_millis(100 * u64::from(copies)));
                say(Body::RequestFirstEvent);
                clock.advance(Duration::from_millis(900));
                let first = 100.0 * f64::from(copies);
                say(Body::RequestFinished(RequestFinished { ttft_ms: Some(first), ..Default::default() }));
                clock.advance(Duration::from_secs(1));
            }
        }
    }
    let found = &lines(&lab, &["experiment", "EXP-0001"], 0)[0];
    let levels = found["at_once"].as_array().unwrap();
    // A thousand tokens each: one in 600 s, and two in 660.
    let together = |n: usize| levels[n]["tps_together"]["known"].as_f64().unwrap_or_else(|| panic!("{levels:#?}"));
    assert!((together(0) - 1000.0 / 600.0).abs() < 1e-9 && (together(1) - 2000.0 / 660.0).abs() < 1e-9);
    assert_eq!(
        (levels[0]["request_ms"]["samples"].as_u64(), levels[1]["ttft_ms"]["samples"].as_u64()),
        (Some(6), Some(30))
    );
    assert!(levels[0]["request_ms"]["p95"]["unknown"].as_str().unwrap().contains("20 samples"), "{levels:#?}");
    let slowest = |what: &str| levels[1][what]["p95"]["known"].as_f64().unwrap_or_else(|| panic!("{levels:#?}"));
    assert!((slowest("request_ms") - 1100.0).abs() < 1e-6 && (slowest("ttft_ms") - 200.0).abs() < 1e-6);
    let text = said(&lab, &["experiment", "EXP-0001"], 0);
    assert!(text.contains("tokens/s, all together") && text.contains("6 of 20 requests"), "{text}");
}

#[test]
fn arms_that_did_not_launch_as_many_agents_say_so_beside_the_verdict() {
    let (_folder, lab) = lab();
    experiment(&lab, "EXP-0001", TWO_ARMS);
    let mut runs = half("EXP-0001");
    let before = {
        write(&lab, &runs);
        lines(&lab, &["experiment", "EXP-0001"], 0).remove(0)
    };
    assert!(before["against"][0]["verdict"]["plans"].is_null(), "no run says anything of agents");
    for one in &mut runs {
        let agents = if one.arm == "A" { 2.0 } else { 6.0 };
        one.metrics.insert("agents".into(), lab_core::Observed::Known(agents));
    }
    write(&lab, &runs);
    let verdict = &lines(&lab, &["experiment", "EXP-0001"], 0)[0]["against"][0]["verdict"];
    assert_eq!(verdict["answer"], before["against"][0]["verdict"]["answer"], "it decides nothing");
    assert_eq!(verdict["plans"]["differ"], true, "{verdict:#}");
    let text = said(&lab, &["experiment", "EXP-0001"], 0);
    assert!(
        text.contains("the plans were not the same: `agents` 2 ") && text.contains("There are not enough"),
        "{text}"
    );
}

#[test]
fn what_killed_runs_left_goes_when_somebody_says_yes() {
    let (_folder, lab) = lab();
    let outside = tempfile::tempdir().unwrap();
    let made = |name: &str| {
        let path = outside.path().join(name);
        std::fs::create_dir_all(path.join("work")).unwrap();
        path
    };
    let (left, needed, theirs) = (made("cc-bench-0123456789"), made("cc-bench-abcdefghij"), made("precious"));
    let mut list = Writer::open(lab.scratches()).unwrap();
    [&left, &needed, &theirs].into_iter().for_each(|path| list.write(path).unwrap());
    let put = |run: &str, name: &str, text: &str| {
        let folder = lab.run(&run.into());
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(name), text).unwrap();
        folder.join(name)
    };
    let stream = "claude.stream.jsonl";
    // One that was killed, a session that goes on another day, one that somebody wants to look at, one of another
    // program, and one that had its record and not the time to send its files away.
    put("r-dead", "experiment.json", "{}");
    put("r-long", "experiment.json", "{}");
    put("r-long", "long.json", &serde_json::json!({ "place": needed }).to_string());
    put("r-kept", "experiment.json", "{}");
    put("r-kept", "stays.txt", "somebody asked");
    let mut ended = run("r-ended", "EXP-0001", "A", 0, 5.0);
    ended.started = SystemClock.now();
    ended.gone.insert(stream.into(), 4);
    write(&lab, &[ended]);
    let there = ["r-dead", "r-long", "r-kept", "r-other", "r-ended"].map(|run| put(run, stream, "said"));
    let exist = || there.each_ref().map(|path| path.exists());

    let before = &lines(&lab, &["prune"], 0)[0]["conversation"];
    assert_eq!(before["left"]["runs"].as_object().unwrap().len(), 3, "{before:#}");
    assert_eq!(before["left"]["scratches"], serde_json::json!([left]));
    assert!(exist().iter().all(|there| *there) && left.exists());
    // Whoever runs something needs its files.
    let holds = lab.alone().unwrap().unwrap();
    assert!(said(&lab, &["prune", "--yes"], 0).contains("Somebody runs an experiment"));
    assert!(exist().iter().all(|there| *there) && left.exists());
    drop(holds);
    assert!(said(&lab, &["prune", "--yes"], 0).contains("were deleted"));
    assert_eq!(exist(), [false, false, true, true, false]);
    assert_eq!((left.exists(), needed.exists(), theirs.exists()), (false, true, true));
    assert_eq!(lines(&lab, &["prune"], 0)[0]["conversation"]["left"]["runs"], serde_json::json!({}));
}

#[test]
fn who_ran_in_an_incident_is_said_and_stays() {
    let (_folder, lab) = lab();
    experiment(&lab, "EXP-0001", TWO_ARMS);
    let mut runs = half("EXP-0001");
    // Nobody knows how long this one took. It had one hour.
    let lost = run("EXP-0001-a-late", "EXP-0001", "A", 8, 1.0);
    runs.push(failed(lost, Outcome::Failed { why: "it broke".into() }));
    write(&lab, &runs);
    let quiet = lines(&lab, &["experiment", "EXP-0001"], 0).remove(0);
    assert_eq!(quiet["incidents"], serde_json::json!([]));

    // Blocks begin one hour after another: in this one is the second block, and perhaps the last run.
    let at = |hours: u64, minutes: u64| runs[0].started.plus(Duration::from_secs(hours * 3600 + minutes * 60)).utc;
    let one = |from, to, what: &str| format!("[[incident]]\nfrom = \"{from}\"\nto = \"{to}\"\nwhat = \"{what}\"\n");
    let text =
        one(at(1, 1), at(1, 2), "overloaded") + &one(at(8, 30), at(8, 40), "slow") + &one(at(20, 0), at(21, 0), "far");
    std::fs::write(lab.incidents(), text).unwrap();
    let answer = lines(&lab, &["experiment", "EXP-0001"], 0).remove(0);
    let found = answer["incidents"].as_array().unwrap();
    let short: Vec<_> = found
        .iter()
        .map(|one| (one["arm"].as_str().unwrap(), &one["runs"], &one["perhaps"], one["of"].as_u64().unwrap()))
        .collect();
    let (none, json) = (serde_json::json!([]), |name: &str| serde_json::json!([name]));
    assert_eq!(
        short,
        [
            ("A", &json("EXP-0001-a-1"), &none, 9),
            ("C", &json("EXP-0001-c-1"), &none, 8),
            ("A", &none, &json("EXP-0001-a-late"), 9),
        ]
    );
    // Every number is as it was.
    assert_eq!((&answer["arms"], &answer["against"]), (&quiet["arms"], &quiet["against"]));
    let text = said(&lab, &["experiment", "EXP-0001"], 0);
    assert!(text.contains("3 of 17 runs ran, or could have") && text.contains("2 of A, 1 of C"), "{text}");
    assert!(text.contains("service: overloaded"), "{text}");
    assert!(said(&lab, &["run", "EXP-0001-a-1"], 0).contains("it was in an incident of the service"));
    assert!(said(&lab, &["run", "EXP-0001-a-late"], 0).contains("could have been in an incident"));
    assert!(!said(&lab, &["run", "EXP-0001-a-0"], 0).contains("incident"));

    std::fs::write(lab.incidents(), "[[incident]]\n").unwrap();
    assert!(said(&lab, &["experiment", "EXP-0001"], 0).contains("nobody knows whether these ran in an incident"));
}
