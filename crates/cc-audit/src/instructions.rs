//! What is wrong with the instructions, by simple rules: the same thing twice, two things that cannot both be, names of
//! things that do not exist, limits that are not always there, and work that a tool already does.
//!
//! These are proposals for a person. A rule that looks at words can be wrong, so each finding says how sure it is, and
//! nothing is edited. We never quote what a file says: only where it is.

use crate::clean::pattern;
use crate::inventory::Audit;
use crate::markdown::{self, Statement};
use crate::memory::{Text, When};
use crate::places::{Origin, Places};
use crate::{clean, known, permissions};
use lab_core::claude::AGENTS;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;
use std::sync::LazyLock;

/// How many sentences are compared. More would take too long, and nobody has that many.
const MOST: usize = 20_000;

/// Something that a person should look at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    /// What kind it is.
    pub kind: Kind,
    /// How sure we are.
    pub sure: Sure,
    /// What is wrong.
    pub what: String,
    /// Where: all the places that it is about.
    pub places: Vec<Place>,
    /// What could be done.
    pub proposal: String,
    /// How many bytes it would take off the start of every session, if that is what it is about.
    pub bytes: u64,
}

/// A line of a file.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Place {
    /// The file.
    pub file: String,
    /// The line, from 1.
    pub line: usize,
}

/// What is wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Kind {
    /// Two instructions that cannot both be followed.
    Contradiction,
    /// Something that has to hold always, and is only loaded sometimes.
    SometimesThere,
    /// It names something that does not exist.
    Missing,
    /// The same thing, word by word.
    Duplicate,
    /// Nearly the same thing.
    NearDuplicate,
    /// A tool, a hook or a rule already does it.
    AlreadyDone,
}

/// How sure a finding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Sure {
    /// It is so.
    High,
    /// It probably is.
    Medium,
    /// It may be.
    Low,
}

/// A sentence, as we compare it.
struct Sentence<'a> {
    text: &'a Text,
    line: usize,
    raw: String,
    /// Its words, in order.
    words: Vec<String>,
    /// Those that carry meaning, once each.
    content: BTreeSet<String>,
    /// Whether it forbids. Nothing if it neither asks nor forbids.
    forbids: Option<bool>,
}

/// Looks for all of it. Those that we are most sure of, and that matter most, come first.
pub fn findings(audit: &Audit, places: &Places) -> Vec<Finding> {
    // What a plugin says is not for the user to change.
    let mine = |text: &&Text| !matches!(text.from, Origin::Plugin(_)) && !matches!(text.when, When::Never(_));
    let texts: Vec<&Text> = audit.texts.iter().filter(mine).collect();
    let mut sentences = Vec::new();
    for text in &texts {
        for Statement { line, text: raw } in markdown::statements(&text.content) {
            sentences.push(Sentence::of(text, line, raw));
        }
    }
    sentences.truncate(MOST);

    let mut all = Vec::new();
    repeated(&sentences, places, &mut all);
    one_or_the_other(&sentences, places, &mut all);
    sometimes_there(&sentences, places, &mut all);
    already_done(audit, &sentences, places, &mut all);
    for text in &texts {
        missing(audit, text, places, &mut all);
    }
    all.sort_by(|one, other| {
        (one.kind, one.sure, std::cmp::Reverse(one.bytes), &one.places).cmp(&(
            other.kind,
            other.sure,
            std::cmp::Reverse(other.bytes),
            &other.places,
        ))
    });
    all
}

/// Words that say nothing by themselves, in English and in Spanish.
const EMPTY: &str = " a an the this that these those it its is are be been to of in on at by for from with and or as if \
    when then than so do does you your we our us i my me they them all any each every also just only very please make \
    sure can will would should must always never not no dont avoid without use using used prefer instead \
    el la los las un una unos unas lo este esta esto ese esa eso es son ser de del en al por para con y o u como si \
    cuando que se su sus tu tus mi mis nos nuestro nuestra todo toda todos todas cada tambien solo muy siempre nunca \
    jamas sin usa usar uses utiliza utilizar debe debes deben hay ";

static FORBIDS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)\b(never|do not|don['’]?t|must not|mustn['’]?t|should not|shouldn['’]?t|cannot|can['’]?t|avoid|forbidden|nunca|jamás|jamas|no|evita|evitar|prohibido)\b",
    )
});
static ASKS: LazyLock<Regex> = LazyLock::new(|| {
    pattern(
        r"(?i)(\b(always|must|should|use|prefer|run|write|keep|add|ensure|make sure|siempre|debes?|usa|usar|utiliza|ejecuta|escribe|añade|prefiere)\b)",
    )
});

impl<'a> Sentence<'a> {
    fn of(text: &'a Text, line: usize, raw: String) -> Self {
        // `no-verify`, `don't` and `camelCase` stay whole.
        let lower = raw.to_lowercase().replace(['\'', '’'], "");
        let words: Vec<String> = lower
            .split(|one: char| !(one.is_alphanumeric() || ['-', '_', '.', '/'].contains(&one)))
            .map(|word| word.trim_matches(['-', '.', '/', '_']).to_owned())
            .filter(|word| !word.is_empty())
            .collect();
        let content = words.iter().filter(|word| !EMPTY.contains(&format!(" {word} "))).cloned().collect();
        let forbids = if FORBIDS.is_match(&raw) { Some(true) } else { ASKS.is_match(&raw).then_some(false) };
        Self { text, line, raw, words, content, forbids }
    }

    fn place(&self, places: &Places) -> Place {
        Place { file: clean::text(&places.show(&self.text.path)), line: self.line }
    }

    /// The bytes that go away from the start of a session if this sentence does.
    fn at_start(&self) -> u64 {
        if self.text.when == When::Start { self.raw.len() as u64 } else { 0 }
    }

    /// Whether the two can be in front of Claude at once, as far as we know.
    fn meets(&self, other: &Self) -> bool {
        let shared = |one: &Self| ["instructions", "memory"].contains(&one.text.what);
        std::ptr::eq(self.text, other.text) || shared(self) || shared(other)
    }
}

fn is_number(word: &str) -> bool {
    word.chars().all(|one| one.is_ascii_digit() || one == '.')
}

/// The same thing twice, or nearly, or with another number.
fn repeated(sentences: &[Sentence<'_>], places: &Places, all: &mut Vec<Finding>) {
    let long: Vec<&Sentence<'_>> = sentences.iter().filter(|one| one.words.len() >= 5).collect();
    let mut same: BTreeMap<&[String], Vec<&Sentence<'_>>> = BTreeMap::new();
    for one in &long {
        same.entry(&one.words).or_default().push(one);
    }
    for group in same.values().filter(|group| group.len() > 1) {
        // One of them has to stay, and it is the one at the start if there is any.
        let bytes: u64 = group.iter().map(|one| one.at_start()).sum::<u64>()
            - group.iter().map(|one| one.at_start()).max().unwrap_or(0);
        let across = group.iter().any(|one| !std::ptr::eq(one.text, group[0].text));
        all.push(Finding {
            kind: Kind::Duplicate,
            sure: Sure::High,
            what: format!(
                "the same instruction is {} times {}",
                group.len(),
                if across { "in several files" } else { "in one file" }
            ),
            places: group.iter().map(|one| one.place(places)).collect(),
            proposal: "keep it once, where it is always loaded if it has to hold always".to_owned(),
            bytes,
        });
    }

    // Two that are alike share a word that few have, so only those are compared.
    let unique: Vec<&Sentence<'_>> = same.values().map(|group| group[0]).collect();
    let mut with: HashMap<&str, Vec<usize>> = HashMap::new();
    for (at, one) in unique.iter().enumerate() {
        for word in &one.content {
            with.entry(word).or_default().push(at);
        }
    }
    for (at, one) in unique.iter().enumerate() {
        let mut rare: Vec<&Vec<usize>> = one.content.iter().map(|word| &with[word.as_str()]).collect();
        rare.sort_by_key(|others| others.len());
        let near: BTreeSet<usize> = rare
            .iter()
            .take(6)
            .flat_map(|others| others.iter().take(200))
            .copied()
            .filter(|&other| other > at)
            .collect();
        for other in near.into_iter().map(|at| unique[at]) {
            if !one.meets(other) {
                continue;
            }
            let numbers = |one: &Sentence<'_>| -> BTreeSet<String> {
                one.content.iter().filter(|word| is_number(word)).cloned().collect()
            };
            let another = numbers(one) != numbers(other);
            // Without its numbers, `under 100 characters` is the same as `under 120 characters`.
            let same = one.content.difference(&numbers(one)).eq(other.content.difference(&numbers(other)));
            let long = one.content.len().min(other.content.len()) >= 4;
            if !long || !(another && same || alike(&one.content, &other.content) >= 0.8) {
                continue;
            }
            let both = vec![one.place(places), other.place(places)];
            if another && same {
                all.push(Finding {
                    kind: Kind::Contradiction,
                    sure: Sure::Medium,
                    what: "the same instruction, with another number".to_owned(),
                    places: both,
                    proposal: "decide which number it is, and write it once".to_owned(),
                    bytes: 0,
                });
            } else if one.forbids.unwrap_or(false) == other.forbids.unwrap_or(false) {
                all.push(Finding {
                    kind: Kind::NearDuplicate,
                    sure: Sure::Medium,
                    what: "two instructions say nearly the same".to_owned(),
                    places: both,
                    proposal: "put them together, or say how they differ".to_owned(),
                    bytes: one.at_start().min(other.at_start()),
                });
            }
        }
    }
}

/// How much two sets have in common, from 0 to 1.
fn alike(one: &BTreeSet<String>, other: &BTreeSet<String>) -> f64 {
    let both = one.intersection(other).count();
    let any = one.len() + other.len() - both;
    if any == 0 { 0.0 } else { both as f64 / any as f64 }
}

/// Things of which people choose one.
const CHOICES: [&[&str]; 7] = [
    &["tabs", "spaces"],
    &["npm", "yarn", "pnpm", "bun"],
    &["merge", "rebase", "squash"],
    &["jest", "vitest", "mocha"],
    &["pip", "poetry", "uv"],
    &["english", "spanish", "inglés", "español"],
    &["eslint", "biome"],
];

/// Two instructions that cannot both be followed.
fn one_or_the_other(sentences: &[Sentence<'_>], places: &Places, all: &mut Vec<Finding>) {
    // One asks for what the other one forbids.
    let mut with: HashMap<&str, Vec<&Sentence<'_>>> = HashMap::new();
    for one in sentences.iter().filter(|one| one.forbids == Some(true) && one.content.len() >= 2) {
        for word in &one.content {
            with.entry(word).or_default().push(one);
        }
    }
    let mut seen = BTreeSet::new();
    for asks in sentences.iter().filter(|one| one.forbids == Some(false) && one.content.len() >= 2) {
        for forbids in
            asks.content.iter().filter_map(|word| with.get(word.as_str())).flat_map(|all| all.iter().take(200))
        {
            let alike = alike(&asks.content, &forbids.content);
            let both = vec![asks.place(places), forbids.place(places)];
            // `never X without Y` asks for Y, and is the same as `always Y before X`.
            let turned = forbids
                .words
                .iter()
                .any(|word| ["without", "unless", "except", "sin", "salvo"].contains(&word.as_str()));
            if alike < 0.6 || turned || !asks.meets(forbids) || !seen.insert(both.clone()) {
                continue;
            }
            all.push(Finding {
                kind: Kind::Contradiction,
                sure: if alike > 0.85 { Sure::Medium } else { Sure::Low },
                what: "one instruction asks for what another one forbids".to_owned(),
                places: both,
                proposal: "decide which one holds, or say when each one does".to_owned(),
                bytes: 0,
            });
        }
    }

    // `use npm` in one place, and `use pnpm` in another.
    static CHOOSES: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"(?i)\b(?:always use|use|prefer|write in|answer in|reply in|respond in|usa|usa siempre|siempre usa|responde en|contesta en|escribe en)\s+`?([\p{L}]+)`?(\s+[\p{L}\-]+)?",
        )
    });
    let mut chosen: BTreeMap<(usize, String), &Sentence<'_>> = BTreeMap::new();
    for one in sentences.iter().filter(|one| one.forbids == Some(false)) {
        for found in CHOOSES.captures_iter(&one.raw) {
            let word = found[1].to_lowercase();
            // `use npm link` or `use merge queues` is about something else.
            let more = found.get(2).map(|more| more.as_str().trim().to_lowercase());
            let alone = more
                .is_none_or(|more| EMPTY.contains(&format!(" {more} ")) || more == "indentation" || more == "commits");
            if let Some(at) = CHOICES.iter().position(|choice| choice.contains(&word.as_str())).filter(|_| alone) {
                chosen.entry((at, word)).or_insert(one);
            }
        }
    }
    let chosen: Vec<_> = chosen.into_iter().collect();
    for (at, ((choice, word), one)) in chosen.iter().enumerate() {
        for ((_, other_word), other) in chosen[at + 1..].iter().filter(|((other, _), _)| other == choice) {
            if std::ptr::eq(*one, *other) || !one.meets(other) {
                continue;
            }
            all.push(Finding {
                kind: Kind::Contradiction,
                sure: Sure::Medium,
                what: format!("one place asks for {word}, and another one for {other_word}"),
                places: vec![one.place(places), other.place(places)],
                proposal: "decide which one it is, or say where each one holds".to_owned(),
                bytes: 0,
            });
        }
    }
}

/// Limits that protect something, and are only there when Claude touches some files.
fn sometimes_there(sentences: &[Sentence<'_>], places: &Places, all: &mut Vec<Finding>) {
    static STRONG: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"(?i)\b(never|must not|do not|don['’]?t|must|always|forbidden|under no circumstances|nunca|jamás|siempre|prohibido|obligatorio)\b",
        )
    });
    static PROTECTS: LazyLock<Regex> = LazyLock::new(|| {
        pattern(
            r"(?i)\b(secrets?|passwords?|credentials?|tokens?|api keys?|production|prod|deploy|delete|drop|rm -rf|force[- ]push|main branch|personal data|customer data|migrations?|encrypt\w*|security|secretos?|contraseñas?|credenciales|producción|borr\w+|despleg\w+|migracion\w*|seguridad)\b",
        )
    });
    let always: Vec<&Sentence<'_>> = sentences.iter().filter(|one| one.text.when == When::Start).collect();
    for one in sentences {
        let sometimes = matches!(one.text.when, When::Needed(_)) && one.text.what == "instructions";
        if !sometimes || !STRONG.is_match(&one.raw) || !PROTECTS.is_match(&one.raw) {
            continue;
        }
        if always.iter().any(|other| alike(&one.content, &other.content) >= 0.7) {
            continue;
        }
        all.push(Finding {
            kind: Kind::SometimesThere,
            sure: Sure::Medium,
            what: "it protects something, and is only loaded when Claude touches some files".to_owned(),
            places: vec![one.place(places)],
            proposal: "if it has to hold always, write it where it is always loaded, or make it a permission or a hook"
                .to_owned(),
            bytes: 0,
        });
    }
}

/// Programs that check or change files, whose work a hook can do.
const WORKERS: [&str; 14] = [
    "cargo fmt",
    "rustfmt",
    "clippy",
    "prettier",
    "eslint",
    "biome",
    "black",
    "ruff",
    "gofmt",
    "isort",
    "mypy",
    "pytest",
    "tsc",
    "shellcheck",
];

/// Work that a hook, a permission or a setting already guarantees.
fn already_done(audit: &Audit, sentences: &[Sentence<'_>], places: &Places, all: &mut Vec<Finding>) {
    let hooks: Vec<_> =
        audit.inventory.hooks.iter().filter(|hook| hook.off.is_none() && hook.during.is_none()).collect();
    let signs = audit.inventory.settings.iter().any(|one| one.key.starts_with("attribution") && one.value.is_some());
    for one in sentences.iter().filter(|one| ["instructions", "memory"].contains(&one.text.what)) {
        let lower = one.raw.to_lowercase();
        let found = |what: String, proposal: &str, sure| Finding {
            kind: Kind::AlreadyDone,
            sure,
            what,
            places: vec![one.place(places)],
            proposal: proposal.to_owned(),
            bytes: one.at_start(),
        };
        if one.forbids == Some(false) {
            let does = WORKERS.iter().filter(|worker| lower.contains(*worker));
            let hook =
                does.filter_map(|worker| Some((worker, hooks.iter().find(|hook| hook.runs.contains(worker))?))).next();
            if let Some((worker, hook)) = hook {
                let what =
                    format!("it asks for {worker}, and a hook of {} already runs it on {}", hook.from, hook.event);
                all.push(found(what, "leave it to the hook, and take the instruction out", Sure::Medium));
            }
            if signs && lower.contains("co-authored-by") {
                let what = "it says how to sign, and the setting `attribution` already does".to_owned();
                all.push(found(what, "leave it to the setting", Sure::Medium));
            }
        }
        if one.forbids == Some(true) {
            let command = |(_, span): &(usize, String)| {
                let rule = format!("Bash({span})");
                audit.denied.iter().find(|denied| permissions::covers(denied, &rule))
            };
            if let Some(denied) = markdown::spans(&one.raw).iter().find_map(command) {
                let what = format!("it forbids what the permission `{}` already denies", clean::text(denied));
                let proposal =
                    "the permission holds even if nobody reads this. Keep the words only if they explain why";
                all.push(found(what, proposal, Sure::High));
            }
        }
    }
}

/// Names of files, commands, tools, servers and skills that are not there.
fn missing(audit: &Audit, text: &Text, places: &Places, all: &mut Vec<Finding>) {
    let folder = text.path.parent().unwrap_or(&places.project);
    // In what is of the user, `src/x` is of whatever project there is. Only whole paths can be looked for.
    let anywhere = matches!(text.from, Origin::User | Origin::Managed);
    let file = clean::text(&places.show(&text.path));
    let mut said = BTreeSet::new();
    let mut say = |line: usize, what: String, sure, proposal: &str| {
        if said.insert(what.clone()) {
            let places = vec![Place { file: file.clone(), line }];
            let proposal = proposal.to_owned();
            all.push(Finding { kind: Kind::Missing, sure, what, places, proposal, bytes: 0 });
        }
    };
    let fix = "correct the name, or take it out";
    let whole = |path: &str| path.starts_with(['/', '~']);
    let there = |path: &str| {
        let bare = path.trim_end_matches(['.', ',', ';', ':', ')', '/']);
        // `src/main.rs:12` and `src/main.rs#L12` are places inside of a file.
        let bare = bare.split('#').next().unwrap_or(bare);
        let bare = bare.split_once(':').map_or(bare, |(bare, _)| bare);
        [folder, places.project.as_path(), places.root.as_deref().unwrap_or(folder)]
            .into_iter()
            .any(|from| places.resolve(bare, from).exists())
    };

    for (line, path) in markdown::imports(&text.content) {
        let like_a_path = path.contains('/') || Path::new(path.trim_end_matches('.')).extension().is_some();
        // `@types/node` is a package, and `@ada` is somebody.
        let real = path.starts_with(['.', '~', '/']) || path.trim_end_matches(['.', ',']).ends_with(".md");
        if text.what == "instructions" && like_a_path && !there(&path) {
            let sure = if real { Sure::High } else { Sure::Low };
            say(line, format!("it imports `{}`, which is not there", clean::text(&path)), sure, fix);
        }
    }
    for (line, path) in markdown::links(&text.content) {
        if !(anywhere && !whole(&path) && text.what == "instructions") && !there(&path) {
            say(line, format!("it links to `{}`, which is not there", clean::text(&path)), Sure::High, fix);
        }
    }

    let known_server = |name: &str| audit.inventory.servers.iter().any(|server| tool_name(&server.name) == name);
    let connector =
        |name: &str| name.starts_with("claude_ai_") || name.starts_with("plugin_") || name.starts_with("claude-");
    static TOOL: LazyLock<Regex> = LazyLock::new(|| pattern(r"\bmcp__([A-Za-z0-9\-]+(?:_[A-Za-z0-9\-]+)*)__"));
    for line in markdown::lines(&text.content) {
        for found in TOOL.captures_iter(line.text) {
            if !known_server(&found[1]) && !connector(&found[1]) {
                let what =
                    format!("it names a tool of the MCP server `{}`, which is not configured", clean::text(&found[1]));
                say(line.number, what, Sure::Medium, "configure the server, or take the tool out");
            }
        }
    }

    let spans = markdown::spans(&text.content);
    let commands = markdown::commands(&text.content);
    for (line, span) in &spans {
        if let Some(path) = path_in(span)
            && (whole(path) || !anywhere)
            && plausible(path, places, folder)
            && !there(path)
        {
            say(*line, format!("it names `{}`, which is not there", clean::text(path)), Sure::Medium, fix);
        }
        if let Some(name) = slash(span)
            && !known::COMMANDS.contains(&name)
            && !audit
                .inventory
                .skills
                .iter()
                .any(|skill| skill.name == name || skill.name.ends_with(&format!(":{name}")))
            && !Path::new(span).exists()
        {
            let what = format!("it names the command `/{}`, which is none of the skills here", clean::text(name));
            say(*line, what, Sure::Low, "Claude Code may bring it: check it, or take it out");
        }
    }
    static AGENT: LazyLock<Regex> = LazyLock::new(|| pattern(r"`([a-z][a-z0-9]*(?:-[a-z0-9]+)+)`\s+(?:sub)?agente?\b"));
    for line in markdown::lines(&text.content) {
        for found in AGENT.captures_iter(line.text) {
            let is = |agent: &crate::agents::Agent| {
                agent.name == found[1] || agent.name.ends_with(&format!(":{}", &found[1]))
            };
            if !AGENTS.contains(&&found[1]) && !audit.inventory.agents.iter().any(is) {
                let what = format!("it names the agent `{}`, which is not there", clean::text(&found[1]));
                say(line.number, what, Sure::Medium, fix);
            }
        }
    }
    if !anywhere {
        for (line, command) in spans.iter().chain(&commands) {
            if let Some(what) = missing_task(command, places) {
                say(*line, what, Sure::High, fix);
            }
        }
    }
}

/// How Claude Code writes the name of a server in that of its tools.
fn tool_name(name: &str) -> String {
    name.chars().map(|one| if one.is_ascii_alphanumeric() || one == '-' || one == '_' { one } else { '_' }).collect()
}

/// The path, if that is all there is between the backticks.
fn path_in(span: &str) -> Option<&str> {
    let odd = |one: char| one.is_whitespace() || "*{}<>$|()[]'\"=,@…".contains(one);
    let fine = span.contains('/') && !span.contains(odd) && !span.contains("://") && !span.contains("...");
    (fine && !span.starts_with('-')).then_some(span)
}

/// Whether it is meant to be a file of here, and not a branch, an address or an example.
fn plausible(path: &str, places: &Places, folder: &Path) -> bool {
    if ["path/to", "foo", "example", "your-", "ruta/a"].iter().any(|word| path.contains(word)) {
        return false;
    }
    if let Some(rest) = path.strip_prefix('/') {
        // `/clear` is a command and `/api/users` an address. Of a real path, its first folder is there.
        return rest.split_once('/').is_some_and(|(top, _)| Path::new("/").join(top).is_dir());
    }
    if path.starts_with(['.', '~']) {
        return true;
    }
    let ending = Path::new(path).extension().is_some_and(|ending| ending.len() <= 5);
    let top = path.split('/').next().unwrap_or_default();
    // Of `src/x.rs`, `src` has to be there. If not, it can be a file of another place.
    ending && [places.project.as_path(), folder].iter().any(|from| from.join(top).is_dir())
}

/// The name in `/name`, if it is that of a command.
fn slash(span: &str) -> Option<&str> {
    let name = span.strip_prefix('/')?.split_whitespace().next()?;
    let fine = name.starts_with(|one: char| one.is_ascii_lowercase())
        && name.chars().all(|one| one.is_ascii_lowercase() || one.is_ascii_digit() || one == '-' || one == ':');
    fine.then_some(name)
}

/// Why a command cannot run: its script or its target is not in the files of the project.
fn missing_task(command: &str, places: &Places) -> Option<String> {
    let words: Vec<&str> = command.split_whitespace().collect();
    let read = |name: &str| std::fs::read_to_string(places.project.join(name)).ok().filter(|text| text.len() < 4 << 20);
    let plain = |name: &&&str| {
        name.chars().all(|one| one.is_ascii_alphanumeric() || "-_:.".contains(one)) && !name.starts_with('-')
    };
    match words.as_slice() {
        ["npm" | "pnpm" | "yarn" | "bun", "run", name, ..] => {
            let name = Some(name).filter(plain)?;
            let package: Value = serde_json::from_str(&read("package.json")?).ok()?;
            let there = package.get("scripts").and_then(|scripts| scripts.get(*name)).is_some();
            // Several packages in one repository each have scripts of their own.
            let several = package.get("workspaces").is_some() || places.project.join("pnpm-workspace.yaml").exists();
            (!there && !several && !places.project.join(name).exists())
                .then(|| format!("it names the script `{}`, which is not in package.json", clean::text(name)))
        }
        ["make", name, ..] => {
            let name = Some(name).filter(plain)?;
            let file = ["GNUmakefile", "makefile", "Makefile"].iter().find_map(|file| read(file))?;
            // A file that includes others, or makes targets from patterns, can have it anywhere.
            let open = file
                .lines()
                .any(|line| line.starts_with(['%', '-']) || line.contains("include ") || line.contains("$("));
            let target = |line: &str| {
                let before = line.split(':').next().filter(|_| line.contains(':') && !line.starts_with(['\t', '#']));
                before.is_some_and(|names| names.split_whitespace().any(|one| one == *name))
            };
            (!open && !file.lines().any(target))
                .then(|| format!("it names the target `{}`, which is not in the Makefile", clean::text(name)))
        }
        [script, ..] if script.starts_with("./") && path_in(script).is_some() => {
            (!places.project.join(script).exists())
                .then(|| format!("it runs `{}`, which is not there", clean::text(script)))
        }
        _ => None,
    }
}
