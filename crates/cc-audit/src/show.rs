//! The answers as people read them: aligned in a terminal, or as Markdown.

use crate::backlog::Draft;
use crate::context::{Context, Moment, tokens};
use crate::cost::Cost;
use crate::diff::Diff;
use crate::export::Verified;
use crate::hooks::{Behind, Hook};
use crate::instructions::Finding;
use crate::inventory::Inventory;
use crate::mcp::{Server, ServerState};
use crate::memory::When;
use crate::places::Origin;
use crate::settings::State;
use crate::skills::Listed;
use crate::tools::NativeTools;
use lab_core::Observed;
use serde::Serialize;
use serde_json::Value;

/// A part of an answer: a title, some lines and perhaps a table.
#[derive(Debug, Clone, Default)]
pub struct Section {
    title: String,
    lines: Vec<String>,
    heads: Vec<&'static str>,
    rows: Vec<Vec<String>>,
}

impl Section {
    fn new(title: impl Into<String>) -> Self {
        Self { title: title.into(), ..Self::default() }
    }

    fn line(mut self, line: impl Into<String>) -> Self {
        self.lines.push(line.into());
        self
    }

    fn table(mut self, heads: &[&'static str], rows: impl IntoIterator<Item = Vec<String>>) -> Self {
        self.heads = heads.to_vec();
        self.rows = rows.into_iter().collect();
        self
    }

    fn empty(&self) -> bool {
        self.lines.is_empty() && self.rows.is_empty()
    }
}

/// What a person reads must not move the cursor of their terminal, whatever a file is called.
fn plain(text: &str) -> String {
    text.chars().map(|one| if one.is_control() { ' ' } else { one }).collect()
}

/// For a terminal.
pub fn text(sections: &[Section]) -> String {
    let mut all = String::new();
    for section in sections {
        if !all.is_empty() {
            all.push('\n');
        }
        all.push_str(&plain(&section.title));
        all.push('\n');
        for line in &section.lines {
            all.push_str(&format!("  {}\n", plain(line)));
        }
        if section.rows.is_empty() {
            continue;
        }
        let heads: Vec<String> = section.heads.iter().map(|head| (*head).to_owned()).collect();
        let rows: Vec<Vec<String>> = std::iter::once(&heads)
            .chain(&section.rows)
            .map(|row| row.iter().map(|cell| plain(cell)).collect())
            .collect();
        let widths: Vec<usize> = (0..heads.len())
            .map(|at| rows.iter().map(|row| row[at].chars().count()).max().unwrap_or(0).min(60))
            .collect();
        for row in rows {
            let last = row.len() - 1;
            let cells = row.iter().enumerate().map(|(at, cell)| {
                if at == last { cell.clone() } else { format!("{cell:<width$}", width = widths[at]) }
            });
            all.push_str(&format!("  {}\n", cells.collect::<Vec<_>>().join("  ").trim_end()));
        }
    }
    all
}

/// As Markdown.
pub fn to_markdown(sections: &[Section]) -> String {
    let cell = |text: &String| plain(text).replace('\\', "\\\\").replace('|', "\\|").replace('<', "&lt;");
    let mut all = String::new();
    for section in sections {
        all.push_str(&format!("## {}\n\n", plain(&section.title)));
        for line in &section.lines {
            all.push_str(&format!("- {}\n", cell(line)));
        }
        if !section.rows.is_empty() {
            if !section.lines.is_empty() {
                all.push('\n');
            }
            all.push_str(&format!("| {} |\n|{}\n", section.heads.join(" | "), "---|".repeat(section.heads.len())));
            for row in &section.rows {
                all.push_str(&format!("| {} |\n", row.iter().map(cell).collect::<Vec<_>>().join(" | ")));
            }
        }
        all.push('\n');
    }
    all
}

/// The machine, with what there is to say about it first.
pub fn machine(machine: &Value) -> Vec<Section> {
    let mut remarks = Section::new("Before measuring here");
    remarks.lines = crate::machine::remarks(machine);
    if remarks.lines.is_empty() {
        remarks.lines.push("nothing that we can see gets in the way".to_owned());
    }
    let mut sections = vec![remarks];
    let mut single = Vec::new();
    for (name, value) in machine.as_object().into_iter().flatten() {
        let rows: Vec<Vec<String>> = match value {
            Value::Object(fields) => {
                fields.iter().map(|(field, value)| vec![field.clone(), flat(field, value)]).collect()
            }
            Value::Array(all) => {
                all.iter().enumerate().map(|(at, one)| vec![(at + 1).to_string(), flat(name, one)]).collect()
            }
            value => {
                single.push(vec![name.replace('_', " "), flat(name, value)]);
                continue;
            }
        };
        if !rows.is_empty() {
            sections.push(Section::new(format!("Machine: {}", name.replace('_', " "))).table(&["what", "is"], rows));
        }
    }
    sections.insert(1, Section::new("Machine").table(&["what", "is"], single));
    sections
}

/// A value on one line. What a number counts is in its name.
fn flat(name: &str, value: &Value) -> String {
    match value {
        Value::Null => "unknown".to_owned(),
        Value::String(text) => text.clone(),
        Value::Array(all) if all.is_empty() => "none".to_owned(),
        Value::Array(all) => all.iter().map(|one| flat(name, one)).collect::<Vec<_>>().join(", "),
        Value::Object(fields) => {
            fields.iter().map(|(name, value)| format!("{name}: {}", flat(name, value))).collect::<Vec<_>>().join(", ")
        }
        Value::Number(number) => {
            number.as_f64().map_or_else(|| number.to_string(), |value| lab_core::say::number(name, value))
        }
        other => other.to_string(),
    }
}

/// A whole inventory as a document.
pub fn markdown(inventory: &Inventory) -> String {
    let head = format!(
        "# Inventory of Claude Code\n\nMade on {} for sessions that start in `{}`. There are no secrets in it, and it is private all the same.\n\n",
        inventory.made.strftime("%Y-%m-%d %H:%M UTC"),
        plain(&inventory.project)
    );
    let mut sections = self::inventory(inventory);
    sections.extend(inventory.machine.iter().flat_map(machine));
    let prints = inventory.files.iter().map(|file| {
        vec![file.file.clone(), file.bytes.to_string(), file.fingerprint.clone().unwrap_or_else(|| "none".to_owned())]
    });
    sections.push(Section::new("Files that were read").table(&["file", "bytes", "fingerprint"], prints));
    head + &to_markdown(&sections)
}

/// How a value of our enumerations is written in JSON, which is how we write it for people too.
fn word(value: &impl Serialize) -> String {
    match serde_json::to_value(value) {
        Ok(Value::String(text)) => text.replace('-', " "),
        other => other.map(|other| other.to_string()).unwrap_or_default(),
    }
}

fn whose(all: &[Origin]) -> String {
    all.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")
}

fn known<T: std::fmt::Display>(value: &Observed<T>) -> String {
    match value {
        Observed::Known(value) => value.to_string(),
        Observed::Estimated { value, method } => format!("~{value} ({method})"),
        Observed::Unknown(why) => format!("unknown: {why}"),
    }
}

fn by(from: Option<&Origin>) -> String {
    from.map_or(String::new(), |from| format!(", from {from}"))
}

/// Everything of an inventory.
pub fn inventory(all: &Inventory) -> Vec<Section> {
    let mut sections = Vec::new();
    if all.mind.fast.on || !all.mind.fast.asked_by.is_empty() {
        sections.push(
            Section::new(if all.mind.fast.on { "FAST MODE IS ON" } else { "Somebody asks for fast mode" })
                .line(all.mind.fast.why.clone())
                .line("in this lab it is always off, and nothing measured with it can be compared"),
        );
    }
    let programs = all.installations.iter().map(|one| {
        let updates = if one.updates_itself { "by itself" } else { "no" };
        vec![
            if one.first { "starts" } else { "" }.to_owned(),
            known(&one.version),
            word(&one.method),
            updates.to_owned(),
            one.command.clone(),
            one.program.clone(),
        ]
    });
    let mut section = Section::new("Claude Code")
        .table(&["", "version", "method", "updates", "command", "program"], programs)
        .line(format!("project: {}", all.project))
        .line(format!("checked against the documentation of {}", all.documented));
    section.lines.extend(all.another_one());
    if all.installations.is_empty() {
        section = section.line("it is not in the PATH");
    }
    sections.push(section);

    let mind = &all.mind;
    let pinned = if mind.model.value().is_some() && !mind.model_pinned {
        " (a short name: it can be another model tomorrow)"
    } else {
        ""
    };
    sections.push(
        Section::new("Model")
            .line(format!("model: {}{}{pinned}", known(&mind.model), by(mind.model_from.as_ref())))
            .line(format!("effort: {}{}", known(&mind.effort), by(mind.effort_from.as_ref())))
            .line(format!("fast mode: {}, {}", if mind.fast.on { "ON" } else { "off" }, mind.fast.why)),
    );

    let sources = all.sources.iter().map(|one| {
        let state = match &one.state {
            State::Used => "used".to_owned(),
            State::Missing => "not there".to_owned(),
            State::Broken(why) => format!("BROKEN: {why}"),
            State::Ignored(why) => format!("ignored: {why}"),
        };
        vec![one.from.to_string(), one.keys.to_string(), one.file.clone(), state]
    });
    sections.push(
        Section::new("Files with settings, from the one that wins").table(&["from", "keys", "file", "state"], sources),
    );
    let settings = all.settings.iter().map(|one| {
        let value = one.value.as_ref().map_or_else(|| "does not count".to_owned(), short);
        let others =
            one.others.iter().map(|other| format!("{} said {}: {}", other.from, short(&other.value), other.why));
        let notes: Vec<String> = one.notes.iter().cloned().chain(others).collect();
        let name = if one.known { one.key.clone() } else { format!("{} (unknown)", one.key) };
        vec![name, value, whose(&one.from), notes.join("; ")]
    });
    sections.push(Section::new("Settings that count").table(&["key", "value", "from", "notes"], settings));

    let rules = all
        .permissions
        .rules
        .iter()
        .map(|one| vec![one.what.clone(), one.rule.clone(), whose(&one.from), one.notes.join("; ")]);
    let mode = format!("mode: {}{}", all.permissions.mode, by(all.permissions.mode_from.as_ref()));
    sections.push(
        Section::new("Permissions")
            .line(mode)
            .line(format!("{} more folders to work in", all.permissions.more_folders))
            .table(&["what", "rule", "from", "notes"], rules),
    );

    let files = all.instructions.iter().map(|one| {
        let when = match &one.when {
            When::Start => "at the start".to_owned(),
            When::Needed(when) => format!("when {when}"),
            When::Never(why) => format!("never: {why}"),
            When::Unknown(why) => format!("unknown: {why}"),
        };
        let mut notes = one.notes.clone();
        if !one.paths.is_empty() {
            notes.push(format!("for {}", one.paths.join(", ")));
        }
        notes.extend(one.imported_by.as_ref().map(|parent| format!("imported by {parent}")));
        vec![
            word(&one.kind),
            one.from.to_string(),
            one.sent_bytes.to_string(),
            one.lines.to_string(),
            one.file.clone(),
            when,
            notes.join("; "),
        ]
    });
    sections.push(
        Section::new("Instructions, in the order in which Claude gets them")
            .table(&["kind", "from", "bytes", "lines", "file", "when", "notes"], files),
    );

    let skills = all.skills.iter().map(|one| {
        let listed = match &one.listed {
            Listed::Whole => "whole".to_owned(),
            Listed::Name => "its name".to_owned(),
            Listed::Later(when) => format!("later: {when}"),
            Listed::No(why) => format!("no: {why}"),
        };
        let used = one.used.map_or_else(|| "?".to_owned(), |used| used.to_string());
        vec![
            format!("/{}", one.name),
            if one.command { "command" } else { "skill" }.to_owned(),
            one.from.to_string(),
            one.listed_chars.to_string(),
            one.body_bytes.to_string(),
            used,
            listed,
            one.notes.join("; "),
        ]
    });
    sections.push(
        Section::new("Skills and commands")
            .table(&["name", "kind", "from", "listed", "body", "used", "in the list", "notes"], skills),
    );
    let agents = all.agents.iter().map(|one| {
        let mut notes = one.notes.clone();
        notes.extend(one.hidden_by.as_ref().map(|who| format!("the one of {who} counts in its place")));
        vec![
            one.name.clone(),
            one.from.to_string(),
            one.model.clone().unwrap_or_else(|| "the same".to_owned()),
            one.effort.clone().unwrap_or_else(|| "the same".to_owned()),
            one.tools.map_or_else(|| "all".to_owned(), |tools| tools.to_string()),
            one.body_bytes.to_string(),
            notes.join("; "),
        ]
    });
    sections
        .push(Section::new("Agents").table(&["name", "from", "model", "effort", "tools", "bytes", "notes"], agents));
    sections.push(hooks(&all.hooks));
    let plugins = all.plugins.iter().map(|one| {
        let brings = one.brings.iter().map(|(what, many)| format!("{many} {what}")).collect::<Vec<_>>().join(", ");
        vec![
            one.id.clone(),
            if one.on { "on" } else { "off" }.to_owned(),
            one.from.as_ref().map_or_else(|| "itself".to_owned(), ToString::to_string),
            one.version.clone().unwrap_or_else(|| "?".to_owned()),
            brings,
            one.notes.join("; "),
        ]
    });
    sections.push(Section::new("Plugins").table(&["name", "state", "from", "version", "brings", "notes"], plugins));
    sections.push(servers(&all.servers));
    sections.push(needs(all));
    sections.push(native_tools(&all.native_tools));
    let styles = all.styles.iter().map(|one| {
        vec![
            one.name.clone(),
            one.from.to_string(),
            one.bytes.to_string(),
            if one.chosen { "chosen" } else { "" }.to_owned(),
        ]
    });
    sections.push(Section::new("Output styles").table(&["name", "from", "bytes", ""], styles));
    let problems = all.problems.iter().map(|one| vec![one.file.clone(), one.what.clone()]);
    sections.push(Section::new("Problems").table(&["file", "what"], problems));
    for section in sections.iter_mut().filter(|section| section.empty()) {
        section.lines.push("none".to_owned());
    }
    sections
}

/// What skills and plugins need, what is not there first.
fn needs(all: &Inventory) -> Section {
    let skills = all.skills.iter().flat_map(|one| one.needs.iter().map(move |need| (format!("/{}", one.name), need)));
    let plugins = all.plugins.iter().flat_map(|one| one.needs.iter().map(move |need| (one.id.clone(), need)));
    let mut needs: Vec<_> = skills.chain(plugins).collect();
    needs.sort_by_key(|(_, need)| match need.there.value() {
        Some(false) => 0,
        None => 1,
        Some(true) => 2,
    });
    let rows = needs.into_iter().map(|(whose, need)| {
        let there = match &need.there {
            Observed::Unknown(why) => format!("unknown: {why}"),
            there => if there.value() == Some(&true) { "yes" } else { "NO" }.to_owned(),
        };
        vec![
            whose,
            word(&need.kind),
            need.name.clone(),
            need.named_in.clone(),
            there,
            need.note.clone().unwrap_or_default(),
        ]
    });
    Section::new("What skills and plugins need")
        .table(&["who", "kind", "needs", "named in", "is it there", "notes"], rows)
}

fn native_tools(tools: &Observed<NativeTools>) -> Section {
    let section = Section::new("Tools of Claude Code itself");
    match tools {
        Observed::Unknown(why) => section.line(format!("unknown: {why}")),
        Observed::Known(tools) | Observed::Estimated { value: tools, .. } => section
            .line(format!(
                "{} in {}, as a session of {} had them ({})",
                tools.names.len(),
                tools.claude_version.as_deref().unwrap_or("a version that nobody knows"),
                tools.when.strftime("%Y-%m-%d %H:%M UTC"),
                tools.run
            ))
            .line(tools.names.join(", ")),
    }
}

fn short(value: &Value) -> String {
    let text = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
    match text.char_indices().nth(120) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text,
    }
}

/// The hooks, with what each one could be.
pub fn hooks(all: &[Hook]) -> Section {
    let rows = all.iter().map(|one| {
        let waits = match (&one.off, one.waits) {
            (Some(why), _) => format!("off: {why}"),
            (None, true) => "yes".to_owned(),
            (None, false) => "no".to_owned(),
        };
        let mut matches = one.matcher.clone().unwrap_or_else(|| "all".to_owned());
        matches.extend(one.only_if.iter().map(|rule| format!(" if {rule}")).collect::<Vec<_>>());
        let mut notes = vec![one.because.clone()];
        notes.extend(one.during.as_ref().map(|during| format!("only during {during}")));
        notes.extend(one.notes.iter().cloned());
        let limit = format!("{} s{}", one.limit_s, if one.limit_written { "" } else { " (usual)" });
        vec![
            one.event.clone(),
            matches,
            waits,
            limit,
            word(&one.behind),
            one.from.to_string(),
            one.runs.clone(),
            notes.join("; "),
        ]
    });
    let waits = all.iter().filter(|one| one.off.is_none() && one.waits).count();
    let could = all.iter().filter(|one| one.off.is_none() && one.behind == Behind::Could).count();
    let section = Section::new("Hooks");
    if all.is_empty() {
        return section.line("none");
    }
    section
        .line(format!("Claude waits for {waits} of {}, and {could} could work behind it", all.len()))
        .table(&["event", "for", "Claude waits", "limit", "could be async", "from", "runs", "why"], rows)
}

/// What the events say of the hooks.
pub fn cost(cost: &Cost) -> Vec<Section> {
    let number = |value: &Observed<f64>| value.value().map_or_else(|| "?".to_owned(), |value| format!("{value:.1}"));
    let rows = cost.hooks.iter().map(|one| {
        vec![
            one.event.clone(),
            one.name.clone().unwrap_or_else(|| "all".to_owned()),
            one.runs.to_string(),
            format!("{:.1}", one.runs_per_session),
            number(&one.ms_p50),
            number(&one.ms_p95),
            number(&one.ms_max),
            one.failed.to_string(),
            one.blocked.to_string(),
            if one.configured { "" } else { "no hook of now is for this" }.to_owned(),
        ]
    });
    let mut section = Section::new("What the events say").line(format!("{} sessions with hooks", cost.sessions)).line(
        match &cost.waited_ms {
            Observed::Unknown(why) => format!("Claude waited: unknown, {why}"),
            value => format!("Claude waited {} ms in all, what overlaps counted once", number(value)),
        },
    );
    if cost.broken_lines > 0 {
        section = section.line(format!("{} lines were not events, and were skipped", cost.broken_lines));
    }
    let heads = ["event", "which", "runs", "per session", "p50 ms", "p95 ms", "max ms", "failed", "blocked", ""];
    vec![section.table(&heads, rows)]
}

/// The servers, as a table where a person writes what to do with each one.
pub fn servers(all: &[Server]) -> Section {
    let rows = all.iter().map(|one| {
        let state = match &one.state {
            ServerState::On => "on".to_owned(),
            ServerState::Waiting(why) => format!("waiting: {why}"),
            ServerState::Off(why) => format!("off: {why}"),
        };
        vec![
            one.name.clone(),
            one.from.to_string(),
            state,
            one.owner.clone().unwrap_or_else(|| "?".to_owned()),
            one.version.clone().unwrap_or_else(|| "?".to_owned()),
            one.transport.clone(),
            if one.login.is_empty() { "none seen".to_owned() } else { one.login.join(", ") },
            if one.remote { "another computer" } else { "this computer" }.to_owned(),
            if one.always_loaded { "always" } else { "when needed" }.to_owned(),
            one.runs.clone(),
            one.notes.join("; "),
            String::new(),
        ]
    });
    let heads = [
        "name",
        "from",
        "state",
        "owner",
        "version",
        "transport",
        "login",
        "works on",
        "tools",
        "runs",
        "notes",
        "decision",
    ];
    let section = Section::new("MCP servers");
    if all.is_empty() {
        return section.line("none");
    }
    section
        .line("none of them was started: their tools, speed and size are for cc-mcp to measure")
        .line("those of the account (claude.ai) are not in any file, and are not here")
        .line("decision: keep, improve, load when needed, replace or retire")
        .table(&heads, rows)
}

/// What is in front of the model, and what waits.
pub fn context(context: &Context) -> Vec<Section> {
    let surfaces = context
        .surfaces
        .iter()
        .map(|one| vec![one.surface.clone(), one.items.to_string(), one.bytes.to_string(), format!("~{}", one.tokens)]);
    let mut sections = vec![
        Section::new("At the start of a session, that we can count")
            .line(format!("{} bytes, about {} tokens", context.start_bytes, context.start_tokens))
            .line(format!("tokens: {}", context.method))
            .table(&["surface", "things", "bytes", "tokens"], surfaces),
    ];
    for (moment, title) in [
        (Moment::Start, "At the start, one by one"),
        (Moment::Unknown, "Nobody says when"),
        (Moment::Later, "When it is needed"),
    ] {
        let rows = context.items.iter().filter(|item| item.moment == moment).map(|item| {
            let (bytes, about) = match &item.bytes {
                Observed::Unknown(why) => ("unknown".to_owned(), why.clone()),
                value => {
                    let bytes = value.value().copied().unwrap_or_default();
                    (bytes.to_string(), format!("~{}", tokens(bytes)))
                }
            };
            vec![bytes, about, item.surface.clone(), item.what.clone(), item.note.clone().unwrap_or_default()]
        });
        let section = Section::new(title).table(&["bytes", "tokens", "surface", "what", "notes"], rows);
        sections.extend(Some(section).filter(|section| !section.empty()));
    }
    sections
}

/// What is wrong with the instructions.
pub fn findings(all: &[Finding]) -> Vec<Section> {
    if all.is_empty() {
        return vec![
            Section::new("Instructions").line("nothing found by these rules, which does not say that they are good"),
        ];
    }
    let mut sections = vec![
        Section::new(format!("{} things to look at", all.len()))
            .line("these are proposals, and nothing was changed. A rule that looks at words can be wrong"),
    ];
    let mut at = 0;
    while at < all.len() {
        let kind = all[at].kind;
        let group: Vec<_> = all[at..].iter().take_while(|one| one.kind == kind).collect();
        at += group.len();
        let rows = group.iter().map(|one| {
            let places =
                one.places.iter().map(|place| format!("{}:{}", place.file, place.line)).collect::<Vec<_>>().join(", ");
            let bytes = if one.bytes > 0 { one.bytes.to_string() } else { String::new() };
            vec![word(&one.sure), one.what.clone(), bytes, one.proposal.clone(), places]
        });
        let title = word(&kind);
        sections.push(Section::new(title).table(&["sure", "what", "bytes", "proposal", "where"], rows));
    }
    sections
}

/// What changed between two inventories.
pub fn diff(diff: &Diff) -> Vec<Section> {
    let verdict = if diff.repeat_baselines {
        "The baselines have to be repeated: something changed that can change the time or the result"
    } else if diff.changes.is_empty() {
        "Nothing changed: the baselines hold"
    } else {
        "The baselines hold: nothing that changed is about the time or the result, as far as the documentation says"
    };
    let rows = diff.changes.iter().map(|one| {
        let say = |value: &Option<String>| value.clone().unwrap_or_else(|| "not there".to_owned());
        vec![if one.matters { "yes" } else { "no" }.to_owned(), one.what.clone(), say(&one.before), say(&one.after)]
    });
    let mut section = Section::new(verdict);
    section.lines = diff.notes.clone();
    vec![section.table(&["repeat", "what", "before", "after"], rows)]
}

/// Whether an inventory still holds.
pub fn verified(verified: &Verified) -> Vec<Section> {
    let title = if verified.holds() { "Every file is as it was" } else { "It is not as it was" };
    let rows = [("changed", &verified.changed), ("gone", &verified.gone), ("new", &verified.new)];
    let rows =
        rows.into_iter().flat_map(|(what, files)| files.iter().map(move |file| vec![what.to_owned(), file.clone()]));
    vec![Section::new(title).line(format!("{} files say the same", verified.same)).table(&["what", "file"], rows)]
}

/// The drafts, in their order.
pub fn drafts(all: &[Draft]) -> Vec<Section> {
    if all.is_empty() {
        return vec![Section::new("Backlog").line("nothing here asks for an experiment")];
    }
    let rows = all.iter().map(|one| {
        let experiment = &one.experiment;
        vec![
            experiment.id.to_string(),
            word(&experiment.impact),
            word(&experiment.line),
            experiment.title.clone(),
            one.because.join("; "),
        ]
    });
    vec![
        Section::new("Backlog, by what each one could take off the time to verified completion")
            .line("these are drafts: --write FOLDER writes them, and a person finishes them")
            .table(&["id", "impact", "line", "title", "because"], rows),
    ]
}
