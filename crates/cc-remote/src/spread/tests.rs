//! The tests of a workspace: built once, here, and run in parts wherever there is somebody free.

use super::cargo::{Made, Workspace, hear, made};
use super::machines::{Machine, Need, gather, variables};
use super::share::Attempt;
use super::work::{Ran, Work, end_of};
use super::{Begin, Done, Options, Part, Report, Share, Task, Who, in_parts, sane};
use crate::run::{Times, ms};
use anyhow::{Context, Result, bail};
use cc_cache::files::{Input, Patterns};
use lab_core::Observed;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// How long this machine has to build all of it.
const BUILD: Duration = Duration::from_secs(4 * 3600);
/// Where the archive of nextest goes.
const ARCHIVE: &str = "a/tests.tar.zst";

/// Who runs the tests.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, clap::ValueEnum)]
pub enum Runner {
    /// nextest if every machine has the same version, and if not the test programs.
    #[default]
    Auto,
    /// nextest. Machines without it do not take part.
    Nextest,
    /// The test programs of Cargo themselves, each one whole.
    Plain,
}

/// How to run tests.
#[derive(Debug, Clone, Default)]
pub struct TestOptions {
    /// Who runs them.
    pub runner: Runner,
    /// With nextest, in how many parts. Three for each machine if nobody says.
    pub parts: Option<u32>,
    /// A profile of nextest.
    pub nextest_profile: Option<String>,
    /// Whether what fails on another machine runs again here, and then only that counts.
    pub again_here: bool,
}

/// Builds the tests of a workspace once and runs them in parts on these machines.
pub fn tests(options: &Options, how: &TestOptions) -> Result<Report> {
    sane(options)?;
    let start = Instant::now();
    let space = Workspace::find(&options.folder)?;
    space.chosen(&options.select)?;
    let stage = tempfile::tempdir()?;
    let alone = options.who == Who::Here;
    // `w` is the workspace, wherever it is.
    std::os::unix::fs::symlink(&space.workspace_root, stage.path().join("w"))?;
    let tree = if options.hosts.is_empty() || alone { Vec::new() } else { space.tree(&options.leave_out)? };
    let only_here;
    let options = if alone {
        only_here = Options { hosts: Vec::new(), here: true, ..options.clone() };
        &only_here
    } else {
        options
    };
    let (mut machines, mut refused) = gather(options, &space.workspace_root, stage.path(), &tree, Need::Run)?;
    let mut notes = Vec::new();

    let ours = match machines.first() {
        Some(Machine { host: None, nextest, .. }) => nextest.clone(),
        // This machine does not take part, but it is the one that builds.
        _ => version_here(),
    };
    let nextest = match how.runner {
        Runner::Plain => false,
        Runner::Nextest if ours.is_empty() => bail!("there is no cargo-nextest here"),
        Runner::Nextest => {
            for one in machines.extract_if(.., |one| one.nextest != ours) {
                refused.insert(one.name, format!("its nextest is another one: `{}`, and here `{ours}`", one.nextest));
            }
            if machines.is_empty() {
                bail!("no machine has {ours}");
            }
            true
        }
        Runner::Auto => {
            let without: Vec<_> =
                machines.iter().filter(|one| one.nextest != ours).map(|one| one.name.as_str()).collect();
            if ours.is_empty() {
                notes.push("there is no cargo-nextest here, so each test program is one part".to_owned());
            } else if !without.is_empty() {
                notes.push(format!("{} has not {ours}, so each test program is one part", without.join(", ")));
            }
            !ours.is_empty() && without.is_empty()
        }
    };
    let looked = ms(start);

    let time = options.time;
    let common = Common { options, how, space: &space, stage: stage.path(), tree, time };
    if nextest {
        let mut command = Command::new("cargo-nextest");
        command.args(["nextest", "run", "--no-run"]).args(nextest_args(options)).current_dir(&space.workspace_root);
        let (_, build_ms) = hear(&mut command, BUILD, true)?;
        let pack = Instant::now();
        std::fs::create_dir(stage.path().join("a"))?;
        if !alone {
            let mut command = Command::new("cargo-nextest");
            command.args(["nextest", "archive", "--archive-file"]).arg(stage.path().join(ARCHIVE));
            command.args(nextest_args(options)).current_dir(&space.workspace_root);
            hear(&mut command, BUILD, false)?;
        }
        let archive = if alone { Vec::new() } else { Patterns::new(&["a".to_owned()])?.read(stage.path())?.files };
        let parts = how.parts.map_or(machines.len() * 3, |many| many as usize);
        let prepare_ms = looked + ms(pack);
        let begin = Begin { what: "tests", how: "nextest", refused, notes, build_ms, prepare_ms };
        return in_parts(options, &Nextest { common, archive, parts }, &machines, begin);
    }

    if how.nextest_profile.is_some() || how.parts.is_some() {
        notes.push("without nextest there are no profiles of it, and as many parts as test programs".to_owned());
    }
    let mut command = Command::new("cargo");
    command.args(["test", "--no-run", "--tests", "--message-format=json-render-diagnostics"]);
    command.args(plain_args(options)).current_dir(&space.workspace_root);
    let (said, build_ms) = hear(&mut command, BUILD, true)?;
    let pack = Instant::now();
    let made = made(&String::from_utf8(said).context("Cargo says something that is not text")?);
    let programs = Plain::new(common, made)?;
    let prepare_ms = looked + ms(pack);
    let begin = Begin { what: "tests", how: "plain", refused, notes, build_ms, prepare_ms };
    in_parts(options, &programs, &machines, begin)
}

fn version_here() -> String {
    let mut command = Command::new("cargo-nextest");
    let said = hear(command.args(["nextest", "--version"]), Duration::from_secs(60), false);
    let said = said.map(|(said, _)| String::from_utf8_lossy(&said).into_owned()).unwrap_or_default();
    said.lines().next().unwrap_or_default().trim().to_owned()
}

fn nextest_args(options: &Options) -> Vec<String> {
    let mut all = options.select.which();
    all.extend(options.select.how("--cargo-profile"));
    all
}

fn plain_args(options: &Options) -> Vec<String> {
    let mut all = options.select.which();
    all.extend(options.select.how("--profile"));
    all
}

/// What both ways have.
struct Common<'a> {
    options: &'a Options,
    how: &'a TestOptions,
    space: &'a Workspace,
    stage: &'a Path,
    tree: Vec<Input>,
    time: Duration,
}

impl Common<'_> {
    fn root(&self) -> Result<String> {
        text(&self.space.workspace_root)
    }

    fn there(&self, machine: &Machine, mut work: Work) -> Result<Ran> {
        let Some(host) = &machine.host else { return work.here(self.time) };
        work.env.extend(variables(self.options, host)?);
        work.files.extend(self.tree.iter().cloned());
        work.there(&self.options.ssh, host, self.stage, self.time)
    }

    /// What counts of a part that has a result.
    fn counts(&self, machine: &Machine, done: Done) -> Attempt<Done> {
        if done.fine || !self.how.again_here || machine.host.is_none() {
            return Attempt::Done(done);
        }
        let which =
            if done.failures.is_empty() { "it failed".to_owned() } else { done.failures.join(", ") + " failed" };
        Attempt::OnlyHere(format!("{which} there, and what this machine says is what counts"))
    }

    /// Runs a command of Cargo that has to end well, and says what it took.
    fn time(&self, command: &mut Command) -> Result<f64> {
        Ok(hear(command.current_dir(&self.space.workspace_root), BUILD, false)?.1)
    }

    /// If this machine did some parts, the others would take as long here.
    fn guess(&self, share: &Share, parts: usize) -> Observed<f64> {
        if share.parts == 0 {
            return Observed::unknown("this machine did no part of it: --compare measures it");
        }
        let each = share.work_ms / share.parts as f64;
        Observed::estimated(each * parts as f64, "every part would take here what those that ran here took on average")
    }
}

fn text(path: &Path) -> Result<String> {
    Ok(path.to_str().with_context(|| format!("{} is not text", path.display()))?.to_owned())
}

/// Parts of an archive of nextest.
struct Nextest<'a> {
    common: Common<'a>,
    archive: Vec<Input>,
    parts: usize,
}

/// A line of what nextest says of each test, as libtest would.
#[derive(Debug, Deserialize)]
struct TestEvent {
    #[serde(rename = "type")]
    kind: String,
    event: String,
    #[serde(default)]
    name: String,
}

/// What a run of nextest says: the tests that ended, and of them those that failed.
fn events(said: &str) -> (Vec<String>, Vec<String>) {
    let (mut ran, mut failed) = (Vec::new(), Vec::new());
    for line in said.lines() {
        let Ok(event) = serde_json::from_str::<TestEvent>(line) else { continue };
        if event.kind != "test" || !["ok", "failed"].contains(&event.event.as_str()) {
            continue;
        }
        // A test that had to try again has how many times at the end: `name#2`.
        let name = match event.name.rsplit_once('#') {
            Some((name, times)) if !times.is_empty() && times.bytes().all(|one| one.is_ascii_digit()) => {
                name.to_owned()
            }
            _ => event.name,
        };
        if event.event == "failed" {
            failed.push(name.clone());
        }
        ran.push(name);
    }
    (ran, failed)
}

/// `nextest list --message-format json`.
#[derive(Debug, Deserialize)]
struct List {
    #[serde(rename = "rust-suites")]
    suites: BTreeMap<String, Suite>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Suite {
    package_name: String,
    binary_name: String,
    #[serde(default)]
    testcases: BTreeMap<String, Case>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "kebab-case")]
struct Case {
    filter_match: Match,
}

#[derive(Debug, Deserialize)]
struct Match {
    status: String,
}

/// The tests that have to run, with the names that [`events`] gives them.
fn listed(said: &[u8]) -> Result<Vec<String>> {
    let list: List = serde_json::from_slice(said).context("nextest does not list the tests as we know")?;
    let suites = list.suites.values();
    let of = |suite: &Suite| -> Vec<String> {
        let run = suite.testcases.iter().filter(|(_, case)| case.filter_match.status == "matches");
        run.map(|(name, _)| format!("{}::{}${name}", suite.package_name, suite.binary_name)).collect()
    };
    Ok(suites.flat_map(of).collect())
}

/// What is wrong between the tests that there are and those that ended: each one has to be there once.
fn once_each(there_are: &[String], ran: &[String]) -> Vec<String> {
    let mut count = BTreeMap::<&str, i64>::new();
    for name in there_are {
        *count.entry(name).or_default() += 1;
    }
    for name in ran {
        *count.entry(name).or_default() -= 1;
    }
    let names = |which: fn(i64) -> bool| {
        let all: Vec<_> = count.iter().filter(|(_, many)| which(**many)).map(|(name, _)| *name).collect();
        let some = all.iter().take(5).copied().collect::<Vec<_>>().join(", ");
        (all.len(), some)
    };
    let mut wrong = Vec::new();
    let (missing, some) = names(|many| many > 0);
    if missing > 0 {
        wrong.push(format!("{missing} tests have not run, such as {some}"));
    }
    let (extra, some) = names(|many| many < 0);
    if extra > 0 {
        wrong.push(format!("{extra} tests ran and are not in the list, or ran twice, such as {some}"));
    }
    wrong
}

impl Task for Nextest<'_> {
    fn parts(&self) -> usize {
        self.parts
    }

    fn name(&self, part: usize) -> String {
        format!("part {} of {}", part + 1, self.parts)
    }

    fn only_here(&self, _: usize) -> bool {
        false
    }

    fn attempt(&self, machine: &Machine, part: usize) -> Result<(Attempt<Done>, Times)> {
        let (root, archive) = match machine.host {
            None => (self.common.root()?, text(&self.common.stage.join(ARCHIVE))?),
            Some(_) => ("w".to_owned(), ARCHIVE.to_owned()),
        };
        let profile = self.common.how.nextest_profile.clone().unwrap_or_default();
        let args = vec![root, archive, format!("{}/{}", part + 1, self.parts), profile];
        let work = Work { script: include_str!("nextest.sh"), args, files: self.archive.clone(), ..Default::default() };
        let ran = self.common.there(machine, work)?;
        // 100 is that some test failed. Anything else is not about the tests.
        if ![0, 100].contains(&ran.code) && !ran.late {
            bail!("nextest ended with {}: {}", ran.code, ran.last_words());
        }
        let (all, failures) = events(&ran.text("events")?);
        let fine = ran.code == 0 && !ran.late;
        let mut said = (!fine).then(|| ran.last_words());
        if ran.late {
            said = Some(format!("its time was over\n{}", said.unwrap_or_default()));
        }
        let failed = failures.len() as u64;
        let passed = all.len() as u64 - failed;
        let done = Done { fine, passed: Some(passed), failed: Some(failed), failures, said, artifact: None, ran: all };
        Ok((self.common.counts(machine, done), ran.times))
    }

    fn alone(&self) -> Result<f64> {
        let mut command = Command::new("cargo-nextest");
        command
            .args(["nextest", "run", "--no-fail-fast", "--no-tests", "pass"])
            .args(nextest_args(self.common.options));
        if let Some(profile) = &self.common.how.nextest_profile {
            command.args(["--profile", profile]);
        }
        self.common.time(&mut command)
    }

    fn check(&self, parts: &[Part]) -> Result<Vec<String>> {
        let mut command = Command::new("cargo-nextest");
        command.args(["nextest", "list", "--message-format", "json", "--archive-file"]);
        command.arg(self.common.stage.join(ARCHIVE)).arg("--workspace-remap").arg(&self.common.space.workspace_root);
        if let Some(profile) = &self.common.how.nextest_profile {
            command.args(["--profile", profile]);
        }
        command.current_dir(&self.common.space.workspace_root);
        let (said, _) = hear(&mut command, BUILD, false)?;
        let ran: Vec<_> = parts.iter().flat_map(|part| part.done.ran.iter().cloned()).collect();
        Ok(once_each(&listed(&said)?, &ran))
    }

    fn guess(&self, share: &Share) -> Observed<f64> {
        self.common.guess(share, self.parts)
    }
}

/// One test program of Cargo.
struct Program {
    name: String,
    /// Its place here, and there.
    path: [String; 2],
    /// The folder of its package here, and there.
    folder: [String; 2],
    /// Variables with paths, here and there. Cargo gives them to a test too.
    paths: [Vec<String>; 2],
    env: BTreeMap<String, String>,
    files: Vec<Input>,
    only_here: bool,
}

struct Plain<'a> {
    common: Common<'a>,
    programs: Vec<Program>,
}

/// Where the loader looks for libraries.
const LOADER: &str = if cfg!(target_os = "macos") { "DYLD_FALLBACK_LIBRARY_PATH" } else { "LD_LIBRARY_PATH" };

impl<'a> Plain<'a> {
    fn new(common: Common<'a>, made: Made) -> Result<Self> {
        let stage = common.stage;
        std::fs::create_dir_all(stage.join("t/deps"))?;
        // Everything goes with another name and stays where it is.
        let put = |path: &Path, to: &str| -> Result<()> {
            let to = stage.join(to);
            if std::fs::symlink_metadata(&to).is_err() {
                std::os::unix::fs::symlink(path, to)?;
            }
            Ok(())
        };
        let mut programs = Vec::new();
        for program in made.programs.iter().filter(|one| one.test) {
            let package = common.space.packages.iter().find(|one| one.id == program.package);
            let package = package.context("Cargo made a test of a package that it did not name before")?;
            let own = package.folder();
            let folder = own.strip_prefix(&common.space.workspace_root);
            let mut only_here = folder.is_err() || program.target.is("proc-macro");
            let file = program.path.file_name().and_then(|name| name.to_str()).context("a program has no name")?;
            let there = format!("t/deps/{file}");
            put(&program.path, &there)?;
            let mut wanted = vec![there.clone()];
            let there_folder = match folder {
                Ok(path) if path.as_os_str().is_empty() => "w".to_owned(),
                Ok(path) => format!("w/{}", text(path)?),
                Err(_) => String::new(),
            };
            let mut paths = [
                vec![format!("CARGO_MANIFEST_DIR={}", text(own)?)],
                vec![format!("CARGO_MANIFEST_DIR={there_folder}")],
            ];
            for bin in made.programs.iter().filter(|one| !one.test && one.package == package.id && one.target.is("bin"))
            {
                let name = &bin.target.name;
                let there = format!("t/{name}");
                // Two packages can have a program with the same name.
                if stage.join(&there).exists() && std::fs::read_link(stage.join(&there))? != bin.path {
                    only_here = true;
                }
                put(&bin.path, &there)?;
                paths[0].push(format!("CARGO_BIN_EXE_{name}={}", text(&bin.path)?));
                paths[1].push(format!("CARGO_BIN_EXE_{name}={there}"));
                wanted.push(there);
            }
            if let Some(out) = made.out_dirs.get(&package.id) {
                paths[0].push(format!("OUT_DIR={}", text(out)?));
            }
            paths[0].push(format!("{LOADER}={}", libraries(&common, &made, program)?));
            let env = [("CARGO_PKG_NAME", &package.name), ("CARGO_PKG_VERSION", &package.version)];
            // Without other machines nobody has to read them.
            let files = if common.tree.is_empty() { vec![] } else { Patterns::new(&wanted)?.read(stage)?.files };
            let kind = program.target.kind.first().map_or("", String::as_str);
            programs.push(Program {
                name: format!("{} {kind} {}", package.name, program.target.name),
                path: [text(&program.path)?, there],
                folder: [text(own)?, there_folder],
                paths,
                env: env.map(|(name, value)| (name.to_owned(), value.clone())).into(),
                files,
                only_here,
            });
        }
        Ok(Self { common, programs })
    }
}

/// The folders of libraries that Cargo tells the loader for a program that runs here.
fn libraries(common: &Common<'_>, made: &Made, program: &super::cargo::Program) -> Result<String> {
    let mut all: Vec<PathBuf> = Vec::new();
    all.extend(program.path.parent().map(Path::to_owned));
    all.extend(program.path.parent().and_then(Path::parent).map(Path::to_owned));
    all.extend(made.libraries.iter().filter(|path| path.starts_with(&common.space.target_directory)).cloned());
    let mut rustc = Command::new("rustc");
    rustc.args(["--print", "target-libdir"]).current_dir(&common.space.workspace_root);
    let (said, _) = hear(&mut rustc, Duration::from_secs(60), false)?;
    all.push(String::from_utf8_lossy(&said).trim().into());
    if let Some(before) = std::env::var_os(LOADER) {
        all.extend(std::env::split_paths(&before));
    } else if cfg!(target_os = "macos") {
        // What the loader does when nobody says.
        all.extend(["/usr/local/lib".into(), "/usr/lib".into()]);
    }
    text(Path::new(&std::env::join_paths(all)?))
}

/// What a test program of Rust says at the end. Nothing if it is another kind of program.
fn result(said: &str) -> Option<(u64, u64, Vec<String>)> {
    let (mut passed, mut failed, mut seen, mut failures) = (0, 0, false, Vec::new());
    for line in said.lines() {
        if let Some(rest) = line.strip_prefix("test result: ") {
            let number = |word: &str| -> Option<u64> {
                let part = rest.split([';', '.']).find_map(|part| part.trim().strip_suffix(word))?;
                part.trim().parse().ok()
            };
            if let (Some(one), Some(other)) = (number(" passed"), number(" failed")) {
                (passed, failed, seen) = (passed + one, failed + other, true);
            }
        } else if let Some(name) = line.strip_prefix("test ").and_then(|rest| rest.strip_suffix(" ... FAILED")) {
            failures.push(name.to_owned());
        }
    }
    seen.then_some((passed, failed, failures))
}

impl Task for Plain<'_> {
    fn parts(&self) -> usize {
        self.programs.len()
    }

    fn name(&self, part: usize) -> String {
        self.programs[part].name.clone()
    }

    fn only_here(&self, part: usize) -> bool {
        self.programs[part].only_here
    }

    fn attempt(&self, machine: &Machine, part: usize) -> Result<(Attempt<Done>, Times)> {
        let program = &self.programs[part];
        let at = usize::from(machine.host.is_some());
        let mut args = vec![program.folder[at].clone(), program.path[at].clone()];
        args.extend(program.paths[at].iter().cloned());
        let (env, files) = (program.env.clone(), program.files.clone());
        let ran = self.common.there(machine, Work { script: include_str!("tests.sh"), args, env, files })?;
        // The program did not even begin.
        if [126, 127].contains(&ran.code) && !ran.late {
            bail!("{} does not start: {}", program.name, ran.last_words());
        }
        let said = ran.text("said")?;
        let fine = ran.code == 0 && !ran.late;
        let (passed, failed, failures) = match result(&said) {
            Some((passed, failed, failures)) => (Some(passed), Some(failed), failures),
            None => (None, None, Vec::new()),
        };
        let why = if ran.late { "its time was over".to_owned() } else { format!("it ended with {}", ran.code) };
        let said = (!fine).then(|| format!("{}\n{why}", end_of(&said, 40)));
        let done = Done { fine, passed, failed, failures, said, artifact: None, ran: Vec::new() };
        Ok((self.common.counts(machine, done), ran.times))
    }

    fn alone(&self) -> Result<f64> {
        let mut command = Command::new("cargo");
        self.common.time(command.args(["test", "--no-fail-fast", "--tests"]).args(plain_args(self.common.options)))
    }

    fn check(&self, _: &[Part]) -> Result<Vec<String>> {
        Ok(Vec::new())
    }

    fn guess(&self, share: &Share) -> Observed<f64> {
        self.common.guess(share, self.programs.len())
    }
}

#[cfg(test)]
mod checks {
    use super::*;

    #[test]
    fn what_nextest_says_of_each_test() {
        let said = r#"{"type":"suite","event":"started","test_count":3,"nextest":{"crate":"a","test_binary":"a","kind":"lib"}}
{"type":"test","event":"started","name":"a::a$one"}
{"type":"test","event":"ok","name":"a::a$one","exec_time":0.004}
{"type":"test","event":"ignored","name":"a::a$slow"}
{"type":"test","event":"failed","name":"a::t$deep::r#fn#2","exec_time":0.1,"stdout":"it is not"}
{"type":"suite","event":"failed","passed":1,"failed":1,"ignored":1,"measured":0,"filtered_out":0,"exec_time":0.1}"#;
        let (ran, failed) = events(said);
        assert_eq!((ran.len(), failed.as_slice()), (2, &["a::t$deep::r#fn".to_owned()][..]));
        let case =
            |status: &str| format!(r#"{{"kind":"test","ignored":false,"filter-match":{{"status":"{status}"}}}}"#);
        let list = format!(
            r#"{{"rust-build-meta":{{}},"test-count":3,"rust-suites":{{
                "a":{{"package-name":"a","binary-name":"a","status":"listed","testcases":{{"one":{},"slow":{}}}}},
                "a::t":{{"package-name":"a","binary-name":"t","testcases":{{"deep::r#fn":{}}}}}}}}}"#,
            case("matches"),
            case("mismatch"),
            case("matches")
        );
        let there_are = listed(list.as_bytes()).unwrap();
        assert!(once_each(&there_are, &ran).is_empty(), "{there_are:?}");
        assert!(once_each(&there_are, &ran[..1])[0].contains("1 tests have not run"));
        let twice = [ran.clone(), ran[..1].to_vec()].concat();
        assert!(once_each(&there_are, &twice)[0].contains("ran twice, such as a::a$one"));
    }

    #[test]
    fn what_a_test_program_says() {
        let said = "running 2 tests\ntest a ... ok\ntest b::c ... FAILED\n\n\
                    test result: FAILED. 1 passed; 1 failed; 3 ignored; 0 measured; 0 filtered out; finished in 0.00s\n";
        assert_eq!(result(said), Some((1, 1, vec!["b::c".to_owned()])));
        assert_eq!(result("all fine\n"), None);
    }
}
