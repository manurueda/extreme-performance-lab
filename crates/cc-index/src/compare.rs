//! The same questions to several tools: how long each one takes, how much there is to read in its answer, and how much
//! of it is right.

use crate::filter::Filter;
use crate::index::{Index, Name, Page, Store};
use crate::lsp::{Place, Server};
use crate::pattern::{Options, Pattern};
use crate::process::{Done, run};
use crate::symbols::Language;
use crate::{Source, estimated_tokens};
use anyhow::{Context, Result, bail};
use lab_core::measure::{Measure, Unit};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// A file with questions.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Questions {
    /// Each of them.
    #[serde(rename = "question")]
    pub questions: Vec<Question>,
}

/// What somebody wants to know.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Question {
    /// What to call it in the results.
    pub name: String,
    /// What is asked about `find`.
    pub ask: Ask,
    /// An expression, if the question is about text. If not, a name.
    pub find: String,
    /// `find` is the text itself and not an expression.
    #[serde(default)]
    pub literal: bool,
    /// Upper and lower case are the same.
    #[serde(default)]
    pub ignore_case: bool,
    /// Only whole words.
    #[serde(default)]
    pub word: bool,
    /// The language of the code, which ast-grep needs to know.
    #[serde(default)]
    pub language: Option<Language>,
    /// A place where the name is, as `path:line:column` from 1. rust-analyzer asks from there. Without it, from where
    /// it finds a definition with that name.
    #[serde(default)]
    pub at: Option<String>,
    /// The pattern for ast-grep. Without it, the name.
    #[serde(default)]
    pub ast_grep: Option<String>,
    /// The right answer: `path:line` of each place. Without it, and only for text, what reading every file says.
    #[serde(default)]
    pub expect: Option<Vec<String>>,
}

/// What can be asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Ask {
    /// The lines where it matches.
    Text,
    /// Where it is defined.
    Definition,
    /// Where it is used, without its definitions.
    References,
}

impl Question {
    fn options(&self) -> Options {
        if self.ask == Ask::Text {
            Options { literal: self.literal, ignore_case: self.ignore_case, word: self.word }
        } else {
            // What whoever has only text does to look for a name.
            Options { literal: true, ignore_case: false, word: true }
        }
    }

    fn ask_name(&self) -> &'static str {
        match self.ask {
            Ask::Text => "text",
            Ask::Definition => "definition",
            Ask::References => "references",
        }
    }
}

/// How to compare.
#[derive(Debug, Clone)]
pub struct Settings {
    /// The code.
    pub root: PathBuf,
    /// How many times each tool is asked when it is warm.
    pub repeats: usize,
    /// How long one question can take, and how long rust-analyzer has to read the code.
    pub limit: Duration,
    /// Our own program, to start it as the others are started. Without it, only the index that stays open is asked.
    pub program: Option<PathBuf>,
    /// rust-analyzer, or whatever else speaks its protocol and says when it is ready as it does.
    pub language_server: Vec<String>,
}

/// Lines of files: `path` and line.
type Lines = BTreeSet<(String, u64)>;

/// What a tool answered.
struct Found {
    lines: Lines,
    /// How large the answer is that somebody has to read.
    bytes: u64,
    took: Duration,
    notes: Vec<String>,
}

/// One of the tools. Nothing as an answer means that this question is not for it.
trait Tool {
    fn name(&self) -> &'static str;
    fn version(&self) -> String;
    fn ask(&mut self, question: &Question) -> Result<Option<Found>>;
    /// What whoever reads its numbers has to know.
    fn note(&self) -> Option<&'static str> {
        None
    }
    /// How long it took to be ready for the first question, if that is not inside of the time of the question.
    fn getting_ready(&self) -> Duration {
        Duration::ZERO
    }
}

/// Asks everything to every tool that is there. Each measure goes to `tell` as soon as it is complete, and a line for
/// whoever watches goes to `watch`.
pub fn compare(
    questions: &Questions,
    settings: &Settings,
    mut tell: impl FnMut(&Measure) -> Result<()>,
    mut watch: impl FnMut(String),
) -> Result<()> {
    let root = std::fs::canonicalize(&settings.root).with_context(|| settings.root.display().to_string())?;
    let root = crate::git::worktree(&root)?.unwrap_or(root);
    if questions.questions.is_empty() {
        bail!("there are no questions");
    }
    let new = new_folder()?;
    let mut tools: Vec<Box<dyn Tool>> = vec![Box::new(Walk { root: root.clone() })];
    let mut add = |tool: Result<Box<dyn Tool>>, name: &str| match tool {
        Ok(tool) => tools.push(tool),
        Err(why) => watch(format!("without {name}: {why:#}")),
    };
    add(Program::find("ripgrep", "rg", &root, settings), "ripgrep");
    if root.join(".git").exists() {
        add(Program::find("git grep", "git", &root, settings), "git grep");
    }
    add(Program::find("ast-grep", "ast-grep", &root, settings), "ast-grep");
    add(LanguageServer::start(&root, settings), "rust-analyzer");
    if let Some(program) = &settings.program {
        add(
            Ok(Box::new(Ourselves {
                program: program.clone(),
                root: root.clone(),
                lab: new.0.join("a"),
                limit: settings.limit,
            })),
            "",
        );
    }
    let store = Store::open(&new.0.join("b"))?;
    add(Ok(Box::new(Open(Index::new(store, Source::Folder(root.clone()))))), "");

    for question in &questions.questions {
        let expected = match &question.expect {
            Some(expect) => Some(expect.iter().map(|one| place(one)).collect::<Result<Lines>>()?),
            None if question.ask == Ask::Text => Walk { root: root.clone() }.ask(question)?.map(|found| found.lines),
            None => None,
        };
        let mut measures: Vec<Option<Measure>> = tools
            .iter()
            .map(|tool| {
                let measure = Measure::new("index.compare")
                    .label("tool", tool.name())
                    .label("version", tool.version())
                    .label("question", &question.name)
                    .label("ask", question.ask_name());
                Some(measure)
            })
            .collect();
        for round in 0..=settings.repeats {
            // Each round begins with another one, so that nobody always comes after the same.
            for turn in 0..tools.len() {
                let at = (round + turn) % tools.len();
                let Some(measure) = &mut measures[at] else { continue };
                match tools[at].ask(question) {
                    Ok(None) => measures[at] = None,
                    Ok(Some(found)) => {
                        let took = found.took.as_secs_f64() * 1000.0;
                        if round > 0 {
                            measure.sample("warm_ms", Unit::Ms, took);
                            continue;
                        }
                        measure.sample("cold_ms", Unit::Ms, took + tools[at].getting_ready().as_secs_f64() * 1000.0);
                        measure.sample("answer_bytes", Unit::Bytes, found.bytes as f64);
                        measure.sample("answer_tokens", Unit::Tokens, estimated_tokens(found.bytes) as f64);
                        measure.sample("lines", Unit::Count, found.lines.len() as f64);
                        if let Some(expected) = &expected {
                            let right = found.lines.intersection(expected).count() as f64;
                            if !found.lines.is_empty() {
                                measure.sample("precision", Unit::Ratio, right / found.lines.len() as f64);
                            }
                            if !expected.is_empty() {
                                measure.sample("recall", Unit::Ratio, right / expected.len() as f64);
                            }
                        }
                        measure.notes.extend(found.notes);
                        measure.notes.extend(tools[at].note().map(str::to_owned));
                    }
                    Err(problem) => {
                        // The kind of failure is a label, and what happened is for people.
                        measure.failed("no answer");
                        if round == 0 {
                            measure.notes.push(lab_core::private::scrub(&format!("{problem:#}")));
                        }
                    }
                }
            }
        }
        for mut measure in measures.into_iter().flatten() {
            measure.notes.push("tokens are estimated: one for every 3.5 bytes".to_owned());
            measure.notes.push(
                "cold is the first question of this comparison; the system can have the files in memory".to_owned(),
            );
            tell(&measure)?;
        }
    }
    Ok(())
}

fn place(text: &str) -> Result<(String, u64)> {
    let place = text.rsplit_once(':').and_then(|(path, line)| Some((path.to_owned(), line.parse().ok()?)));
    place.with_context(|| format!("{text:?} is not `path:line`"))
}

/// A folder that goes away with what is in it.
struct Folder(PathBuf);

fn new_folder() -> Result<Folder> {
    use std::os::unix::fs::DirBuilderExt;
    let folder = std::env::temp_dir().join(format!("cc-index-{}", lab_core::RunId::fresh()));
    std::fs::DirBuilder::new().mode(0o700).create(&folder).with_context(|| folder.display().to_string())?;
    Ok(Folder(folder))
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Reads every file, and looks for it in each one.
struct Walk {
    root: PathBuf,
}

impl Tool for Walk {
    fn name(&self) -> &'static str {
        "walk"
    }

    fn version(&self) -> String {
        env!("CARGO_PKG_VERSION").to_owned()
    }

    fn ask(&mut self, question: &Question) -> Result<Option<Found>> {
        let pattern = Pattern::new(&question.find, &question.options())?;
        let started = Instant::now();
        // The list alone, with nothing from before, reads everything.
        let files = crate::files::Files::list(&Source::Folder(self.root.clone()), None, &|_, _| ())?;
        let some: Vec<_> = files.entries.iter().filter(|entry| entry.left_out.is_none()).collect();
        let all = crate::files::in_parallel(&some, |entry| {
            let content = std::fs::read(files.root.join(&entry.path)).unwrap_or_default();
            let mut lines = Vec::new();
            pattern.lines(&content, |line| {
                lines.push((entry.path.clone(), line.number, line.text.len() as u64));
                true
            });
            Ok(lines)
        })?;
        let all: Vec<_> = all.into_iter().flatten().collect();
        let bytes = all.iter().map(|(path, line, text)| path.len() as u64 + line.to_string().len() as u64 + text + 3);
        Ok(Some(Found {
            bytes: bytes.sum(),
            lines: all.iter().map(|(path, line, _)| (path.clone(), *line)).collect(),
            took: started.elapsed(),
            notes: Vec::new(),
        }))
    }
}

/// A program that is started for each question.
struct Program {
    name: &'static str,
    program: PathBuf,
    version: String,
    root: PathBuf,
    limit: Duration,
}

impl Program {
    fn find(name: &'static str, program: &str, root: &Path, settings: &Settings) -> Result<Box<dyn Tool>> {
        let program = which(program).with_context(|| format!("{program} is not installed"))?;
        let done = run(Command::new(&program).arg("--version"), Duration::from_secs(20))?;
        let version = String::from_utf8_lossy(&done.out).lines().next().unwrap_or_default().trim().to_owned();
        Ok(Box::new(Self { name, program, version, root: root.to_owned(), limit: settings.limit }))
    }

    fn command(&self, question: &Question) -> Option<Command> {
        let options = question.options();
        let mut command = Command::new(&self.program);
        command.current_dir(&self.root);
        match self.name {
            "ripgrep" => {
                command.env_remove("RIPGREP_CONFIG_PATH").args([
                    "--no-config",
                    "--hidden",
                    "--glob=!.git",
                    "--line-number",
                    "--no-heading",
                    "--with-filename",
                    "--color=never",
                    "--null",
                ]);
            }
            "git grep" => {
                command.args(["grep", "--untracked", "--full-name", "-n", "-z", "-I", "--no-color"]);
                command.arg(if options.literal { "-F" } else { "-E" });
            }
            _ => {
                let pattern = match (&question.ast_grep, question.ask) {
                    (Some(pattern), _) => pattern,
                    (None, Ask::References) => &question.find,
                    // To look for text there are others, and to look for a definition one has to say how it looks.
                    (None, _) => return None,
                };
                command.args(["run", "--json=stream", "--color=never"]);
                command.arg(format!("--pattern={pattern}"));
                command.args(question.language.map(|language| format!("--lang={}", language.name())));
                command.arg(".");
                return Some(command);
            }
        }
        if options.ignore_case {
            command.arg("-i");
        }
        if options.word {
            command.arg("-w");
        }
        if options.literal && self.name == "ripgrep" {
            command.arg("-F");
        }
        command.args(["-e", &question.find, "--", "."]);
        Some(command)
    }

    fn lines(&self, out: &[u8]) -> Result<Lines> {
        let mut lines = Lines::new();
        for line in out.split(|byte| *byte == b'\n').filter(|line| !line.is_empty()) {
            let strange = || format!("{} says something that we do not understand", self.name);
            let (path, number) = if self.name == "ast-grep" {
                let found: serde_json::Value = serde_json::from_slice(line).with_context(strange)?;
                let number = found["range"]["start"]["line"].as_u64().with_context(strange)? + 1;
                (found["file"].as_str().with_context(strange)?.to_owned(), number)
            } else {
                // `path\0line:text` from ripgrep, and `path\0line\0text` from Git.
                let mut parts = line.splitn(2, |byte| *byte == 0);
                let path = parts.next().unwrap_or_default();
                let rest = parts.next().with_context(strange)?;
                let digits = rest.iter().position(|byte| !byte.is_ascii_digit()).with_context(strange)?;
                let number = std::str::from_utf8(&rest[..digits])?.parse().with_context(strange)?;
                (String::from_utf8_lossy(path).into_owned(), number)
            };
            lines.insert((path.strip_prefix("./").unwrap_or(&path).to_owned(), number));
        }
        Ok(lines)
    }
}

impl Tool for Program {
    fn name(&self) -> &'static str {
        self.name
    }

    fn version(&self) -> String {
        self.version.clone()
    }

    fn ask(&mut self, question: &Question) -> Result<Option<Found>> {
        let Some(mut command) = self.command(question) else { return Ok(None) };
        let Done { out, took } = run(&mut command, self.limit)?;
        Ok(Some(Found { lines: self.lines(&out)?, bytes: out.len() as u64, took, notes: Vec::new() }))
    }

    fn note(&self) -> Option<&'static str> {
        match self.name {
            "git grep" => Some("its expressions are the extended ones of POSIX, and not those of the others"),
            "ast-grep" => Some("the answer is counted as JSON, which is longer than what it prints for people"),
            _ => None,
        }
    }
}

/// rust-analyzer, which goes on running between questions.
struct LanguageServer {
    server: Server,
    version: String,
    root: PathBuf,
    ready: Duration,
}

impl LanguageServer {
    fn start(root: &Path, settings: &Settings) -> Result<Box<dyn Tool>> {
        let (program, args) = settings.language_server.split_first().context("nobody said which one")?;
        let found = which(program).with_context(|| format!("{program} is not installed"))?;
        if program == "rust-analyzer" && !root.join("Cargo.toml").is_file() {
            bail!("there is no Cargo.toml here");
        }
        // The one of rustup is there although the component is not, and then this fails.
        let mut version = args.is_empty().then(|| run(Command::new(&found).arg("--version"), Duration::from_secs(20)));
        let version = match version.take() {
            Some(done) => String::from_utf8_lossy(&done?.out).trim().to_owned(),
            None => "unknown".to_owned(),
        };
        let started = Instant::now();
        let server = Server::start(&found, args, root, settings.limit)?;
        Ok(Box::new(Self { server, version, root: root.to_owned(), ready: started.elapsed() }))
    }
}

impl Tool for LanguageServer {
    fn name(&self) -> &'static str {
        "rust-analyzer"
    }

    fn version(&self) -> String {
        self.version.clone()
    }

    fn getting_ready(&self) -> Duration {
        self.ready
    }

    fn note(&self) -> Option<&'static str> {
        Some("cold has the time to read the code; it does not run build scripts or macros of the code")
    }

    fn ask(&mut self, question: &Question) -> Result<Option<Found>> {
        if question.ask == Ask::Text || question.language.is_some_and(|language| language != Language::Rust) {
            return Ok(None);
        }
        let started = Instant::now();
        let (places, bytes) = match (&question.at, question.ask) {
            (None, Ask::Definition) => self.server.named(&question.find)?,
            (at, ask) => {
                let from = match at {
                    Some(at) => {
                        let (rest, column) = at.rsplit_once(':').context("`at` is `path:line:column`")?;
                        let (path, line) = place(rest)?;
                        vec![Place { path: self.root.join(path), line, column: column.parse().context("a column")? }]
                    }
                    None => self.server.named(&question.find)?.0,
                };
                let mut all = (Vec::new(), 0);
                for one in &from {
                    let (places, bytes) = match ask {
                        Ask::Definition => self.server.definition(one)?,
                        _ => self.server.references(one)?,
                    };
                    all.0.extend(places);
                    all.1 += bytes;
                }
                all
            }
        };
        let took = started.elapsed();
        let mut lines = Lines::new();
        let (mut outside, mut stale) = (0, 0);
        for place in places {
            // Another copy of this code, or a dependency, is not an answer about this worktree.
            let Ok(path) = place.path.strip_prefix(&self.root) else {
                outside += 1;
                continue;
            };
            // Neither is a place where the file does not say that name now.
            let content = std::fs::read(&place.path).unwrap_or_default();
            let line = content.split(|byte| *byte == b'\n').nth(place.line as usize - 1).unwrap_or_default();
            let here = line.get(place.column as usize - 1..).unwrap_or_default();
            if here.starts_with(question.find.as_bytes()) {
                lines.insert((path.to_string_lossy().into_owned(), place.line));
            } else {
                stale += 1;
            }
        }
        let mut notes = Vec::new();
        if outside > 0 {
            notes.push(format!("{outside} places are outside of this worktree and do not count"));
        }
        if stale > 0 {
            notes.push(format!("{stale} places do not have that name in the files of this worktree, and do not count"));
        }
        Ok(Some(Found { lines, bytes, took, notes }))
    }
}

/// This index, as a program that is started for each question.
struct Ourselves {
    program: PathBuf,
    root: PathBuf,
    lab: PathBuf,
    limit: Duration,
}

impl Tool for Ourselves {
    fn name(&self) -> &'static str {
        "cc-index"
    }

    fn version(&self) -> String {
        env!("CARGO_PKG_VERSION").to_owned()
    }

    fn note(&self) -> Option<&'static str> {
        Some("cold makes the whole index")
    }

    fn ask(&mut self, question: &Question) -> Result<Option<Found>> {
        std::fs::create_dir_all(&self.lab)?;
        let mut command = Command::new(&self.program);
        command.current_dir(&self.root).arg("--lab").arg(&self.lab).arg(match question.ask {
            Ask::Text => "search",
            Ask::Definition => "symbols",
            Ask::References => "refs",
        });
        let options = question.options();
        if question.ask == Ask::Text {
            for (yes, option) in [(options.literal, "-F"), (options.ignore_case, "-i"), (options.word, "-w")] {
                command.args(yes.then_some(option));
            }
        } else if let Some(language) = question.language {
            command.args(["--language", language.name()]);
        }
        command.arg(format!("--limit={}", crate::index::LARGEST_PAGE)).args(["--", &question.find]);
        let Done { out, took } = run(&mut command, self.limit)?;
        let mut lines = Lines::new();
        for line in String::from_utf8_lossy(&out).lines() {
            let mut parts = line.splitn(4, ':');
            if let (Some(path), Some(number)) = (parts.next(), parts.next().and_then(|line| line.parse().ok())) {
                lines.insert((path.to_owned(), number));
            }
        }
        Ok(Some(Found { lines, bytes: out.len() as u64, took, notes: Vec::new() }))
    }
}

/// This index, in a program that stays open, as `cc-mcp serve` does.
struct Open(Index);

impl Tool for Open {
    fn name(&self) -> &'static str {
        "cc-index, open"
    }

    fn version(&self) -> String {
        env!("CARGO_PKG_VERSION").to_owned()
    }

    fn note(&self) -> Option<&'static str> {
        Some("cold makes the whole index; each question looks at the files again; no program is started")
    }

    fn ask(&mut self, question: &Question) -> Result<Option<Found>> {
        let page = Page { limit: crate::index::LARGEST_PAGE, offset: 0 };
        let filter = Filter::new(&[], question.language.filter(|_| question.ask != Ask::Text))?;
        let started = Instant::now();
        let (lines, bytes): (Lines, usize) = match question.ask {
            Ask::Text => {
                let answer = self.0.search(&question.find, &question.options(), &filter, page)?;
                let bytes = serde_json::to_string(&answer)?.len();
                (answer.found.into_iter().map(|one| (one.path, one.line)).collect(), bytes)
            }
            ask => {
                let answer = match ask {
                    Ask::Definition => self.0.definitions(&Name::Is(question.find.clone()), &[], &filter, page)?,
                    _ => self.0.references(&question.find, false, &[], &filter, page)?,
                };
                let bytes = serde_json::to_string(&answer)?.len();
                (answer.found.into_iter().map(|one| (one.path, one.line)).collect(), bytes)
            }
        };
        Ok(Some(Found { lines, bytes: bytes as u64, took: started.elapsed(), notes: Vec::new() }))
    }
}

/// Where a program is, as a shell would find it.
fn which(program: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let runs = |path: &Path| {
        std::fs::metadata(path).is_ok_and(|about| about.is_file() && about.permissions().mode() & 0o111 != 0)
    };
    if program.contains('/') {
        return Some(PathBuf::from(program)).filter(|path| runs(path));
    }
    std::env::split_paths(&std::env::var_os("PATH")?).map(|folder| folder.join(program)).find(|path| runs(path))
}
