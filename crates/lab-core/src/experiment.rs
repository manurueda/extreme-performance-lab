//! What somebody wants to know, written down before measuring.
//!
//! An experiment says what it expects, what it compares with what, what would convince us and how to go back. It is a
//! TOML file that people read and review, `cc-bench` runs it, `cc-report` answers it and `cc-lab` keeps what was
//! decided. Writing the thresholds here first is what stops us from choosing them after seeing the numbers.
//!
//! ```
//! let experiment: lab_core::experiment::Experiment = toml::from_str(r#"
//!     id = "EXP-0001"
//!     title = "What a clean start of the shell saves"
//!     line = "terminal"
//!     hypothesis = "zsh -f starts in half the time of zsh, because it reads no configuration"
//!     impact = "low"
//!     owner = "ada"
//!     rollback = "nothing to undo"
//!
//!     [workload]
//!     kind = "command"
//!     command = ["{shell}", "{flag}", "true"]
//!
//!     [metrics]
//!     primary = "wall_ms"
//!
//!     [[arm]]
//!     name = "zsh"
//!     role = "baseline"
//!     vars = { shell = "zsh", flag = "-c" }
//!
//!     [[arm]]
//!     name = "zsh -f"
//!     vars = { shell = "zsh", flag = "-fc" }
//! "#).unwrap();
//! assert_eq!(experiment.problems(), Vec::<String>::new());
//! assert_eq!(experiment.baseline().unwrap().name, "zsh");
//! ```

use crate::id::{ExperimentId, TaskId};
use crate::run::Cache;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// What somebody wants to know.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Experiment {
    /// Its name, such as `EXP-0001`. It never changes, and no other one takes it.
    pub id: ExperimentId,
    /// What it is about, in one line.
    pub title: String,
    /// Which line of research it is of.
    pub line: Line,
    /// What we expect, and why.
    pub hypothesis: String,
    /// How much it could take off the time to verified completion. The work goes by this, and not by how easy it is.
    pub impact: Level,
    /// Who answers for it.
    pub owner: String,
    /// What could go wrong if it were adopted.
    #[serde(default)]
    pub risks: Vec<String>,
    /// How to go back, once adopted.
    pub rollback: String,
    /// What runs.
    pub workload: Workload,
    /// What is looked at.
    pub metrics: Metrics,
    /// What would convince us.
    #[serde(default)]
    pub decision: Decision,
    /// How many times, in which order and for how long.
    #[serde(default)]
    pub schedule: Schedule,
    /// What is compared. One is the baseline.
    #[serde(default, rename = "arm")]
    pub arms: Vec<Arm>,
    /// For a factorial design: every combination of the levels becomes an arm.
    #[serde(default, rename = "factor", skip_serializing_if = "Vec::is_empty")]
    pub factors: Vec<Factor>,
    /// Differences between environments that are what the experiment is about, such as `claude.version` or `network`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub varies: Vec<String>,
    /// What whoever works was told, or should do anyway, and a program can look at. Only for the kind `claude`. All the
    /// arms have the same ones, also the arm that nobody told, so that they can be compared.
    #[serde(default, rename = "rule", skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<Rule>,
}

/// A rule for whoever works, and who looks at whether it was kept. It never decides whether the work is accepted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    /// Its name.
    pub name: String,
    /// What runs in the copy when the work has ended. If it ends with 0 the rule was kept, with 1 it was broken, and with
    /// [`Rule::DOES_NOT_APPLY`] there was nothing to keep. With anything else nobody knows. In it, `{experiment}` is the
    /// folder of the experiment, `{start}` the commit where the copy began, and `{answer}` a file with the last answer.
    pub command: Vec<String>,
}

impl Rule {
    /// What the command ends with if this work has nothing to do with the rule. Automake says it so of a test.
    pub const DOES_NOT_APPLY: i32 = 77;
    /// The folder of the experiment, in a command.
    pub const EXPERIMENT: &str = "experiment";
    /// The commit where the copy began, in a command.
    pub const START: &str = "start";
    /// A file with the last answer, in a command.
    pub const ANSWER: &str = "answer";
}

/// The lines of research. Each one has its team, and all of them can go at the same time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Line {
    /// The hardware and the operating system.
    Hardware,
    /// Terminals, shells and multiplexers.
    Terminal,
    /// How Claude Code starts and runs, and how programs talk to each other.
    Runtime,
    /// The network and what goes through it.
    Network,
    /// Tokens, context and the cache of prompts.
    Tokens,
    /// MCP and LSP.
    Mcp,
    /// Files, clones and worktrees.
    Filesystem,
    /// Compiling and testing.
    Build,
    /// Other machines.
    Distributed,
    /// What we measure with, and the quality of the work.
    Observability,
    /// Prompts and instructions.
    Prompts,
    /// The configuration of Claude Code.
    Configuration,
    /// The tools that Claude Code brings, and others in their place.
    Tools,
}

/// How much.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// Hardly any.
    Low,
    /// Some.
    Medium,
    /// A lot.
    High,
}

/// What runs. In a command, `{name}` is what the arm says that `name` is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case", deny_unknown_fields)]
pub enum Workload {
    /// A program that runs to its end. The program itself is measured, from outside.
    Command {
        /// The program and its arguments, without any shell in between.
        command: Vec<String>,
        /// Something to run before each repetition, that is not measured.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        prepare: Vec<String>,
        /// What it has to end with. Anything else is a failure, and failures are reported and never averaged.
        #[serde(default)]
        expect: i32,
        /// Our provider and the scenario that it plays, for a program that starts Claude Code: from where the experiment is.
        /// Each repetition has a provider of its own, `${dir}` in the scenario is the folder where the program runs, and all
        /// the repetitions share a folder of configuration that is not yours. Then the results are `simulated`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        simulate: Option<PathBuf>,
    },
    /// A program that measures by itself and prints [`crate::measure::Measure`] lines.
    Probe {
        /// The program and its arguments.
        command: Vec<String>,
        /// Something to run before each repetition.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        prepare: Vec<String>,
        /// Only the measures with these labels count, as in `{ mux = "{mux}" }`. It is for a probe that compares several
        /// things by itself: each arm is one of them. If no measure has them, the run failed.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        select: BTreeMap<String, String>,
        /// What has to be here for an arm to run, as a command that opens and changes nothing: `["cc-term", "probe",
        /// "terminals", "--installed", "--only", "{terminal}"]`. It is asked once for each arm, before anything runs. If
        /// it does not end with 0 the arm is left out, and the last line that it wrote says why.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        needs: Vec<String>,
        /// The same as in a `command`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        simulate: Option<PathBuf>,
    },
    /// The same program many times at once: synthetic load on the machine. It says nothing about native agents.
    Load {
        /// The program and its arguments.
        command: Vec<String>,
        /// How many at once, one after another: `[1, 2, 4, 8]`. Nobody decides here where it ends: the machine does.
        copies: Vec<u32>,
    },
    /// Claude Code with a piece of work, and the checks that decide whether it is done.
    Claude {
        /// Which tasks.
        tasks: Vec<TaskId>,
        /// What all the arms have in common.
        #[serde(default)]
        claude: Claude,
        /// How many runs at once, each with a copy of the task of its own: `[1, 2, 4, 8]` goes up in each block, and the
        /// machine and the service say where it ends. How many agents each of them launches is for Claude to decide, and
        /// for us to count.
        #[serde(default = "one_copy")]
        copies: Vec<u32>,
        /// How many times Claude Code is told which checks failed, and goes on in the same session. None: what it first
        /// says that it has finished is what counts.
        #[serde(default)]
        send_back: u32,
    },
    /// Claude Code for hours, with one piece of work after another, to see what changes with the time that a session has.
    Long {
        /// Which tasks. Each piece is the next one, and after the last one it begins again.
        tasks: Vec<TaskId>,
        /// What all the arms have in common.
        #[serde(default)]
        claude: Claude,
        /// For how many seconds. No piece begins later, and the one that goes on then may end.
        for_s: f64,
        /// At how many seconds since the beginning Claude Code is stopped, whatever it does, and goes on in another process.
        #[serde(default)]
        cuts_s: Vec<f64>,
        /// So many facts that nobody could guess are said at the beginning. After each cut and at the end somebody asks for
        /// them, in a copy of the session, so that asking reminds it of nothing.
        #[serde(default)]
        facts: u32,
        /// How many pieces at most. Nothing: as many as there is time for.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pieces: Option<u32>,
    },
}

impl Workload {
    /// What all the arms have in common, if this is about Claude Code.
    pub fn claude(&self) -> Option<&Claude> {
        match self {
            Self::Claude { claude, .. } | Self::Long { claude, .. } => Some(claude),
            _ => None,
        }
    }

    /// The scenario of our provider for a program that is not Claude Code but starts it.
    pub fn simulate(&self) -> Option<&PathBuf> {
        match self {
            Self::Command { simulate, .. } | Self::Probe { simulate, .. } => simulate.as_ref(),
            _ => None,
        }
    }

    /// The tasks that Claude Code gets.
    pub fn tasks(&self) -> &[TaskId] {
        match self {
            Self::Claude { tasks, .. } | Self::Long { tasks, .. } => tasks,
            _ => &[],
        }
    }
}

fn one_copy() -> Vec<u32> {
    vec![1]
}

/// How Claude Code is set up. In an arm, only what changes.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Claude {
    /// Which program. By default, the `claude` in the `PATH`.
    pub program: Option<PathBuf>,
    /// The model, by its whole name: a short one can mean another model tomorrow.
    pub model: Option<String>,
    /// The effort.
    pub effort: Option<String>,
    /// How it is started.
    pub mode: Option<Mode>,
    /// The mode of its permissions.
    pub permission_mode: Option<String>,
    /// Which of the files with settings it reads: `user`, `project`, `local`.
    pub setting_sources: Option<Vec<String>>,
    /// More settings, that win over those files.
    pub settings: Option<serde_json::Value>,
    /// Text to add to its instructions.
    pub append_system_prompt: Option<String>,
    /// A file with the MCP servers that it gets, and no others.
    pub mcp_config: Option<PathBuf>,
    /// Which of its own tools it gets. All of them if nobody says.
    pub tools: Option<Vec<String>>,
    /// Files to put into the copy of the task before it starts, from where the experiment is: `CLAUDE.md = "…"`.
    pub files: BTreeMap<String, PathBuf>,
    /// More arguments, as they are.
    pub arguments: Vec<String>,
    /// The simulated provider and the scenario that it plays. Then the results are `simulated`, and nobody pays.
    pub simulate: Option<PathBuf>,
    /// What was said before the task. Nothing: the task is the first thing of a new session.
    pub session: Option<Session>,
    /// The Agent SDK that somebody has installed, for the mode `sdk`.
    pub sdk: Option<Sdk>,
    /// In a workload of kind `long`, whether all the pieces are in one conversation.
    pub conversation: Option<Conversation>,
    /// In a workload of kind `long`, whether one process gets all the pieces.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub process: Option<Process>,
    /// The plugins that the session has: folders, from where the experiment is, that nobody installs. `@NAME` is the one
    /// of `plugins` in `lab.toml` that is called so, and `@*` are all of them. With `[]` it has none. Those that Claude
    /// Code brings are always there. If somebody says it, a run only counts if the session had exactly these.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugins: Option<Vec<PathBuf>>,
    /// The terminal or the multiplexer that shows it, only with the mode `interactive`. Nothing: a terminal of ours, that
    /// draws nothing.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub terminal: Option<Terminal>,
}

/// Where a person would see Claude Code work.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Terminal {
    /// <https://ghostty.org>
    Ghostty,
    /// <https://rioterm.com>
    Rio,
    /// The one of Kai Wen Cui, <https://web.stanford.edu/~kaicui/projects/tern/>.
    Tern,
    /// The one of Stencil, <https://github.com/stencil-hq/tern>. It has nothing to do with the other one.
    TernStencil,
    /// <https://alacritty.org>
    Alacritty,
    /// The one that comes with a Mac.
    AppleTerminal,
    /// tmux, in a terminal of ours that draws nothing.
    Tmux,
    /// Zellij, in a terminal of ours that draws nothing.
    Zellij,
}

impl Terminal {
    /// How it is said.
    pub fn name(self) -> &'static str {
        match self {
            Self::Ghostty => "ghostty",
            Self::Rio => "rio",
            Self::Tern => "tern",
            Self::TernStencil => "tern-stencil",
            Self::Alacritty => "alacritty",
            Self::AppleTerminal => "apple-terminal",
            Self::Tmux => "tmux",
            Self::Zellij => "zellij",
        }
    }

    /// Whether it opens a window, that takes the keyboard and needs a screen.
    pub fn has_window(self) -> bool {
        !matches!(self, Self::Tmux | Self::Zellij)
    }
}

/// The official Agent SDK for TypeScript, that somebody has installed: nobody here installs anything.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sdk {
    /// The folder with its `node_modules`, from where the experiment is.
    pub folder: PathBuf,
    /// Exactly which version. With another one nothing runs.
    pub version: String,
}

/// Which conversation the pieces of a long session are in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Conversation {
    /// All of them in the same one.
    #[default]
    One,
    /// Each piece begins another one, in another process. What gets worse with the time of the machine or of the service
    /// gets worse here too, and what gets worse with the conversation does not.
    Each,
}

/// Which process the pieces of a long session go to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Process {
    /// One that stays, and gets each piece as a message.
    #[default]
    One,
    /// A new one for each piece. If the conversation is one, it takes it up with `--resume`.
    Each,
}

/// What was said before the task, to compare a new session with one that goes on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Session {
    /// The files with what is said, one turn each, from where the experiment is. The clock does not run yet.
    pub before: Vec<PathBuf>,
    /// How the task comes after them.
    pub then: Then,
    /// So many facts that nobody could guess go into the first of those turns. After the work was checked somebody asks
    /// for them, and `facts_right_ratio` is how many came back.
    #[serde(default)]
    pub facts: u32,
    /// How many of those facts change in the last of the turns. What is right is how they are then, and
    /// `facts_stale_ratio` says for how many of them the old value came back.
    #[serde(default)]
    pub changed: u32,
}

/// How a task comes after what was said before.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Then {
    /// In another session, that only finds what is in the folder.
    Fresh,
    /// In the same session, that another process takes up.
    Resume,
    /// The same, once the conversation has been summarised.
    Compact,
}

/// How Claude Code is started.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// `claude -p` that prints each thing that happens, as JSON: `stream-json`.
    #[default]
    Headless,
    /// `claude -p` that only prints the answer at its end, into a file: `text`. What happens is only known from our hooks
    /// and the telemetry.
    Text,
    /// The same with one JSON object at the end: `json`.
    Json,
    /// In a terminal that we make for it, as a person would see it.
    Interactive,
    /// Through the official Agent SDK, that starts the same Claude Code. `sdk` says where it is.
    Sdk,
}

impl Mode {
    /// Whether it prints each thing that happens.
    pub fn has_stream(self) -> bool {
        matches!(self, Self::Headless | Self::Sdk)
    }
}

/// What is looked at.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Metrics {
    /// What decides, by its name in `docs/metrics.md`: `tvc_ms` for a whole task.
    pub primary: String,
    /// What is shown next to it.
    #[serde(default)]
    pub secondary: Vec<String>,
    /// Whether more of the primary one is better. By default its unit says it.
    #[serde(default)]
    pub more_is_better: Option<bool>,
}

/// What would convince us. Fixed before the first run.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Decision {
    /// How much better the primary metric has to be to be worth keeping the change, as a part of the baseline. The whole
    /// interval has to be beyond it. It is not a goal, and nobody chooses one for you: with 0 any improvement that is
    /// sure is enough, but then what changes nothing is never refused, because no number of runs shows a zero.
    pub min_improvement: f64,
    /// How much worse the rate of accepted work may be, as a difference of rates, before we call it worse.
    pub quality_margin: f64,
    /// How much more an accepted task may cost: 1.1 is 10% more.
    pub max_cost_ratio: f64,
    /// How sure the intervals are.
    pub confidence: f64,
    /// Checks that no run of the new arm may fail if the baseline passes them: security, integrity.
    pub critical_checks: Vec<String>,
    /// Whether somebody has to look at what both arms made, without knowing whose it is, before anything is decided:
    /// `cc-prompt review`. Checks do not see all that is wrong with a piece of work.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub review: bool,
    /// What whoever reviews judges by: a word, or a word and what it means, `correct: it does what was asked`. Each one
    /// gets a score for each work. Without any they are [`CRITERIA`].
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub criteria: Vec<String>,
}

/// What a review judges by if its experiment says nothing else.
pub const CRITERIA: [&str; 4] = [
    "correct: it does what was asked, and breaks nothing",
    "complete: nothing that was asked is missing",
    "clear: easy to read, and to change later",
    "no more: nothing is there that nobody asked for",
];

impl Decision {
    /// What whoever reviews judges by.
    pub fn criteria(&self) -> Vec<String> {
        if self.criteria.is_empty() { CRITERIA.map(str::to_owned).into() } else { self.criteria.clone() }
    }
}

impl Default for Decision {
    fn default() -> Self {
        Self {
            min_improvement: 0.0,
            quality_margin: 0.05,
            max_cost_ratio: 1.10,
            confidence: 0.95,
            critical_checks: Vec::new(),
            review: false,
            criteria: Vec::new(),
        }
    }
}

/// How many times, in which order and for how long.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Schedule {
    /// How many blocks. In each block every arm runs once with every task, in an order that is drawn for it. So what
    /// changes slowly, such as the load of the provider, changes for all the arms.
    pub blocks: u32,
    /// Runs at the beginning that are thrown away, to warm up.
    pub warmup: u32,
    /// Whether the caches have something, or both, one after another. A cold run gets caches of its own, that are empty.
    /// Nobody empties yours.
    pub cache: Vec<Cache>,
    /// The time that each run has. A run that takes longer has failed.
    pub timeout_s: f64,
    /// What the order is drawn from. The same number gives the same order.
    pub seed: u64,
    /// How long to rest between runs, for the machine to cool down.
    pub rest_s: f64,
    /// Stop when this many runs in a row fail for something that is not their work: the service, or a full machine.
    pub stop_after_failures: u32,
}

impl Default for Schedule {
    fn default() -> Self {
        Self {
            blocks: 10,
            warmup: 0,
            cache: vec![Cache::Warm],
            timeout_s: 3600.0,
            seed: 1,
            rest_s: 0.0,
            stop_after_failures: 3,
        }
    }
}

/// One of the things that are compared.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Arm {
    /// Its name in the tables.
    pub name: String,
    /// What it is for.
    pub role: Role,
    /// What it says that each `{name}` of a command is.
    pub vars: BTreeMap<String, String>,
    /// Variables of the environment.
    pub env: BTreeMap<String, String>,
    /// What changes of Claude Code.
    pub claude: Claude,
    /// When Claude Code is killed in the middle of its task, to go on in another process. Only for the kind `claude`:
    /// `cuts = [{ file = "ledger.log", lines = 60 }]`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub cuts: Vec<CutAt>,
    /// It only runs if somebody asks for it by its name, with `--with` or `--only`: it wants more memory or time than most
    /// have. A combination of factors is so if one of its levels is.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub if_asked: bool,
    /// What this arm puts within reach of Claude Code, that is free to use it or not: the name of a program,
    /// `mcp__SERVER` for a server of its `mcp_config`, or `tool:NAME` for a tool that Claude Code itself brings. It has to
    /// be there before anything runs, and each run says how often it was used. Only for the kind `claude`:
    /// `offers = ["cc-cache"]`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub offers: Vec<String>,
}

/// A moment of the work, and not of the clock: when a file of the copy has so many lines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CutAt {
    /// Which file, from the folder where Claude Code works. It only grows: a run where it gets shorter is not valid.
    pub file: PathBuf,
    /// How many whole lines it has to have.
    pub lines: u64,
}

/// What an arm is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    /// What the others are compared with. A: a standard installation with hardly any configuration.
    Baseline,
    /// B: how things are here today.
    Current,
    /// C: what somebody proposes.
    #[default]
    Candidate,
}

/// Something that changes in a factorial design, such as the shell.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Factor {
    /// Its name, such as `shell`.
    pub name: String,
    /// What it can be. The first one is the usual one. Each is an arm that only says what it changes.
    pub levels: Vec<Arm>,
}

impl Experiment {
    /// What the others are compared with.
    pub fn baseline(&self) -> Option<&Arm> {
        self.arms.iter().find(|arm| arm.role == Role::Baseline)
    }

    /// What may be different between two arms, by its name in an [`Environment`](crate::environment::Environment),
    /// because that is what an arm is, and what `varies` says. Two runs of one arm with one task may only differ in
    /// what `varies` says. Whoever runs, reports or decides asks here, so that all of them leave out the same runs.
    pub fn may_differ(&self) -> Vec<&str> {
        let mut all: Vec<&str> = self.varies.iter().map(String::as_str).collect();
        // Each arm is a configuration, or a program.
        all.extend(["claude.configuration", "program"]);
        let common = self.workload.claude().cloned().unwrap_or_default();
        let levels = self.factors.iter().flat_map(|factor| &factor.levels);
        let setups: Vec<Claude> = self.arms.iter().chain(levels).map(|arm| common.with(&arm.claude)).collect();
        let differ = |same: fn(&Claude, &Claude) -> bool| setups.iter().any(|setup| !same(setup, &setups[0]));
        if differ(|one, other| one.mode == other.mode) {
            all.push("claude.mode");
        }
        if differ(|one, other| one.permission_mode == other.permission_mode) {
            all.push("claude.permission_mode");
        }
        if differ(|one, other| one.program == other.program) {
            all.push("claude.version");
        }
        if differ(|one, other| one.plugins == other.plugins) {
            all.push("claude.plugins");
        }
        if differ(|one, other| one.terminal == other.terminal) {
            all.push("claude.terminal");
        }
        all
    }

    fn of_rules(&self, problems: &mut Vec<String>) {
        if !self.rules.is_empty() && !matches!(self.workload, Workload::Claude { .. }) {
            problems.push("`rule` is only for the kind claude".to_owned());
        }
        let mut seen = BTreeSet::new();
        for Rule { name, command } in &self.rules {
            if name.trim().is_empty() {
                problems.push("a rule has no name".to_owned());
            }
            if !seen.insert(name) {
                problems.push(format!("two rules are called `{name}`"));
            }
            if command.first().is_none_or(|program| program.trim().is_empty()) {
                problems.push(format!("the rule `{name}` has no command"));
            }
            for word in command.iter().flat_map(|word| names_in(word)) {
                if ![Rule::EXPERIMENT, Rule::START, Rule::ANSWER].contains(&word) {
                    problems.push(format!("nobody says what `{{{word}}}` is in the rule `{name}`"));
                }
            }
        }
    }

    /// Why it cannot run as it is written. Nothing if it can.
    pub fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        let mut say = |wrong: bool, what: String| {
            if wrong {
                problems.push(what);
            }
        };
        let blank = |text: &str| text.trim().is_empty();
        say(!self.id.as_str().starts_with("EXP-"), format!("the id is `{}`, and they are like EXP-0001", self.id));
        for (name, text) in [
            ("title", &self.title),
            ("hypothesis", &self.hypothesis),
            ("owner", &self.owner),
            ("rollback", &self.rollback),
            ("metrics.primary", &self.metrics.primary),
        ] {
            say(blank(text), format!("`{name}` is empty"));
        }

        // Either somebody writes the arms, or the factors make them.
        if self.factors.is_empty() {
            let baselines = self.arms.iter().filter(|arm| arm.role == Role::Baseline).count();
            say(baselines != 1, format!("one arm has to be the baseline, and there are {baselines}"));
            say(self.arms.len() < 2, "there is nothing to compare the baseline with".to_owned());
            let asked = self.baseline().is_some_and(|arm| arm.if_asked);
            say(asked, "the baseline always runs, so it cannot have `if_asked`".to_owned());
        } else {
            say(!self.arms.is_empty(), "with factors nobody writes the arms: they are the combinations".to_owned());
            for factor in &self.factors {
                say(factor.levels.len() < 2, format!("the factor `{}` needs two levels", factor.name));
                let asked = factor.levels.first().is_some_and(|level| level.if_asked);
                say(asked, format!("the first level of `{}` always runs, so it cannot have `if_asked`", factor.name));
            }
        }
        let named = self.arms.iter().chain(self.factors.iter().flat_map(|factor| &factor.levels));
        say(named.clone().any(|arm| blank(&arm.name)), "an arm has no name".to_owned());
        for names in std::iter::once(&self.arms).chain(self.factors.iter().map(|factor| &factor.levels)) {
            let mut seen = BTreeSet::new();
            for arm in names {
                say(!seen.insert(&arm.name), format!("two arms are called `{}`", arm.name));
            }
        }

        let schedule = &self.schedule;
        say(schedule.blocks == 0, "without blocks nothing runs".to_owned());
        say(schedule.cache.is_empty(), "`schedule.cache` is empty, and it is cold, warm or both".to_owned());
        say(!positive(schedule.timeout_s), "`schedule.timeout_s` has to be more than nothing".to_owned());
        say(
            schedule.rest_s != 0.0 && !positive(schedule.rest_s),
            "`schedule.rest_s` cannot be less than nothing".to_owned(),
        );

        let decision = &self.decision;
        say(!(0.5..1.0).contains(&decision.confidence), "`decision.confidence` goes from 0.5 to 1".to_owned());
        say(!(0.0..1.0).contains(&decision.min_improvement), "`decision.min_improvement` goes from 0 to 1".to_owned());
        say(!(0.0..1.0).contains(&decision.quality_margin), "`decision.quality_margin` goes from 0 to 1".to_owned());
        say(!positive(decision.max_cost_ratio), "`decision.max_cost_ratio` has to be more than nothing".to_owned());

        match &self.workload {
            Workload::Command { command, prepare, .. } => {
                say(command.is_empty(), "the command is empty".to_owned());
                self.unknown_names(command.iter().chain(prepare), &mut problems);
            }
            Workload::Probe { command, prepare, select, needs, .. } => {
                say(command.is_empty(), "the command is empty".to_owned());
                let words = command.iter().chain(prepare).chain(select.values()).chain(needs);
                self.unknown_names(words, &mut problems);
            }
            Workload::Load { command, copies } => {
                say(command.is_empty(), "the command is empty".to_owned());
                say(copies.is_empty() || copies.contains(&0), "`copies` says how many at once, from 1".to_owned());
                self.unknown_names(command.iter(), &mut problems);
            }
            Workload::Claude { tasks, claude, copies, send_back } => {
                say(tasks.is_empty(), "there is no task".to_owned());
                say(copies.is_empty() || copies.contains(&0), "`copies` says how many at once, from 1".to_owned());
                say(
                    *send_back > 100,
                    "`send_back` is how many times at most, and more than 100 is a mistake".to_owned(),
                );
                self.of_claude(claude, &mut problems);
                self.of_cuts(claude, &mut problems);
            }
            Workload::Long { tasks, claude, for_s, cuts_s, pieces, .. } => {
                say(*pieces == Some(0), "`pieces` is how many at most, from 1".to_owned());
                say(tasks.is_empty(), "there is no task".to_owned());
                say(!positive(*for_s), "`for_s` has to be more than nothing".to_owned());
                let good = |cut: &f64| positive(*cut) && cut < for_s;
                say(!cuts_s.iter().all(good), "each of `cuts_s` is between the beginning and `for_s`".to_owned());
                say(schedule.warmup > 0, "a long session warms up by itself: `schedule.warmup` is 0".to_owned());
                say(!cuts_s.is_sorted(), "`cuts_s` goes from the first one to the last one".to_owned());
                let setups = self.setups().map(|arm| claude.with(&arm.claude)).chain([claude.clone()]);
                for one in setups {
                    say(
                        one.mode.unwrap_or_default() != Mode::Headless,
                        "a long session is headless: nobody can go on with another one after a cut".to_owned(),
                    );
                    say(one.session.is_some(), "a long session has its own beginning, and no `session`".to_owned());
                    say(
                        one.conversation == Some(Conversation::Each) && one.process == Some(Process::One),
                        "another conversation is another process: `conversation` is each, and `process` is one"
                            .to_owned(),
                    );
                }
                problems.dedup();
                self.of_claude(claude, &mut problems);
            }
        }
        self.of_rules(&mut problems);
        if !matches!(self.workload, Workload::Claude { .. }) {
            for arm in self.setups() {
                for (field, is_there) in [("cuts", !arm.cuts.is_empty()), ("offers", !arm.offers.is_empty())] {
                    if is_there {
                        problems.push(format!("the arm `{}` has `{field}`, which are for the kind claude", arm.name));
                    }
                }
            }
            if self.decision.review {
                problems
                    .push("`decision.review` is for the kind claude: nothing else leaves work to look at".to_owned());
            }
        }
        let criteria = &self.decision.criteria;
        if !criteria.is_empty() && !self.decision.review {
            problems.push("`decision.criteria` are for a review, and there is no `review = true`".to_owned());
        }
        let different: BTreeSet<&str> = criteria.iter().map(|one| one.trim()).collect();
        if different.contains("") || different.len() < criteria.len() {
            problems.push("one of `decision.criteria` is empty or is there twice".to_owned());
        }
        for arm in self.setups() {
            for one in arm.offers.iter().filter(|one| !is_one_word(one.strip_prefix(TOOL).unwrap_or(one))) {
                problems.push(format!("the arm `{}` offers `{one}`, and that is no name of a program", arm.name));
            }
        }
        problems
    }

    /// The files whose lines say when to cut, of all the arms. Every arm is watched in the same way, also those that
    /// nobody interrupts.
    pub fn watched(&self) -> BTreeSet<&PathBuf> {
        self.setups().flat_map(|arm| &arm.cuts).map(|cut| &cut.file).collect()
    }

    /// What is wrong with when Claude Code is killed.
    fn of_cuts(&self, common: &Claude, problems: &mut Vec<String>) {
        if self.watched().is_empty() {
            return;
        }
        for arm in self.setups() {
            let name = &arm.name;
            let mut last: BTreeMap<&PathBuf, u64> = BTreeMap::new();
            for cut in &arm.cuts {
                let inside = |part: std::path::Component<'_>| matches!(part, std::path::Component::Normal(_));
                if cut.file.as_os_str().is_empty() || !cut.file.components().all(inside) {
                    let file = cut.file.display();
                    problems
                        .push(format!("the arm `{name}` cuts by `{file}`, and it has to be a file inside of the copy"));
                }
                if cut.lines <= last.insert(&cut.file, cut.lines).unwrap_or(0) {
                    problems
                        .push(format!("the `cuts` of the arm `{name}` go from the first one to the last one, from 1"));
                }
            }
            let whole = common.with(&arm.claude);
            if whole.mode.unwrap_or_default() != Mode::Headless {
                problems.push(format!("the arm `{name}` is not headless, and only a headless one can be cut"));
            }
            if whole.session.is_some() {
                problems.push(format!("the arm `{name}` has a `session`, and that and `cuts` do not go together"));
            }
        }
    }

    /// The arms, or the levels of the factors that make them.
    fn setups(&self) -> impl Iterator<Item = &Arm> {
        self.arms.iter().chain(self.factors.iter().flat_map(|factor| &factor.levels))
    }

    /// What is wrong with how Claude Code is set up.
    fn of_claude(&self, common: &Claude, problems: &mut Vec<String>) {
        common.problems("workload.claude", problems);
        for arm in self.setups() {
            arm.claude.problems(&arm.name, problems);
        }
        let pinned = |field: fn(&Claude) -> bool| field(common) || self.setups().all(|arm| field(&arm.claude));
        if !pinned(|claude| claude.model.is_some()) {
            problems.push("nobody says which model, and it has to be the same everywhere".to_owned());
        }
        if !pinned(|claude| claude.effort.is_some()) {
            problems.push("nobody says which effort, and it has to be the same everywhere".to_owned());
        }
        for arm in self.setups() {
            let whole = common.with(&arm.claude);
            if whole.mode == Some(Mode::Sdk) && whole.sdk.is_none() {
                problems.push(format!("the arm `{}` has the mode sdk, and `sdk` does not say where it is", arm.name));
            }
            if whole.conversation.is_some() && !matches!(self.workload, Workload::Long { .. }) {
                problems.push(format!("the arm `{}` has a `conversation`, which is for the kind long", arm.name));
            }
            if whole.process.is_some() && !matches!(self.workload, Workload::Long { .. }) {
                problems.push(format!("the arm `{}` has a `process`, which is for the kind long", arm.name));
            }
            if let Some(terminal) = whole.terminal {
                let name = terminal.name();
                if !matches!(self.workload, Workload::Claude { .. }) {
                    problems
                        .push(format!("the arm `{}` has the terminal {name}, which is for the kind claude", arm.name));
                } else if whole.mode != Some(Mode::Interactive) {
                    problems.push(format!(
                        "the arm `{}` has the terminal {name}, and only the mode interactive runs in a terminal",
                        arm.name
                    ));
                }
            }
            if whole.plugins.is_some() {
                if !whole.mode.unwrap_or_default().has_stream() {
                    problems.push(format!(
                        "the arm `{}` has `plugins`, and only the modes headless and sdk say which ones a session had",
                        arm.name
                    ));
                }
                let by_hand = |word: &&String| word.starts_with("--plugin-dir") || word.starts_with("--plugin-url");
                if let Some(word) = whole.arguments.iter().find(by_hand) {
                    problems.push(format!("the arm `{}` has `plugins`, and {word} by hand too", arm.name));
                }
            }
        }
    }

    /// Names in a command that some arm does not say what they are.
    fn unknown_names<'a>(&self, words: impl Iterator<Item = &'a String>, problems: &mut Vec<String>) {
        let names: BTreeSet<_> = words.flat_map(|word| names_in(word)).collect();
        for name in names {
            for arm in self.arms.iter().filter(|arm| !arm.vars.contains_key(name)) {
                problems.push(format!("the arm `{}` does not say what `{{{name}}}` is", arm.name));
            }
            let somebody = |factor: &Factor| factor.levels.iter().all(|level| level.vars.contains_key(name));
            if !self.factors.is_empty() && !self.factors.iter().any(somebody) {
                problems.push(format!("no factor says what `{{{name}}}` is in all its levels"));
            }
        }
    }
}

impl Claude {
    /// This, with what `change` says in its place.
    pub fn with(&self, change: &Self) -> Self {
        fn either<T: Clone>(new: &Option<T>, old: &Option<T>) -> Option<T> {
            new.as_ref().or(old.as_ref()).cloned()
        }
        Self {
            program: either(&change.program, &self.program),
            model: either(&change.model, &self.model),
            effort: either(&change.effort, &self.effort),
            mode: either(&change.mode, &self.mode),
            permission_mode: either(&change.permission_mode, &self.permission_mode),
            setting_sources: either(&change.setting_sources, &self.setting_sources),
            settings: either(&change.settings, &self.settings),
            append_system_prompt: either(&change.append_system_prompt, &self.append_system_prompt),
            mcp_config: either(&change.mcp_config, &self.mcp_config),
            tools: either(&change.tools, &self.tools),
            files: self.files.iter().chain(&change.files).map(|(name, file)| (name.clone(), file.clone())).collect(),
            arguments: self.arguments.iter().chain(&change.arguments).cloned().collect(),
            simulate: either(&change.simulate, &self.simulate),
            session: either(&change.session, &self.session),
            sdk: either(&change.sdk, &self.sdk),
            conversation: either(&change.conversation, &self.conversation),
            process: either(&change.process, &self.process),
            plugins: either(&change.plugins, &self.plugins),
            terminal: either(&change.terminal, &self.terminal),
        }
    }

    /// What the rules of the lab do not allow, whoever asks for it.
    fn problems(&self, whose: &str, problems: &mut Vec<String>) {
        let fast = |settings: &serde_json::Value| settings.get("fastMode").is_some_and(|value| value != false);
        if self.settings.as_ref().is_some_and(fast) {
            problems.push(format!("`{whose}` turns fast mode on, and here it is always off"));
        }
        if self.session.as_ref().is_some_and(|session| session.before.is_empty()) {
            problems.push(format!("`{whose}` has a session where nothing is said before the task"));
        }
        if let Some(session) = self.session.as_ref().filter(|session| session.changed > 0) {
            if session.changed > session.facts {
                problems.push(format!("`{whose}` has {} facts, and {} change", session.facts, session.changed));
            }
            if session.before.len() < 2 {
                problems.push(format!("`{whose}` has facts that change later, and nothing is said later"));
            }
        }
        // `opus` is whatever is the latest one that day.
        if let Some(model) = self.model.as_ref().filter(|model| !model.contains('-')) {
            problems
                .push(format!("`{whose}` says `{model}`, which can be another model tomorrow: write its whole name"));
        }
        for argument in &self.arguments {
            let name = argument.split('=').next().unwrap_or_default();
            // With a limit of its own, the dear runs of an arm would be stopped and not count.
            if [
                "--model",
                "--effort",
                "--output-format",
                "--session-id",
                "--settings",
                "--fallback-model",
                "--max-budget-usd",
            ]
            .contains(&name)
            {
                problems
                    .push(format!("`{whose}` passes {name} by hand, and the harness has to know it: use its field"));
            }
        }
    }
}

/// Whether it can be the name of a program or of a server, as somebody writes it in a command.
/// How an offer begins that is a tool of Claude Code itself, such as `tool:Grep`. A program can have the same name.
pub const TOOL: &str = "tool:";

fn is_one_word(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|one| one.is_ascii_alphanumeric() || "_-.".contains(one))
}

/// Whether it is more than nothing and less than everything. TOML can write `nan` and `inf`.
pub(crate) fn positive(number: f64) -> bool {
    number.is_finite() && number > 0.0
}

/// The names between braces in a word of a command.
fn names_in(word: &str) -> impl Iterator<Item = &str> {
    word.split('{').skip(1).filter_map(|rest| {
        let name = rest.split_once('}')?.0;
        let fine = !name.is_empty() && name.chars().all(|one| one.is_ascii_alphanumeric() || one == '_' || one == '-');
        fine.then_some(name)
    })
}

/// The same command with what each `{name}` is. What nobody knows stays as it was.
pub fn fill(command: &[String], vars: &BTreeMap<String, String>) -> Vec<String> {
    command
        .iter()
        .map(|word| {
            let mut filled = String::with_capacity(word.len());
            let mut rest = word.as_str();
            // From left to right, and never inside of what was just put there.
            while let Some(open) = rest.find('{') {
                filled.push_str(&rest[..open]);
                let known = rest[open + 1..].split_once('}').and_then(|(name, after)| Some((vars.get(name)?, after)));
                rest = match known {
                    Some((value, after)) => {
                        filled.push_str(value);
                        after
                    }
                    None => {
                        filled.push('{');
                        &rest[open + 1..]
                    }
                };
            }
            filled + rest
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_has_a_name_and_a_command_that_can_be_filled() {
        let with = |workload: &str, rules: &str| {
            let arms = "[[arm]]\nname = 'A'\nrole = 'baseline'\n[[arm]]\nname = 'C'";
            experiment(&format!("[workload]\n{workload}\n{arms}\n{rules}")).problems()
        };
        let claude = "kind = 'claude'\ntasks = ['EP-01']\nclaude = { model = 'claude-opus-5-6', effort = 'medium' }";
        let rule = |name: &str, command: &str| format!("[[rule]]\nname = '{name}'\ncommand = {command}\n");
        let fine = rule("tested", "['python3', '{experiment}/look.py', '{start}', '{answer}']");
        assert_eq!(with(claude, &fine), Vec::<String>::new());
        assert!(with(claude, &(fine.clone() + &fine))[0].contains("two rules are called"));
        assert!(with(claude, &rule("", "['true']"))[0].contains("no name"));
        assert!(with(claude, &rule("a", "[]"))[0].contains("no command"));
        assert!(with(claude, &rule("a", "['test', '{begin}']"))[0].contains("`{begin}`"));
        assert!(with("kind = 'command'\ncommand = ['true']", &fine)[0].contains("for the kind claude"));
    }

    fn experiment(rest: &str) -> Experiment {
        let head = r#"
            id = "EXP-0001"
            title = "t"
            line = "prompts"
            hypothesis = "h"
            impact = "high"
            owner = "o"
            rollback = "r"
            metrics = { primary = "tvc_ms" }
        "#;
        toml::from_str(&format!("{head}\n{rest}")).unwrap()
    }

    #[test]
    fn a_task_for_claude_has_to_say_model_and_effort() {
        let text = |claude: &str| {
            format!(
                r#"
                [workload]
                kind = "claude"
                tasks = ["EP-01"]
                claude = {{ {claude} }}
                [[arm]]
                name = "A"
                role = "baseline"
                [[arm]]
                name = "C"
                claude = {{ append_system_prompt = "Be brief." }}
                "#
            )
        };
        let fine = experiment(&text(r#"model = "claude-opus-5-6", effort = "medium""#));
        assert_eq!(fine.problems(), Vec::<String>::new());
        assert_eq!(experiment(&text("")).problems().len(), 2);
        let short = experiment(&text(r#"model = "opus", effort = "medium""#)).problems();
        assert!(short[0].contains("another model tomorrow"), "{short:?}");
    }

    #[test]
    fn what_an_arm_offers_is_the_name_of_something() {
        let with = |workload: &str, offers: &str| {
            experiment(&format!(
                "[workload]\n{workload}\n[[arm]]\nname = 'A'\nrole = 'baseline'\n[[arm]]\nname = 'C'\noffers = {offers}"
            ))
            .problems()
        };
        let claude = "kind = 'claude'\ntasks = ['EP-01']\nclaude = { model = 'claude-opus-5-6', effort = 'medium' }";
        assert_eq!(with(claude, "['cc-cache', 'mcp__code', 'tool:Grep']"), Vec::<String>::new());
        for wrong in ["['']", "['cc-cache run']", "['/usr/bin/cc-cache']", "['tool:']"] {
            assert!(with(claude, wrong)[0].contains("no name of a program"), "{wrong}");
        }
        assert!(with("kind = 'command'\ncommand = ['true']", "['cc-cache']")[0].contains("for the kind claude"));
    }

    #[test]
    fn a_long_session_has_an_end_and_its_cuts_are_inside() {
        let text = |rest: &str, claude: &str| {
            format!(
                r#"
                [workload]
                kind = "long"
                tasks = ["EP-01"]
                {rest}
                claude = {{ model = "claude-opus-5-6", effort = "medium" }}
                [[arm]]
                name = "A"
                role = "baseline"
                [[arm]]
                name = "C"
                claude = {{ {claude} }}
                "#
            )
        };
        let each = r#"conversation = "each""#;
        let good = experiment(&text("for_s = 60\ncuts_s = [10, 20.5]\nfacts = 5", each));
        assert_eq!(good.problems(), Vec::<String>::new());
        assert_eq!(good.workload.tasks().len(), 1);
        for (rest, claude, wrong) in [
            ("for_s = 0", each, "`for_s`"),
            ("for_s = 60\ncuts_s = [70]", each, "between the beginning"),
            ("for_s = 60\ncuts_s = [20, 10]", each, "from the first one"),
            ("for_s = 60", r#"mode = "interactive""#, "headless"),
            ("for_s = 60", r#"mode = "text""#, "headless"),
            ("for_s = 60\npieces = 0", each, "from 1"),
            ("for_s = 60", r#"conversation = "each", process = "one""#, "another process"),
        ] {
            let problems = experiment(&text(rest, claude)).problems();
            assert!(problems.len() == 1 && problems[0].contains(wrong), "{problems:?}");
        }
    }

    #[test]
    fn a_cut_is_by_the_lines_of_a_file_of_the_copy() {
        let text = |kind: &str, claude: &str, cuts: &str| {
            format!(
                r#"
                decision = {{ review = {} }}
                [workload]
                {kind}
                tasks = ["EP-09"]
                claude = {{ model = "claude-opus-5-6", effort = "medium" {claude} }}
                [[arm]]
                name = "A"
                role = "baseline"
                [[arm]]
                name = "C"
                cuts = {cuts}
                "#,
                kind.contains("claude")
            )
        };
        let whole = "kind = \"claude\"";
        let two = "[{ file = \"shop/ledger.log\", lines = 60 }, { file = \"shop/ledger.log\", lines = 160 }]";
        let good = experiment(&text(whole, "", two));
        assert_eq!(good.problems(), Vec::<String>::new());
        assert_eq!(good.arms[1].cuts[1], CutAt { file: "shop/ledger.log".into(), lines: 160 });
        assert_eq!(good.watched().len(), 1);
        for (kind, claude, cuts, wrong) in [
            (whole, "", "[{ file = \"a\", lines = 0 }]", "from 1"),
            (whole, "", "[{ file = \"a\", lines = 9 }, { file = \"a\", lines = 9 }]", "from the first one"),
            (whole, "", "[{ file = \"../a\", lines = 1 }]", "inside of the copy"),
            (whole, "", "[{ file = \"/a\", lines = 1 }]", "inside of the copy"),
            ("kind = \"long\"\nfor_s = 60", "", "[{ file = \"a\", lines = 1 }]", "for the kind claude"),
        ] {
            let problems = experiment(&text(kind, claude, cuts)).problems();
            assert!(problems.len() == 1 && problems[0].contains(wrong), "{problems:?}");
        }
        // The arm that nobody cuts has to be like the other one.
        let shown = experiment(&text(whole, ", mode = \"interactive\"", two)).problems();
        assert!(shown.len() == 2 && shown[0].contains("not headless"), "{shown:?}");
        // What an arm of before says is written as before: its text is in fingerprints.
        let plain =
            serde_json::to_string(&Arm::default()).unwrap() + &serde_json::to_string(&Decision::default()).unwrap();
        assert!(
            !plain.contains("cuts")
                && !plain.contains("review")
                && !plain.contains("criteria")
                && !plain.contains("asked"),
            "{plain}"
        );
    }

    #[test]
    fn a_review_has_its_criteria_or_ours() {
        let one = |decision: &str| {
            experiment(&format!(
                "decision = {{ {decision} }}\n[workload]\nkind = \"claude\"\ntasks = [\"EP-01\"]\n\
                 claude = {{ model = \"claude-opus-5-6\", effort = \"low\" }}\n\
                 [[arm]]\nname = \"A\"\nrole = \"baseline\"\n[[arm]]\nname = \"C\"\n"
            ))
        };
        assert_eq!(one("review = true").decision.criteria(), CRITERIA);
        let own = one("review = true, criteria = [\"safe\", \"short\"]");
        assert_eq!(
            (own.problems(), own.decision.criteria()),
            (Vec::new(), vec!["safe".to_owned(), "short".to_owned()])
        );
        for (decision, wrong) in [
            ("criteria = [\"safe\"]", "for a review"),
            ("review = true, criteria = [\"safe\", \"safe \"]", "twice"),
            ("review = true, criteria = [\" \"]", "empty"),
        ] {
            let problems = one(decision).problems();
            assert!(problems.len() == 1 && problems[0].contains(wrong), "{problems:?}");
        }
    }

    #[test]
    fn the_sdk_has_to_be_somewhere_and_a_piece_belongs_to_a_long_session() {
        let one = |claude: &str| {
            let head = "[workload]\nkind = \"claude\"\ntasks = [\"EP-01\"]\n\
                        claude = { model = \"claude-opus-5-6\", effort = \"low\" }\n\
                        [[arm]]\nname = \"A\"\nrole = \"baseline\"\n[[arm]]\nname = \"C\"\n";
            experiment(&format!("{head}claude = {{ {claude} }}")).problems()
        };
        assert_eq!(one(r#"mode = "sdk", sdk = { folder = "x", version = "0.3.358" }"#), Vec::<String>::new());
        assert!(one(r#"mode = "sdk""#)[0].contains("does not say where"));
        assert!(one(r#"conversation = "each""#)[0].contains("kind long"));
        assert!(one(r#"process = "each""#)[0].contains("kind long"));
        assert_eq!(one(r#"plugins = ["p", "@mine"]"#), Vec::<String>::new());
        assert!(one(r#"plugins = [], mode = "json""#)[0].contains("only the modes"));
        assert!(one(r#"plugins = [], arguments = ["--plugin-dir", "p"]"#)[0].contains("by hand too"));
        assert_eq!(one(r#"mode = "text""#), Vec::<String>::new());
        assert_eq!(one(r#"mode = "interactive", terminal = "tern-stencil""#), Vec::<String>::new());
        assert!(one(r#"terminal = "tmux""#)[0].contains("only the mode interactive"));
        // What a setup of before says is written as before: its text is in fingerprints.
        let plain = serde_json::to_string(&Claude::default()).unwrap();
        assert!(!["plugins", "process", "terminal"].iter().any(|name| plain.contains(name)), "{plain}");
    }

    #[test]
    fn what_wants_more_than_most_have_is_never_the_baseline() {
        let arms = |first: &str| {
            let head = "[workload]\nkind = \"probe\"\ncommand = [\"p\", \"{n}\"]\nneeds = [\"has\", \"{n}\"]\n";
            experiment(&format!(
                "{head}[[factor]]\nname = \"n\"\nlevels = [{{ name = \"1\", vars = {{ n = \"1\" }}{first} }}, \
                 {{ name = \"100\", vars = {{ n = \"100\" }}, if_asked = true }}]"
            ))
            .problems()
        };
        assert_eq!(arms(""), Vec::<String>::new());
        assert!(arms(", if_asked = true")[0].contains("always runs"));
    }

    #[test]
    fn nobody_turns_fast_mode_on() {
        let sneaky = experiment(
            r#"
            [workload]
            kind = "claude"
            tasks = ["EP-01"]
            claude = { model = "claude-opus-5-6", effort = "low" }
            [[arm]]
            name = "A"
            role = "baseline"
            [[arm]]
            name = "C"
            claude = { settings = { fastMode = true }, arguments = ["--model=claude-opus-5-5"] }
            "#,
        );
        let problems = sneaky.problems();
        assert_eq!(problems.len(), 2, "{problems:?}");
        assert!(problems[0].contains("fast mode") && problems[1].contains("--model"));
    }

    #[test]
    fn arms_with_two_programs_have_two_versions_and_nobody_brings_a_limit_of_money() {
        let text = |second: &str| {
            format!(
                r#"
                varies = ["network"]
                [workload]
                kind = "claude"
                tasks = ["EP-01"]
                claude = {{ model = "claude-opus-5-6", effort = "low" }}
                [[arm]]
                name = "A"
                role = "baseline"
                [[arm]]
                name = "C"
                claude = {{ {second} }}
                "#
            )
        };
        let same = experiment(&text("append_system_prompt = \"Be brief.\""));
        assert_eq!(same.may_differ(), ["network", "claude.configuration", "program"]);
        let two = experiment(&text("program = \"claude-next\""));
        assert_eq!(two.may_differ(), ["network", "claude.configuration", "program", "claude.version"]);
        let own = experiment(&text("arguments = [\"--max-budget-usd\", \"0.5\"]")).problems();
        assert!(own.len() == 1 && own[0].contains("--max-budget-usd"), "{own:?}");
    }

    #[test]
    fn a_session_says_what_came_before() {
        let text = "session = { before = [\"facts.md\"], then = \"compact\", facts = 20 }";
        let claude: Claude = toml::from_str(text).unwrap();
        let session = Session { before: vec!["facts.md".into()], then: Then::Compact, facts: 20, changed: 0 };
        assert_eq!(claude.session, Some(session.clone()));
        assert_eq!(claude.with(&Claude::default()).session, Some(session));
        let mut problems = Vec::new();
        toml::from_str::<Claude>("session = { before = [], then = \"resume\" }").unwrap().problems("a", &mut problems);
        assert_eq!(problems.len(), 1);
        for (text, wrong) in [
            ("before = [\"a\", \"b\"], then = \"resume\", facts = 9, changed = 9", 0),
            ("before = [\"a\", \"b\"], then = \"resume\", facts = 3, changed = 4", 1),
            ("before = [\"a\"], then = \"resume\", facts = 3, changed = 1", 1),
        ] {
            let mut problems = Vec::new();
            toml::from_str::<Claude>(&format!("session = {{ {text} }}")).unwrap().problems("a", &mut problems);
            assert_eq!(problems.len(), wrong, "{problems:?}");
        }
    }

    #[test]
    fn a_name_that_an_arm_forgets_is_found_before_anything_runs() {
        let forgetful = experiment(
            r#"
            workload = { kind = "command", command = ["{shell}", "-c", "echo ${HOME} {}"] }
            [[arm]]
            name = "A"
            role = "baseline"
            vars = { shell = "zsh" }
            [[arm]]
            name = "B"
            "#,
        );
        let problems = forgetful.problems();
        assert_eq!(
            problems,
            [
                "the arm `A` does not say what `{HOME}` is",
                "the arm `B` does not say what `{HOME}` is",
                "the arm `B` does not say what `{shell}` is"
            ]
        );
    }

    #[test]
    fn the_thresholds_are_written_before_and_make_sense() {
        let odd = experiment(
            r#"
            workload = { kind = "load", command = ["true"], copies = [1, 0] }
            decision = { confidence = 95.0 }
            schedule = { blocks = 0, timeout_s = -1.0, cache = [] }
            [[factor]]
            name = "shell"
            levels = [{ name = "zsh" }]
            "#,
        );
        assert_eq!(odd.problems().len(), 6, "{:?}", odd.problems());
        let misspelt = "workload = { kind = \"load\", command = [], copys = [1] }";
        assert!(toml::from_str::<Experiment>(misspelt).is_err());
    }

    #[test]
    fn what_an_arm_says_wins() {
        let common = Claude {
            model: Some("claude-opus-5-6".into()),
            arguments: vec!["--bare".into()],
            files: [("CLAUDE.md".to_owned(), "a.md".into())].into(),
            ..Default::default()
        };
        let arm = Claude {
            effort: Some("low".into()),
            arguments: vec!["--no-chrome".into()],
            files: [("CLAUDE.md".to_owned(), "b.md".into())].into(),
            ..Default::default()
        };
        let both = common.with(&arm);
        assert_eq!(both.model.as_deref(), Some("claude-opus-5-6"));
        assert_eq!(both.effort.as_deref(), Some("low"));
        assert_eq!(both.arguments, ["--bare", "--no-chrome"]);
        assert_eq!(both.files["CLAUDE.md"], PathBuf::from("b.md"));
    }

    #[test]
    fn filling_does_not_look_inside_of_what_it_puts() {
        let vars = [("a".to_owned(), "{b}".to_owned()), ("b".to_owned(), "x".to_owned())].into();
        let command = ["{a}{b}", "{c}", "json {\"k\": {b}}", "{"].map(str::to_owned);
        assert_eq!(fill(&command, &vars), ["{b}x", "{c}", "json {\"k\": x}", "{"]);
    }
}
