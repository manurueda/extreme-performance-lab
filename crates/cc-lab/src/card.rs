//! One experiment, whole, as a page for people: what it wanted to know, how it was done, what came out and what a
//! person decided.

use crate::change::{ChangeSet, show};
use crate::evidence::{Now, now};
use crate::ledger::{Comparison, Entry, Evidence, Life, Step};
use crate::register::Registered;
use crate::{adopt, change};
use anyhow::Result;
use lab_core::experiment::{Arm, Workload};
use lab_core::folder::Folder;
use lab_core::lab::Lab;
use lab_core::private::scrub;
use lab_core::task::Split;
use lab_stats::Interval;
use lab_stats::decide::Holds;
use std::fmt::Write;
use std::path::Path;

/// Something in a cell of a table, or in a line.
fn cell(text: &str) -> String {
    text.replace(['\n', '\r'], " ").replace('|', "\\|")
}

fn block(kind: &str, text: &str) -> String {
    // As long as it has to be for the text not to end it.
    let longest = text.split(|one| one != '`').map(str::len).max().unwrap_or(0);
    let fence = "`".repeat(longest.max(2) + 1);
    format!("{fence}{kind}\n{}\n{fence}\n", text.trim_end())
}

fn when(entry: &Entry) -> String {
    entry.at.strftime("%Y-%m-%d %H:%M UTC").to_string()
}

fn half(split: Option<Split>) -> &'static str {
    match split {
        None => "the program",
        Some(Split::Development) => "development tasks",
        Some(Split::Reserved) => "reserved tasks",
    }
}

fn between(interval: Option<&Interval>) -> String {
    interval.map_or_else(
        || "unknown".to_owned(),
        |one| {
            let percent = |share: f64| format!("{:.1}%", share * 100.0);
            let (low, high) = (percent(one.low), percent(one.high));
            format!("{} ({low} to {high}, at {})", percent(one.estimate), percent(one.confidence))
        },
    )
}

/// Writes the page. With a target, the changes are shown against what is there now.
pub fn card(lab: &Lab, one: &Registered, life: &Life, target: Option<&Path>) -> Result<String> {
    let experiment = &one.experiment;
    let mut page = String::new();
    let out = &mut page;
    let level = serde_json::to_value(experiment.impact)?;
    writeln!(out, "# {}: {}\n", experiment.id, cell(&experiment.title))?;
    writeln!(out, "| | |\n|---|---|")?;
    writeln!(out, "| State | {} |", life.stand())?;
    writeln!(out, "| Line | {} |", crate::status::word(experiment.line))?;
    writeln!(out, "| Possible effect on TVC | {} |", level.as_str().unwrap_or_default())?;
    writeln!(out, "| Owner | {} |\n", cell(&experiment.owner))?;
    for problem in &life.problems {
        writeln!(out, "> **The register is broken:** {}\n", cell(problem))?;
    }
    let edited = life.edited(&one.fixed);
    if !edited.is_empty() {
        writeln!(
            out,
            "> **It changed after it was proposed:** `{}`. What is below was measured before that.\n",
            edited.join("`, `")
        )?;
    }
    writeln!(out, "## Hypothesis\n\n{}\n", experiment.hypothesis.trim())?;

    writeln!(out, "## Baseline and variants\n")?;
    let common = match &experiment.workload {
        Workload::Claude { claude, .. } | Workload::Long { claude, .. } => Some(claude),
        _ => None,
    };
    for arm in lab_stats::design::arms(experiment).map(|all| all.into_iter().map(|one| one.arm)).into_iter().flatten() {
        let role = serde_json::to_value(arm.role)?;
        writeln!(out, "**{}** ({})\n", cell(&arm.name), role.as_str().unwrap_or_default())?;
        let whole = Arm { claude: common.map_or_else(|| arm.claude.clone(), |common| common.with(&arm.claude)), ..arm };
        out.push_str(&block("json", &setup(&whole)?));
        out.push('\n');
    }

    writeln!(out, "## Procedure\n")?;
    let procedure = serde_json::json!({
        "workload": experiment.workload,
        "metrics": experiment.metrics,
        "decision": experiment.decision,
        "schedule": experiment.schedule,
        "varies": experiment.varies,
    });
    writeln!(out, "Fixed before the first run, except how many blocks.\n")?;
    out.push_str(&block("json", &scrub(&serde_json::to_string_pretty(&without_nothing(procedure))?)));
    out.push('\n');

    results(out, life)?;
    uncertainty(out, experiment, life)?;

    writeln!(out, "## Risks\n")?;
    if experiment.risks.is_empty() {
        writeln!(out, "Nobody has said any.")?;
    }
    for risk in &experiment.risks {
        writeln!(out, "- {}", cell(risk))?;
    }
    out.push('\n');

    changes(out, lab, one, target)?;
    writeln!(out, "## Rollback\n\n{}\n", experiment.rollback.trim())?;
    if change::find(lab, &experiment.id).is_ok_and(|set| set.is_some()) {
        out.push_str(&block("sh", &format!("cc-lab rollback {} --why \"…\"", experiment.id)));
        out.push('\n');
    }
    decision(out, life)?;
    raw(out, lab, life)?;
    Ok(page)
}

fn setup(arm: &Arm) -> Result<String> {
    let mut value = serde_json::json!({ "vars": arm.vars, "env": arm.env, "claude": arm.claude, "cuts": arm.cuts, "offers": arm.offers });
    for value in value["env"].as_object_mut().into_iter().flat_map(|env| env.iter_mut()) {
        if lab_core::private::names_a_secret(value.0) {
            *value.1 = "<hidden>".into();
        }
    }
    Ok(scrub(&serde_json::to_string_pretty(&without_nothing(value))?))
}

/// The same without what nobody said.
fn without_nothing(value: serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    let nothing = |value: &Value| match value {
        Value::Null => true,
        Value::Object(fields) => fields.is_empty(),
        Value::Array(all) => all.is_empty(),
        _ => false,
    };
    match value {
        Value::Object(fields) => {
            let kept = fields.into_iter().map(|(name, value)| (name, without_nothing(value)));
            Value::Object(kept.filter(|(_, value)| !nothing(value)).collect())
        }
        other => other,
    }
}

fn comparisons(life: &Life) -> impl Iterator<Item = (&Entry, &Comparison)> {
    life.entries.iter().filter_map(|entry| match &entry.step {
        Step::Measured(found) | Step::Reproduced(found) => Some((entry, found)),
        _ => None,
    })
}

fn results(out: &mut String, life: &Life) -> Result<()> {
    writeln!(out, "## Results\n")?;
    if comparisons(life).next().is_none() {
        writeln!(out, "Nobody has measured it.\n")?;
        return Ok(());
    }
    writeln!(
        out,
        "| | Numbers | Over | Answer | Improvement | Difference in accepted work | Accepted: baseline | Accepted: candidate |"
    )?;
    writeln!(out, "|---|---|---|---|---|---|---|---|")?;
    for (entry, comparison) in comparisons(life) {
        for found in &comparison.found {
            writeln!(
                out,
                "| {} by {}, {} | {} | {} | **{}** | {} | {} | {} of {} | {} of {} |",
                entry.step.word(),
                cell(&entry.by),
                when(entry),
                comparison.evidence.dataset,
                half(found.split),
                found.answer,
                between(found.improvement.as_ref()),
                between(found.quality.as_ref()),
                found.baseline.0,
                found.baseline.1,
                found.candidate.0,
                found.candidate.1,
            )?;
        }
    }
    out.push('\n');
    if let Some((_, last)) = comparisons(life).last() {
        writeln!(out, "What was asked, and whether it holds in the last one:\n")?;
        for found in &last.found {
            for reason in &found.reasons {
                let holds = match reason.holds {
                    Holds::Yes => "yes",
                    Holds::No => "**no**",
                    Holds::Unsure => "not sure",
                };
                writeln!(out, "- {holds} ({}): {}", half(found.split), cell(&reason.why))?;
            }
        }
        out.push('\n');
    }
    Ok(())
}

fn uncertainty(out: &mut String, experiment: &lab_core::experiment::Experiment, life: &Life) -> Result<()> {
    writeln!(out, "## Uncertainty\n")?;
    let mut said = Vec::new();
    let mut say = |text: String| {
        if !said.contains(&text) {
            said.push(text);
        }
    };
    let times = life.entries.iter().filter(|entry| matches!(entry.step, Step::Measured(_))).count();
    if times > 1 {
        say(format!("it was compared {times} times, and whoever looks many times finds something by chance"));
    }
    for (entry, comparison) in comparisons(life) {
        for note in comparison.evidence.notes.iter().chain(comparison.found.iter().flat_map(|found| &found.notes)) {
            say(format!("{}: {note}", entry.step.word()));
        }
        let evidence = &comparison.evidence;
        let failed = evidence.runs.iter().filter(|run| run.counts && run.outcome != "accepted").count();
        let out_of_it = evidence.runs.iter().filter(|run| !run.counts).count();
        say(format!(
            "{}: {} blocks and {} runs, of which {failed} failed and {out_of_it} do not count",
            entry.step.word(),
            evidence.blocks,
            evidence.runs.len()
        ));
    }
    if experiment.workload.claude().is_some() {
        say("the provider is not in our hands: its load changes, and comparing in blocks only makes that smaller"
            .into());
    } else {
        say("it is a program and not a whole task: how much of it reaches TVC is another question".into());
    }
    for line in said {
        writeln!(out, "- {}", cell(&line))?;
    }
    out.push('\n');
    Ok(())
}

fn changes(out: &mut String, lab: &Lab, one: &Registered, target: Option<&Path>) -> Result<()> {
    writeln!(out, "## Diff\n")?;
    let id = &one.experiment.id;
    let set = match change::find(lab, id) {
        Ok(Some(set)) => set,
        Ok(None) => {
            writeln!(out, "It has no change set.\n")?;
            return Ok(());
        }
        Err(problem) => {
            writeln!(out, "Its change set cannot be used: {}\n", cell(&scrub(&format!("{problem:#}"))))?;
            return Ok(());
        }
    };
    writeln!(out, "Change set `{}`. Secrets are hidden.\n", set.sha256)?;
    let swaps = match target {
        Some(target) => Some(set.against(&Folder::open(target)?)?),
        None => adopt::as_it_was(lab, &set, id)?,
    };
    match swaps {
        Some(swaps) => out.push_str(&block("diff", &show(&swaps))),
        None => files(out, &set)?,
    }
    out.push('\n');
    Ok(())
}

fn files(out: &mut String, set: &ChangeSet) -> Result<()> {
    writeln!(out, "| File | SHA-256 before | SHA-256 after |\n|---|---|---|")?;
    for file in &set.files {
        let print =
            |print: &Option<String>| print.as_ref().map_or("not there".to_owned(), |print| format!("`{print}`"));
        writeln!(
            out,
            "| {} | {} | {} |",
            cell(&file.path.display().to_string()),
            print(&file.before),
            print(&file.after)
        )?;
    }
    Ok(())
}

fn decision(out: &mut String, life: &Life) -> Result<()> {
    writeln!(out, "## Human decision\n")?;
    let mut nobody = true;
    for entry in &life.entries {
        let what = match &entry.step {
            Step::Approved { arm, change, touches, unchecked, apart } => {
                let mut also: String =
                    touches.iter().map(|one| format!(", and what it touches of {}", one.words())).collect();
                if *unchecked {
                    also += ", knowing of no critical check that looked at it";
                }
                also.extend(apart.iter().map(|one| format!(", knowing that nobody measured it with {one}")));
                format!("approved `{arm}`, with the change set `{}`{also}", short(change))
            }
            Step::Rejected { why } => format!("rejected: {why}"),
            Step::Adopted { target, .. } => format!("adopted in `{target}`"),
            Step::RolledBack { why, forced } => {
                format!("rolled back{}: {why}", if *forced { ", over changes of somebody" } else { "" })
            }
            _ => continue,
        };
        nobody = false;
        let note = if entry.note.is_empty() { String::new() } else { format!(". {}", entry.note) };
        writeln!(out, "- {}, {}: {}", when(entry), cell(&entry.by), cell(&(what + &note)))?;
    }
    if nobody {
        writeln!(out, "None yet.")?;
    }
    out.push('\n');
    Ok(())
}

fn short(print: &str) -> String {
    print.chars().take(12).collect()
}

fn raw(out: &mut String, lab: &Lab, life: &Life) -> Result<()> {
    writeln!(out, "## Raw data\n")?;
    let all: Vec<(&Entry, &Evidence)> =
        life.entries.iter().filter_map(|entry| Some((entry, entry.step.evidence()?))).collect();
    if all.is_empty() {
        writeln!(out, "None yet.")?;
        return Ok(());
    }
    writeln!(out, "Each `run.json` is in `data/runs/`, and has the SHA-256 of its raw results.\n")?;
    for (entry, evidence) in all {
        let environment = serde_json::to_value(&evidence.environment)?;
        writeln!(out, "### {}, {}\n", entry.step.word(), when(entry))?;
        out.push_str(&block("json", &serde_json::to_string_pretty(&without_nothing(environment))?));
        writeln!(out, "\n| Run | Arm | Outcome | Counts | SHA-256 of `run.json` | Here |\n|---|---|---|---|---|---|")?;
        for run in &evidence.runs {
            let here = match now(lab, run) {
                Now::Same => "the same",
                Now::Changed => "**changed**",
                Now::Absent => "no",
            };
            let counts = if run.counts { "yes" } else { "no" };
            writeln!(
                out,
                "| {} | {} | {} | {counts} | `{}` | {here} |",
                run.run,
                cell(&run.arm),
                run.outcome,
                run.sha256
            )?;
        }
        out.push('\n');
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_does_not_get_out_of_its_place() {
        assert_eq!(cell("a|b\nc"), "a\\|b c");
        assert_eq!(block("", "x\n```\ny"), "````\nx\n```\ny\n````\n");
        assert_eq!(block("sh", "x"), "```sh\nx\n```\n");
    }

    #[test]
    fn a_secret_of_an_arm_is_not_on_the_page() {
        let arm = Arm { env: [("MY_AUTH".to_owned(), "hunter2".to_owned())].into(), ..Arm::default() };
        let text = setup(&arm).unwrap();
        assert!(!text.contains("hunter2") && text.contains("MY_AUTH"), "{text}");
    }
}
