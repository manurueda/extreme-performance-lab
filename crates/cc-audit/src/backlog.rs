//! From what the audit finds to experiments that somebody can run. They are drafts: a person reads them, writes the
//! variants that they name, and decides. The order is that of what each one could take off the time to verified
//! completion, and not of how easy it is.

use crate::context::{Context, tokens};
use crate::cost::Cost;
use crate::hooks::Behind;
use crate::instructions::{Finding, Kind};
use crate::inventory::Inventory;
use crate::mcp::ServerState;
use crate::skills::Listed;
use anyhow::bail;
use lab_core::experiment::{Arm, Claude, Decision, Experiment, Level, Line, Metrics, Role, Schedule, Workload};
use lab_core::{ExperimentId, TaskId};
use serde_json::json;
use std::path::Path;

/// What the audit cannot know, and an experiment needs.
#[derive(Debug, Clone)]
pub struct Wanted {
    /// The number of the first one.
    pub first: u32,
    /// Who answers for them.
    pub owner: String,
    /// The tasks that they run.
    pub tasks: Vec<TaskId>,
    /// The model, if the one of here has no whole name.
    pub model: String,
    /// The effort, if nobody knows the one of here.
    pub effort: String,
}

/// An experiment that a person has to finish.
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    /// The experiment itself.
    pub experiment: Experiment,
    /// What was found.
    pub because: Vec<String>,
    /// What a person has to do before it can run.
    pub first: Vec<String>,
    /// How many tokens it would take off the start of a session, more or less.
    pub tokens: u64,
}

impl Draft {
    /// The file: what was found and what is left to do as comments, and then the experiment.
    pub fn toml(&self) -> anyhow::Result<String> {
        let mut text = String::from(
            "# A draft of cc-audit. Nobody has run it, and nothing here is a result.\n#\n# What was found:\n",
        );
        self.because.iter().for_each(|one| text.push_str(&format!("# - {one}\n")));
        text.push_str("#\n# Before it can run:\n");
        self.first.iter().for_each(|one| text.push_str(&format!("# - {one}\n")));
        text.push('\n');
        text.push_str(&toml::to_string(&self.experiment)?);
        Ok(text)
    }
}

/// The next number that no experiment in this folder has.
pub fn next_number(folder: &Path) -> u32 {
    let name = crate::clean::pattern(r"EXP-(\d{1,9})");
    let mut most = 0;
    let mut left = vec![(folder.to_owned(), 0)];
    while let Some((folder, depth)) = left.pop() {
        for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() && depth < 4 {
                left.push((path, depth + 1));
                continue;
            }
            // Some files are called like their experiment, and others only say it inside.
            let mut text = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
            if path.extension().is_some_and(|ending| ending == "toml") {
                text.push_str(&std::fs::read_to_string(&path).unwrap_or_default());
            }
            let numbers = name.captures_iter(&text).filter_map(|found| found[1].parse::<u32>().ok());
            most = numbers.fold(most, u32::max);
        }
    }
    most + 1
}

/// The experiments that this inventory asks for, those that could take off most first.
pub fn backlog(
    inventory: &Inventory,
    findings: &[Finding],
    cost: Option<&Cost>,
    wanted: &Wanted,
) -> anyhow::Result<Vec<Draft>> {
    let make = Make { inventory, context: Context::of(inventory), wanted };
    let drafts = [
        make.everything(),
        make.instructions(findings),
        make.contradictions(findings),
        make.hooks(cost),
        make.skills(),
        make.servers(),
    ];
    let mut drafts: Vec<Draft> = drafts.into_iter().flatten().collect();
    drafts.sort_by_key(|draft| std::cmp::Reverse((draft.experiment.impact, draft.tokens)));
    for (at, draft) in drafts.iter_mut().enumerate() {
        let number = wanted.first.saturating_add(u32::try_from(at)?);
        let id = format!("EXP-{number:04}");
        // The variants are in a folder with the name of the experiment.
        rename(&mut draft.experiment, &id);
        draft.first.iter_mut().for_each(|one| *one = one.replace(HERE, &id));
        let problems = draft.experiment.problems();
        if !problems.is_empty() {
            bail!("the draft {id} cannot run as it is: {}", problems.join("; "));
        }
    }
    Ok(drafts)
}

/// Where the number goes, until it is known.
const HERE: &str = "EXP-DRAFT";

fn rename(experiment: &mut Experiment, id: &str) {
    experiment.id = ExperimentId::from(id);
    for arm in &mut experiment.arms {
        let put = |path: &Path| path.to_string_lossy().replace(HERE, id).into();
        arm.claude.files.values_mut().for_each(|path| *path = put(path));
        arm.claude.mcp_config = arm.claude.mcp_config.as_deref().map(put);
    }
}

struct Make<'a> {
    inventory: &'a Inventory,
    context: Context,
    wanted: &'a Wanted,
}

fn arm(name: &str, role: Role, claude: Claude) -> Arm {
    Arm { name: name.to_owned(), role, claude, ..Arm::default() }
}

fn variant(name: &str) -> std::path::PathBuf {
    format!("variants/{HERE}/{name}").into()
}

impl Make<'_> {
    fn experiment(&self, title: &str, line: Line, hypothesis: String, impact: Level, arms: Vec<Arm>) -> Experiment {
        let mind = &self.inventory.mind;
        // The same model as here, if its name is whole. With the name of a provider in front it would not be the same one.
        let model = mind.model.value().filter(|name| mind.model_pinned && name.starts_with("claude-"));
        let claude = Claude {
            model: Some(model.unwrap_or(&self.wanted.model).clone()),
            effort: Some(mind.effort.value().unwrap_or(&self.wanted.effort).clone()),
            // Nobody is there to say yes, and without a word about it nothing that needs a permission is allowed.
            permission_mode: Some("bypassPermissions".to_owned()),
            // Whatever the settings of here say, it is off in every arm.
            settings: Some(json!({"fastMode": false})),
            ..Claude::default()
        };
        // The settings of an arm take the place of the common ones, so each arm says it again.
        let arms = arms.into_iter().map(|mut arm| {
            if let Some(serde_json::Value::Object(settings)) = &mut arm.claude.settings {
                settings.insert("fastMode".to_owned(), false.into());
            }
            arm
        });
        Experiment {
            id: HERE.into(),
            title: title.to_owned(),
            line,
            hypothesis,
            impact,
            owner: self.wanted.owner.clone(),
            risks: vec![
                "Claude Code may do everything while it is measured: use a machine or a user for that".to_owned(),
            ],
            rollback: "nothing to undo until it is adopted: the variants only exist inside of each run".to_owned(),
            workload: Workload::Claude { tasks: self.wanted.tasks.clone(), claude, copies: vec![1], send_back: 0 },
            metrics: Metrics {
                primary: "tvc_ms".to_owned(),
                secondary: ["success_rate", "ttft_ms_p50", "input_tokens", "cache_read_tokens", "cost_usd"]
                    .map(str::to_owned)
                    .to_vec(),
                more_is_better: None,
            },
            decision: Decision::default(),
            schedule: Schedule::default(),
            arms: arms.collect(),
            factors: Vec::new(),
            varies: Vec::new(),
            rules: Vec::new(),
        }
    }

    /// What all of the configuration costs or gives, against none.
    fn everything(&self) -> Option<Draft> {
        let on = |state: &ServerState| *state == ServerState::On;
        let servers = self.inventory.servers.iter().filter(|one| on(&one.state)).count();
        let waits = self.inventory.hooks.iter().filter(|one| one.off.is_none() && one.waits).count();
        let start = self.context.start_tokens;
        if start == 0 && servers == 0 && waits == 0 {
            return None;
        }
        let impact = if start >= 10_000 || servers >= 5 || waits >= 5 { Level::High } else { Level::Medium };
        let bare = Claude {
            setting_sources: Some(Vec::new()),
            mcp_config: Some(variant("no-servers.json")),
            ..Claude::default()
        };
        let mut experiment = self.experiment(
            "What all of the configuration costs, and what it gives",
            Line::Configuration,
            "the configuration of today takes time at the start and in each turn, and gives some of it back in work that is \
             right the first time"
                .to_owned(),
            impact,
            vec![arm("standard", Role::Baseline, bare), arm("today", Role::Current, Claude::default())],
        );
        experiment.risks.push(
            "without the configuration there are no hooks or rules that protect: only run it in copies".to_owned(),
        );
        experiment.decision.critical_checks.push("security".to_owned());
        Some(Draft {
            experiment,
            because: vec![
                format!(
                    "about {start} tokens are in front of the model before the first word, without counting what Claude Code brings"
                ),
                format!("{servers} MCP servers start with each session, and Claude waits for {waits} hooks"),
            ],
            first: vec![
                format!("write variants/{HERE}/no-servers.json with {{\"mcpServers\": {{}}}}"),
                "make sure that the tasks have a check called `security`, or take it out of `critical_checks`"
                    .to_owned(),
            ],
            tokens: start,
        })
    }

    /// Shorter instructions.
    fn instructions(&self, findings: &[Finding]) -> Option<Draft> {
        let ours = ["instructions", "rules", "imports", "memory"];
        let of = |surface: &&crate::context::Surface| ours.contains(&surface.surface.as_str());
        let start: u64 = self.context.surfaces.iter().filter(of).map(|surface| surface.tokens).sum();
        let extra = |one: &&Finding| [Kind::Duplicate, Kind::NearDuplicate, Kind::AlreadyDone].contains(&one.kind);
        let twice: Vec<_> = findings.iter().filter(extra).collect();
        if start < 2_000 && twice.is_empty() {
            return None;
        }
        let impact = match start {
            10_000.. => Level::High,
            3_000.. => Level::Medium,
            _ => Level::Low,
        };
        let bytes: u64 = twice.iter().map(|one| one.bytes).sum();
        let shorter = Claude { files: [("CLAUDE.md".to_owned(), variant("CLAUDE.md"))].into(), ..Claude::default() };
        let mut experiment = self.experiment(
            "Instructions without what is said twice",
            Line::Prompts,
            format!(
                "with fewer of the {start} tokens of instructions each request is read sooner, and nothing gets worse"
            ),
            impact,
            vec![arm("today", Role::Baseline, Claude::default()), arm("shorter", Role::Candidate, shorter)],
        );
        experiment.risks.push("something that seemed to be extra was what kept the work right".to_owned());
        experiment.metrics.secondary.push("first_delivery_ms".to_owned());
        Some(Draft {
            experiment,
            because: vec![
                format!("the instructions that are always loaded have about {start} tokens"),
                format!(
                    "{} of them are repeated, or a tool already does them: about {} tokens",
                    twice.len(),
                    tokens(bytes)
                ),
            ],
            first: vec![
                format!(
                    "write variants/{HERE}/CLAUDE.md: that of the project, without what `cc-audit instructions` found"
                ),
                "keep every limit that protects something, word by word".to_owned(),
            ],
            tokens: tokens(bytes).max(start / 4),
        })
    }

    /// Instructions that do not contradict each other.
    fn contradictions(&self, findings: &[Finding]) -> Option<Draft> {
        let wrong: Vec<_> =
            findings.iter().filter(|one| matches!(one.kind, Kind::Contradiction | Kind::Missing)).collect();
        let against = wrong.iter().filter(|one| one.kind == Kind::Contradiction).count();
        if wrong.is_empty() {
            return None;
        }
        let impact = if against >= 3 {
            Level::High
        } else if against > 0 {
            Level::Medium
        } else {
            Level::Low
        };
        let clear = Claude { files: [("CLAUDE.md".to_owned(), variant("CLAUDE.md"))].into(), ..Claude::default() };
        let mut experiment = self.experiment(
            "Instructions that agree with each other and with what is there",
            Line::Prompts,
            "without contradictions and without names of things that do not exist, Claude looks less and repeats less work".to_owned(),
            impact,
            vec![arm("today", Role::Baseline, Claude::default()), arm("agreed", Role::Candidate, clear)],
        );
        experiment.metrics.secondary.push("duplicate_tools".to_owned());
        experiment.risks.push("whoever decides which of two instructions holds can choose the wrong one".to_owned());
        Some(Draft {
            experiment,
            because: vec![format!(
                "{against} contradictions, and {} names of things that are not there",
                wrong.len() - against
            )],
            first: vec![format!("decide each one with `cc-audit instructions`, and write variants/{HERE}/CLAUDE.md")],
            tokens: 0,
        })
    }

    /// Hooks behind Claude, those that can.
    fn hooks(&self, cost: Option<&Cost>) -> Option<Draft> {
        let on = self.inventory.hooks.iter().filter(|one| one.off.is_none() && one.waits);
        let could: Vec<_> = on.filter(|one| one.behind == Behind::Could).collect();
        if could.is_empty() {
            return None;
        }
        // What was measured says more than what we suppose.
        let measured = cost.map(|cost| {
            let ours = cost.hooks.iter().filter(|seen| could.iter().any(|hook| hook.event == seen.event));
            ours.map(|seen| seen.ms_p50.value().copied().unwrap_or(0.0) * seen.runs_per_session).sum::<f64>()
        });
        let often = could.iter().any(|one| ["PreToolUse", "PostToolUse"].contains(&one.event.as_str()));
        let impact = match measured {
            Some(ms) if ms >= 10_000.0 => Level::High,
            Some(ms) if ms >= 1_000.0 => Level::Medium,
            Some(_) => Level::Low,
            None if often => Level::Medium,
            None => Level::Low,
        };
        let with = |file: &str| Claude {
            setting_sources: Some(vec!["project".to_owned(), "local".to_owned()]),
            files: [(".claude/settings.local.json".to_owned(), variant(file))].into(),
            ..Claude::default()
        };
        let mut experiment = self.experiment(
            "Hooks that only watch, behind Claude",
            Line::Configuration,
            "Claude does not need to wait for the hooks that decide nothing, so each tool ends sooner".to_owned(),
            impact,
            vec![
                arm("waiting", Role::Baseline, with("waiting.json")),
                arm("behind", Role::Candidate, with("behind.json")),
            ],
        );
        experiment.metrics.secondary.push("phase_hooks_ms".to_owned());
        experiment.risks.push("a hook that looked harmless was a control: read each one before".to_owned());
        let mut because = vec![format!(
            "Claude waits for {} hooks that neither decide nor check anything that we can see",
            could.len()
        )];
        because.extend(measured.map(|ms| format!("hooks for the same events take about {ms:.0} ms in each session")));
        because.extend(could.iter().take(10).map(|one| format!("{} in {}: {}", one.event, one.file, one.runs)));
        Some(Draft {
            experiment,
            because,
            first: vec![
                format!(
                    "write variants/{HERE}/waiting.json with all the hooks of today, and behind.json with `\"async\": true` in those above"
                ),
                "leave every hook that checks, protects or approves as it is, in both files".to_owned(),
            ],
            tokens: 0,
        })
    }

    /// A shorter list of skills.
    fn skills(&self) -> Option<Draft> {
        let mut listed: Vec<_> = self.inventory.skills.iter().filter(|one| one.listed == Listed::Whole).collect();
        let all: u64 = listed.iter().map(|one| one.listed_chars).sum();
        let budget = self.inventory.skills_budget.value().copied().unwrap_or(u64::MAX);
        if tokens(all) < 1_000 && all <= budget {
            return None;
        }
        // Those that nobody has used, and of them the longest.
        listed.retain(|one| one.used.unwrap_or(0) == 0);
        listed.sort_by_key(|one| std::cmp::Reverse(one.listed_chars));
        listed.truncate(50);
        if listed.is_empty() {
            return None;
        }
        let only_names: serde_json::Map<_, _> =
            listed.iter().map(|one| (one.name.clone(), "name-only".into())).collect();
        let saved = tokens(listed.iter().map(|one| one.listed_chars.saturating_sub(one.name.len() as u64)).sum());
        let short = Claude { settings: Some(json!({"skillOverrides": only_names})), ..Claude::default() };
        let mut experiment = self.experiment(
            "Skills that nobody uses, only by their name",
            Line::Tokens,
            format!(
                "without the descriptions of {} skills, about {saved} tokens less are read in each session",
                listed.len()
            ),
            if saved >= 5_000 { Level::Medium } else { Level::Low },
            vec![arm("today", Role::Baseline, Claude::default()), arm("names", Role::Candidate, short)],
        );
        experiment.risks.push("Claude may not find a skill that it only knows by its name".to_owned());
        Some(Draft {
            experiment,
            because: vec![
                format!("the list of skills has {all} characters, and it may have about {budget}"),
                format!("nobody has used {} of them here, as far as ~/.claude.json says", listed.len()),
            ],
            first: vec!["take out of the list those that a task needs".to_owned()],
            tokens: saved,
        })
    }

    /// Only the servers that a task needs.
    fn servers(&self) -> Option<Draft> {
        let on: Vec<_> = self.inventory.servers.iter().filter(|one| one.state == ServerState::On).collect();
        if on.is_empty() {
            return None;
        }
        let always = on.iter().filter(|one| one.always_loaded).count();
        let impact = if always >= 3 || on.len() >= 8 {
            Level::High
        } else if on.len() >= 3 || always > 0 {
            Level::Medium
        } else {
            Level::Low
        };
        let few = Claude { mcp_config: Some(variant("needed.json")), ..Claude::default() };
        let mut experiment = self.experiment(
            "Only the MCP servers that the task needs",
            Line::Mcp,
            format!("with fewer than {} servers a session starts sooner, and chooses its tools among fewer", on.len()),
            impact,
            vec![arm("today", Role::Baseline, Claude::default()), arm("needed", Role::Candidate, few)],
        );
        experiment.metrics.secondary.push("phase_mcp_ms".to_owned());
        experiment.risks.push("a task that needed one of the others takes longer without it, or fails".to_owned());
        Some(Draft {
            experiment,
            because: vec![format!(
                "{} servers start with each session, {always} of them with all their tools in front",
                on.len()
            )],
            first: vec![format!(
                "write variants/{HERE}/needed.json with the servers that the tasks use, and without any secret in it"
            )],
            tokens: 0,
        })
    }
}
