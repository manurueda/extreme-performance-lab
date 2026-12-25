//! What nobody has looked at when a person approves. It forbids nothing: it says so, and wants a yes of its own.

use crate::adopt::folder_of;
use crate::ledger::{Comparison, Life, Stand, Step};
use crate::register::Registered;
use crate::stale;
use anyhow::Result;
use jiff::Timestamp;
use lab_core::environment::UserFolder;
use lab_core::experiment::Claude;
use lab_core::lab::Lab;
use lab_core::{ExperimentId, HostId};
use std::collections::BTreeMap;

/// The last measurement and its reproduction.
fn comparisons(life: &Life) -> impl Iterator<Item = &Comparison> {
    let last = [
        life.last_of(|step| matches!(step, Step::Measured(_))),
        life.last_of(|step| matches!(step, Step::Reproduced(_))),
    ];
    last.into_iter().flatten().filter_map(|entry| match &entry.step {
        Step::Measured(found) | Step::Reproduced(found) => Some(found),
        _ => None,
    })
}

/// Why nobody can say that a critical check looked at this change. Nothing if one did, in either comparison.
pub fn unchecked(life: &Life) -> Option<&'static str> {
    let critical: Vec<_> = comparisons(life).map(|found| found.evidence.critical).collect();
    if critical.iter().flatten().any(|checks| *checks > 0) {
        None
    } else if critical.contains(&None) {
        Some("Nobody wrote down whether a critical check looked at these runs, so nobody can say it of security")
    } else {
        Some(
            "No critical check took part, neither in the measurement nor in the reproduction, so nobody looked at \
             security with this change",
        )
    }
}

/// What is in place already and nobody measured together with this one, with the reason for each.
pub fn apart(lab: &Lab, one: &Registered, life: &Life) -> Result<BTreeMap<ExperimentId, String>> {
    let lives = crate::status::Known::read(lab)?.lives;
    let here = || stale::today(lab, &lives).ok()?.host;
    let mut all = BTreeMap::new();
    for (id, other) in lives.iter().filter(|(id, life)| **id != one.experiment.id && life.stand() == Stand::Adopted) {
        let adopted = other.last_of(|step| matches!(step, Step::Adopted { .. }));
        let Some((at, Step::Adopted { target, .. })) = adopted.map(|entry| (entry.at, &entry.step)) else { continue };
        let is_here = || {
            let folder = folder_of(lab, id).ok()??;
            Some((here()?, UserFolder::at(&folder, &lab.sealer().ok()?)?))
        };
        let whys: Option<Vec<_>> = comparisons(life).map(|found| why_not(one, found, at, target, is_here)).collect();
        // One of the two is enough.
        if let Some(why) = whys.and_then(|whys| whys.into_iter().next()) {
            all.insert(id.clone(), why);
        }
    }
    Ok(all)
}

/// A computer where something is in place, and in which folder of it.
type Place = (HostId, UserFolder);

/// Why nobody can say that these runs had what was put in this place at this moment. `is_here` is this computer and that
/// folder, if it is in place on this one.
fn why_not(
    one: &Registered,
    found: &Comparison,
    at: Timestamp,
    target: &str,
    is_here: impl Fn() -> Option<Place>,
) -> Option<String> {
    let Some(began) = found.evidence.began else {
        return Some("nobody wrote down when these runs began".into());
    };
    if began < at {
        return Some("it was put in place after these runs began".into());
    }
    let place = is_here().filter(|(here, _)| found.evidence.hosts.iter().eq([here]));
    let Some((_, folder)) = place else {
        return Some("nobody knows whether it was in place on the computer of these runs".into());
    };
    let Some(read) = &found.evidence.user_folders else {
        return Some("nobody knows: these runs do not say which folder of the user they read".into());
    };
    if !read.iter().eq([&folder]) {
        return Some(if target != "~/.claude" {
            format!("nobody knows: it is in {target}, and no run says whether it read that")
        } else if read.contains(&folder) {
            "some of these runs read another folder than ~/.claude, where it is".into()
        } else {
            "these runs did not read ~/.claude, where it is".into()
        });
    }
    let Claude { setting_sources, arguments, settings, .. } = stale::setup_of(one, |arm| arm.name == found.arm);
    if setting_sources.is_some_and(|sources| !sources.iter().any(|source| source == "user")) {
        return Some(format!("these runs did not read the settings of the user in {target}, where it is"));
    }
    let arms = lab_stats::design::arms(&one.experiment).unwrap_or_default();
    let env = arms.iter().filter(|other| other.arm.name == found.arm).flat_map(|other| other.arm.env.keys());
    let settings = settings.unwrap_or_default();
    let said = [Some(&settings), settings.get("env")].into_iter().flatten().filter_map(|part| part.as_object());
    let words = arguments.iter().chain(env).chain(said.flat_map(|part| part.keys()));
    let less = words.into_iter().find(|word| LESS.contains(&word.split('=').next().unwrap_or_default()));
    less.map(|word| format!("nobody knows how much of {target}, where it is, these runs read with `{word}`"))
}

/// Arguments, variables and settings of an arm with which Claude Code reads less of the folder of the user, or that say
/// it by hand. A shell that has one of these variables does not count: `cc-bench` takes them away.
const LESS: [&str; 9] = [
    "--bare",
    "--disable-slash-commands",
    "--safe-mode",
    "--setting-sources",
    "CLAUDE_CODE_DISABLE_CLAUDE_MDS",
    "CLAUDE_CODE_SAFE_MODE",
    "CLAUDE_CODE_SIMPLE",
    "claudeMdExcludes",
    "disableAllHooks",
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::tests::{comparison, parts, place, whole};
    use lab_stats::Answer;

    #[test]
    fn a_critical_check_in_one_of_the_two_is_enough_and_an_old_file_does_not_know() {
        let said = |first, again| {
            let (_folder, lab, id) = place();
            let mut life = Life::default();
            for (mut step, by) in whole().into_iter().take(4) {
                match &mut step {
                    Step::Measured(found) => found.evidence.critical = first,
                    Step::Reproduced(found) => found.evidence.critical = again,
                    _ => {}
                }
                life.add(&lab, &id, &parts(), step, by, "").unwrap();
            }
            unchecked(&life)
        };
        assert!(said(Some(0), Some(0)).unwrap().starts_with("No critical check"));
        assert!(said(None, Some(0)).unwrap().starts_with("Nobody wrote down"));
        assert_eq!(said(None, Some(1)), None);
        assert_eq!(said(Some(2), Some(0)), None);
    }

    #[test]
    fn together_is_only_what_the_runs_really_had() {
        let one = |more: &str| {
            let (folder, lab, _) = place();
            let experiment = format!(
                "id = \"EXP-0001\"\ntitle = \"t\"\nline = \"prompts\"\nhypothesis = \"h\"\nimpact = \"low\"\n\
                 owner = \"ada\"\nrollback = \"r\"\nmetrics = {{ primary = \"tvc_ms\" }}\n\
                 workload = {{ kind = \"claude\", tasks = [\"EP-01\"] }}\n\
                 arm = [{{ name = \"A\", role = \"baseline\" }}, {{ name = \"C\", {more} }}]\n"
            );
            std::fs::create_dir_all(lab.root().join("experiments")).unwrap();
            std::fs::write(lab.root().join("experiments/EXP-0001.toml"), experiment).unwrap();
            let one = crate::register::Register::read(&lab).unwrap().get("EXP-0001").unwrap().clone();
            drop(folder);
            one
        };
        let time = |second| Timestamp::from_second(second).unwrap();
        let there = |name: &str| UserFolder::There(name.into());
        let ask = |more: &str, began: Option<i64>, target: &str, here: Option<&str>, read: Option<&[UserFolder]>| {
            let mut found = comparison("h-1", &["r-1"], Answer::Adopt, None);
            found.evidence.began = began.map(time);
            found.evidence.user_folders = read.map(|read| read.iter().cloned().collect());
            let here = || Some((HostId::from(here?), there("usual")));
            why_not(&one(more), &found, time(100), target, here).unwrap_or_default()
        };
        let (user, project) = ("claude = {}", "claude = { setting_sources = [\"project\"] }");
        let usual = [there("usual")];
        assert_eq!(ask(user, Some(101), "~/.claude", Some("h-1"), Some(&usual)), "");
        // Wherever the folder of the user is, what is in it was read.
        assert_eq!(ask(user, Some(101), "~/.claude-work", Some("h-1"), Some(&usual)), "");
        for (more, began, target, here, why) in [
            (user, None, "~/.claude", Some("h-1"), "nobody wrote down when"),
            (user, Some(99), "~/.claude", Some("h-1"), "after these runs began"),
            (project, Some(101), "~/.claude", Some("h-1"), "did not read the settings of the user"),
            (user, Some(101), "~/.claude", Some("h-2"), "nobody knows whether"),
            (user, Some(101), "~/.claude", None, "nobody knows whether"),
        ] {
            let said = ask(more, began, target, here, Some(&usual));
            assert!(said.contains(why), "{said:?} is not {why:?}");
        }
        let (work, made) = (there("work"), UserFolder::Made);
        for (target, read, why) in [
            // The shell or the arm had `CLAUDE_CONFIG_DIR` or another `HOME`.
            ("~/.claude", Some(&[work.clone()][..]), "these runs did not read ~/.claude"),
            ("~/.claude", Some(&[made]), "these runs did not read ~/.claude"),
            ("~/.claude", Some(&[there("usual"), work.clone()]), "some of these runs read another folder"),
            ("~/.claude", Some(&[]), "did not read ~/.claude"),
            ("~/.claude", None, "do not say which folder"),
            ("~/app", Some(&[work]), "nobody knows: it is in ~/app"),
        ] {
            let said = ask(user, Some(101), target, Some("h-1"), read);
            assert!(said.contains(why), "{said:?} is not {why:?}");
        }
        for (more, word) in [
            ("claude = { arguments = [\"--bare\"] }", "`--bare`"),
            ("claude = { arguments = [\"--setting-sources=project\"] }", "`--setting-sources=project`"),
            ("env = { CLAUDE_CODE_SIMPLE = \"1\" }", "`CLAUDE_CODE_SIMPLE`"),
            ("claude = { arguments = [\"--disable-slash-commands\"] }", "`--disable-slash-commands`"),
            ("claude = { settings = { disableAllHooks = true } }", "`disableAllHooks`"),
            (
                "claude = { settings = { env = { CLAUDE_CODE_DISABLE_CLAUDE_MDS = \"1\" } } }",
                "`CLAUDE_CODE_DISABLE_CLAUDE_MDS`",
            ),
        ] {
            let said = ask(more, Some(101), "~/.claude", Some("h-1"), Some(&usual));
            assert!(said.contains(word), "{said:?} does not say {word}");
        }
    }
}
