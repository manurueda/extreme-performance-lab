//! Whole programs, each one made on one machine, that come back checked.

use super::cargo::{Target, Workspace, hear, made};
use super::machines::{Machine, Need, gather, variables};
use super::share::Attempt;
use super::work::{Ran, Work};
use super::{Begin, Done, Options, Part, Report, Share, Task, Who, go, sane};
use crate::run::{Times, ms};
use anyhow::{Context, Result, bail};
use cc_cache::files::{Input, Patterns, sha_of};
use lab_core::Observed;
use lab_core::private::sha256;
use serde::Serialize;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// How to make programs.
#[derive(Debug, Clone, Default)]
pub struct BuildOptions {
    /// Whether the test programs are made too.
    pub tests: bool,
    /// Where they go. By default `spread/PROFILE` in the target folder.
    pub to: Option<PathBuf>,
    /// Begin from nothing on every machine, and leave nothing for the next time. To compare, it is always so.
    pub cold: bool,
}

/// A program that has its place here.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Artifact {
    /// Where it is.
    pub path: PathBuf,
    /// The SHA-256 of its content.
    pub sha: String,
    /// How large it is.
    pub bytes: u64,
}

/// One program to make.
#[derive(Debug, Clone)]
struct Unit {
    target: Target,
    test: bool,
    /// Its name in the folder where all of them go.
    to: String,
    args: Vec<String>,
}

/// Makes the programs of a workspace on these machines, and puts all of them in one folder.
pub fn build(options: &Options, how: &BuildOptions) -> Result<Report> {
    sane(options)?;
    let start = Instant::now();
    let space = Workspace::find(&options.folder)?;
    let mut notes = Vec::new();
    let units = units(&space, options, how, &mut notes)?;
    let stage = tempfile::tempdir()?;
    let alone = options.who == Who::Here;
    let outside = space.outside();
    let mut options = options.clone();
    if alone {
        options = Options { hosts: Vec::new(), here: true, ..options };
    }
    if !outside.is_empty() && !options.hosts.is_empty() {
        let names: Vec<_> = outside.iter().map(|path| path.display().to_string()).collect();
        bail!("only the workspace goes to other machines, and it needs {}", names.join(", "));
    }
    std::os::unix::fs::symlink(&space.workspace_root, stage.path().join("w"))?;
    let mut tree = if options.hosts.is_empty() { Vec::new() } else { space.tree(&options.leave_out)? };
    let (machines, refused) = gather(&options, &space.workspace_root, stage.path(), &tree, Need::Build)?;
    if machines.iter().any(|one| one.host.is_some()) {
        notes.push(super::WHY_NOT_CRATES.to_owned());
        // The other machine finds out with this what has changed since the last time.
        let line = |file: &Input| {
            let path = file.path.strip_prefix("w/").unwrap_or(&file.path);
            format!("{} {} ./{path}\n", file.sha, if file.executable { 'x' } else { '-' })
        };
        std::fs::create_dir(stage.path().join("m"))?;
        std::fs::write(stage.path().join("m/manifest"), tree.iter().map(line).collect::<String>())?;
        tree.extend(Patterns::new(&["m".to_owned()])?.read(stage.path())?.files);
    }

    let root = text(&space.workspace_root)?;
    let cold = how.cold || options.who != Who::Spread;
    let random = lab_core::RunId::fresh();
    let what = if cold { random.as_str() } else { "" };
    // Another workspace, another folder there. If two were the same, the files of one would go and nothing would be wrong.
    let key = sha256(format!("{root}\0{what}").as_bytes())[..16].to_owned();
    let profile = match options.select.profile() {
        None | Some("dev" | "test") => "debug",
        Some("bench") => "release",
        Some(other) => other,
    };
    let to = how.to.clone().unwrap_or_else(|| space.target_directory.join("spread").join(profile));
    let to = std::path::absolute(to)?;
    std::fs::create_dir_all(&to).with_context(|| to.display().to_string())?;
    let target = if cold { Some(tempfile::tempdir()?) } else { None };
    let task = Build { options: &options, space: &space, units, stage: stage.path(), tree, root, key, to, target };
    let others = machines.clone();
    let prepare_ms = ms(start);
    let begin = Begin { what: "build", how: "cargo", machines, refused, notes, build_ms: 0.0, prepare_ms };
    let report = go(&options, &task, begin);
    if cold {
        for machine in &others {
            // A machine that died does not answer now either, and forgets it by itself in 30 days.
            if let Some(host) = &machine.host {
                let args = vec![task.key.clone()];
                let work = Work { script: include_str!("forget.sh"), args, ..Default::default() };
                let _ = work.there(&options.ssh, host, stage.path(), Duration::from_secs(300));
            }
        }
    }
    report
}

/// The programs that somebody wants.
fn units(space: &Workspace, options: &Options, how: &BuildOptions, notes: &mut Vec<String>) -> Result<Vec<Unit>> {
    let select = &options.select;
    let mut units = Vec::<Unit>::new();
    for package in space.chosen(select)? {
        for target in &package.targets {
            let test = how.tests && target.test && !target.is("example") && !target.is("bench");
            if !target.is("bin") && !test {
                continue;
            }
            let lacks = package.lacks(target, select);
            if !lacks.is_empty() {
                notes.push(format!("{} is left out: it needs --features {}", target.name, lacks.join(",")));
                continue;
            }
            let which: Vec<String> = match (target.is("bin"), target.is("test")) {
                (true, _) => vec!["--bin".to_owned(), target.name.clone()],
                (_, true) => vec!["--test".to_owned(), target.name.clone()],
                _ => vec!["--lib".to_owned()],
            };
            let args = |verb: &[&str]| {
                let mut all: Vec<String> = verb.iter().map(|word| (*word).to_owned()).collect();
                all.push("--message-format=json-render-diagnostics".to_owned());
                all.extend(["--package".to_owned(), package.name.clone()]);
                all.extend(which.iter().cloned());
                all.extend(select.how("--profile"));
                all
            };
            let unit = |test, to, args| Unit { target: target.clone(), test, to, args };
            if target.is("bin") {
                units.push(unit(false, target.name.clone(), args(&["build"])));
            }
            if test {
                let kind = which[0].trim_start_matches('-');
                let to = format!("tests/{}/{kind}-{}", package.name, target.name);
                units.push(unit(true, to, args(&["test", "--no-run"])));
            }
        }
    }
    let mut names: Vec<_> = units.iter().map(|one| one.to.as_str()).collect();
    names.sort_unstable();
    if let Some(two) = names.windows(2).find(|two| two[0] == two[1]) {
        bail!("two packages make `{}`: choose one with --package", two[0]);
    }
    if units.is_empty() {
        bail!("there is no program to make");
    }
    Ok(units)
}

fn text(path: &Path) -> Result<String> {
    Ok(path.to_str().with_context(|| format!("{} is not text", path.display()))?.to_owned())
}

struct Build<'a> {
    options: &'a Options,
    space: &'a Workspace,
    units: Vec<Unit>,
    stage: &'a Path,
    tree: Vec<Input>,
    root: String,
    /// The name of the folder that the other machines keep for this workspace.
    key: String,
    to: PathBuf,
    /// Where this machine builds, if it is not where it always does.
    target: Option<tempfile::TempDir>,
}

/// Whether a program has this path inside. What is made elsewhere has its paths changed to ours, so what is left is what
/// the program itself asked for, and that place is not on this machine.
fn has_inside(program: &Path, place: &str) -> Result<bool> {
    let bytes = std::fs::read(program).with_context(|| program.display().to_string())?;
    Ok(memchr::memmem::find(&bytes, place.as_bytes()).is_some())
}

impl Build<'_> {
    /// Which of the programs that Cargo names is the one of this part: its number.
    fn which(&self, unit: &Unit, ran: &Ran) -> Result<(usize, PathBuf)> {
        let made = made(&ran.text("messages")?);
        let is = |one: &super::cargo::Program| {
            one.test == unit.test && one.target.name == unit.target.name && one.target.kind == unit.target.kind
        };
        let mut found = made.programs.iter().enumerate().filter(|(_, one)| is(one));
        match (found.next(), found.next()) {
            (Some((at, one)), None) => Ok((at, one.path.clone())),
            _ => bail!("Cargo does not say which program is {}", unit.to),
        }
    }

    /// Gives a program its place, whole or not at all.
    fn place(&self, unit: &Unit, from: &Path) -> Result<Artifact> {
        let to = self.to.join(&unit.to);
        let folder = to.parent().context("a program needs a folder")?;
        std::fs::create_dir_all(folder)?;
        let new = tempfile::NamedTempFile::new_in(folder)?;
        let bytes = std::fs::copy(from, new.path()).with_context(|| from.display().to_string())?;
        std::fs::set_permissions(new.path(), std::fs::Permissions::from_mode(0o755))?;
        let sha = sha_of(new.path())?;
        new.persist(&to).with_context(|| to.display().to_string())?;
        Ok(Artifact { path: to, sha, bytes })
    }
}

impl Task for Build<'_> {
    fn parts(&self) -> usize {
        self.units.len()
    }

    fn name(&self, part: usize) -> String {
        self.units[part].to.clone()
    }

    fn only_here(&self, part: usize) -> bool {
        self.units[part].test && self.units[part].target.is("proc-macro")
    }

    fn attempt(&self, machine: &Machine, part: usize) -> Result<(Attempt<Done>, Times)> {
        let unit = &self.units[part];
        let Some(host) = &machine.host else {
            let mut args = vec![self.root.clone()];
            args.extend(unit.args.iter().cloned());
            let mut work = Work { script: include_str!("here.sh"), args, ..Default::default() };
            if let Some(target) = &self.target {
                work.env.insert("CARGO_TARGET_DIR".to_owned(), text(target.path())?);
            }
            let ran = work.here(self.options.time)?;
            if ran.code != 0 || ran.late {
                let why = if ran.late { "its time was over\n" } else { "" };
                let said = Some(format!("{why}{}", ran.last_words()));
                return Ok((Attempt::Done(Done { said, ..Default::default() }), ran.times));
            }
            let (_, path) = self.which(unit, &ran)?;
            let artifact = Some(self.place(unit, &path)?);
            return Ok((Attempt::Done(Done { fine: true, artifact, ..Default::default() }), ran.times));
        };

        let mut args = vec![self.key.clone(), self.root.clone(), text(&self.space.target_directory)?];
        args.extend(unit.args.iter().cloned());
        let env = variables(self.options, host)?;
        let work = Work { script: include_str!("build.sh"), args, env, files: self.tree.clone() };
        let ran = work.there(&self.options.ssh, host, self.stage, self.options.time)?;
        // It can be the program and it can be the machine, that lacks a library. Whoever does it next will say.
        if ran.code != 0 || ran.late {
            let how = if ran.late { "did not end in its time".to_owned() } else { format!("ended with {}", ran.code) };
            bail!("{} {how} there: {}", unit.to, ran.last_words());
        }
        let place = ran.text("place")?.trim().to_owned();
        if place.len() < 5 || !place.starts_with('/') {
            bail!("it does not say where it made {}", unit.to);
        }
        let (at, _) = self.which(unit, &ran)?;
        let program = ran.path(&at.to_string());
        if has_inside(&program, &place)? {
            let why = "the program has a path of that machine inside, which `env!` gives, and here there is nothing";
            return Ok((Attempt::OnlyHere(why.to_owned()), ran.times));
        }
        let artifact = Some(self.place(unit, &program)?);
        Ok((Attempt::Done(Done { fine: true, artifact, ..Default::default() }), ran.times))
    }

    fn alone(&self) -> Result<f64> {
        let target = tempfile::tempdir()?;
        let mut took = 0.0;
        let tests = self.units.iter().any(|unit| unit.test);
        let kinds: [&[&str]; 2] = [&["build", "--bins"], &["test", "--no-run", "--tests"]];
        for words in &kinds[..if tests { 2 } else { 1 }] {
            let mut command = Command::new("cargo");
            command.args(*words).args(self.options.select.which()).args(self.options.select.how("--profile"));
            command.current_dir(&self.space.workspace_root).env("CARGO_TARGET_DIR", target.path());
            took += hear(&mut command, self.options.time, false)?.1;
        }
        Ok(took)
    }

    fn check(&self, parts: &[Part]) -> Result<Vec<String>> {
        // Somebody can have touched what already has its place.
        let mut wrong = Vec::new();
        for artifact in parts.iter().filter_map(|part| part.done.artifact.as_ref()) {
            if sha_of(&artifact.path)? != artifact.sha {
                wrong.push(format!("{} is not what we put there", artifact.path.display()));
            }
        }
        Ok(wrong)
    }

    fn guess(&self, _: &Share) -> Observed<f64> {
        Observed::unknown("programs share libraries, so one does not say what all take: --compare measures it")
    }
}

#[cfg(test)]
mod checks {
    use super::*;

    #[test]
    fn a_path_is_found_wherever_it_is() {
        let place = tempfile::tempdir().unwrap();
        let file = place.path().join("program");
        std::fs::write(&file, b"\x7fELF\0\xff/far/away/kept/k1/work/data\0").unwrap();
        assert!(has_inside(&file, "/far/away/kept/k1").unwrap());
        assert!(!has_inside(&file, "/far/away/kept/k2").unwrap());
    }
}
