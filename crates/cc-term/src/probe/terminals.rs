//! Every terminal that is installed, with the same recording: how long each one takes to start, to read it and to
//! answer, and what it uses.
//!
//! **It opens windows** that take the keyboard for some seconds, so it is only done if somebody asks for it by name.
//!
//! On a Mac each terminal is started from a copy of its application, in a folder that goes away, with an identifier and a
//! configuration of our own. So the windows, the settings and the sessions that somebody has are not touched, and all that
//! runs from the copy is ours to measure and to end. The Tern of Stencil is no copy, and neither is anything on Linux:
//! there only what we started is ours, because its owner can open another one at any moment. The way to start each one is
//! the one of the benchmark of Tern, by Kai Wen Cui (<https://github.com/kaiwencui/tern/blob/main/scripts/bench.sh>).

use crate::Size;
use crate::gate::{Gate, now_ns};
use crate::inside::{self, Job, Report, Whose, step};
use crate::probe::seen::{self, Seen, Watched};
use crate::probe::watch::Watcher;
use crate::probe::{as_if_alone, installed, ourselves, put, short_folder};
use crate::processes;
use crate::recording::Recording;
use crate::rng::Rng;
use crate::signals;
use lab_core::measure::{Measure, Unit};
use rustix::process::Pid;
use std::collections::BTreeSet;
use std::fmt;
use std::fs::DirBuilder;
use std::io::{self, Read};
use std::os::unix::fs::DirBuilderExt as _;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::str::FromStr;
use std::sync::Once;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// How long a terminal can take with everything. A dialog that waits for somebody looks like this too.
const LIMIT: Duration = Duration::from_secs(120);

/// How long the terminal is left alone before the first round.
const SETTLE: Duration = Duration::from_millis(1500);

/// How long the system can take to open one window, and the first window of several to be there.
const TO_OPEN: Duration = Duration::from_secs(30);

/// How much of what a program says when it fails is of use.
const LAST_WORDS: u64 = 400;

/// Where a terminal that stays with us writes its errors.
const SAID: &str = "said";

/// Where the Tern of Stencil has its settings, its sessions and its logs while it is ours, new for each time that it is
/// started. It remembers there that it did not last, and after two times it does not run what it is told.
const TERN: &str = "tern";

/// If no window comes for so long, those that are missing are asked for again.
const QUIET: Duration = Duration::from_secs(3);

/// How the output gets to the terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Way {
    /// As it comes.
    Pass,
    /// Through [our light renderer](crate::render), as with `cc-term render`.
    Render,
}

impl Way {
    /// How it is said.
    pub fn name(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Render => "render",
        }
    }

    /// How many times the renderer draws in a second at most, if there is one.
    pub(crate) fn frames_per_second(self) -> Option<u32> {
        (self == Self::Render).then(|| crate::render::Options::default().frames_per_second)
    }
}

impl fmt::Display for Way {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.name())
    }
}

impl FromStr for Way {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        [Self::Pass, Self::Render].into_iter().find(|way| way.name() == text).ok_or("it can be pass, render".into())
    }
}

/// What to do.
#[derive(Debug, Clone)]
pub struct Options {
    /// How many times each one is started.
    pub rounds: u32,
    /// How many times the recording is written each time.
    pub times: u32,
    /// Round trips of each kind after that.
    pub round_trips: u32,
    /// Only those with these names. None: all.
    pub only: Vec<String>,
    /// Each terminal in each of these ways, taking turns.
    pub ways: Vec<Way>,
    /// And each of those so, taking turns too. None: nobody looks at the window, and nothing is said of it.
    pub seen: Vec<Seen>,
    /// For the order.
    pub seed: u64,
}

/// The terminals that we know how to start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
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
}

impl Kind {
    const ALL: [Self; 6] =
        [Self::Ghostty, Self::Rio, Self::Tern, Self::TernStencil, Self::Alacritty, Self::AppleTerminal];

    /// How it is said.
    pub fn name(self) -> &'static str {
        match self {
            Self::Ghostty => "ghostty",
            Self::Rio => "rio",
            Self::Tern => "tern",
            Self::TernStencil => "tern-stencil",
            Self::Alacritty => "alacritty",
            Self::AppleTerminal => "apple-terminal",
        }
    }

    /// What tells its application from any other one, whatever its name is.
    fn identifier(self) -> &'static str {
        match self {
            Self::Ghostty => "com.mitchellh.ghostty",
            Self::Rio => "com.raphaelamorim.rio",
            Self::Tern => "com.kaicui.tern",
            Self::TernStencil => "so.stencil.tern",
            Self::Alacritty => "org.alacritty",
            Self::AppleTerminal => "com.apple.Terminal",
        }
    }

    /// Its program, where terminals are programs and not applications. Both Terns have the same name, and without an
    /// identifier nobody can tell which one it is.
    fn program(self) -> Option<&'static str> {
        match self {
            Self::Ghostty => Some("ghostty"),
            Self::Rio => Some("rio"),
            Self::Alacritty => Some("alacritty"),
            Self::Tern | Self::TernStencil | Self::AppleTerminal => None,
        }
    }

    /// Whether all the windows that we open are of one process. The others get one process for each window, because from
    /// the command line there is no other way that needs nobody's permission. The Terminal of Apple does not stand that:
    /// of five that started one after another, two ended with an error.
    pub(crate) fn shares(self) -> bool {
        matches!(self, Self::Alacritty | Self::TernStencil | Self::AppleTerminal)
    }
}

/// A terminal that is here.
#[derive(Debug, Clone)]
pub struct Installed {
    /// Which one it is.
    pub kind: Kind,
    /// Its application on a Mac, and its program on others.
    pub path: PathBuf,
    /// Its version, if it says it.
    pub version: Option<String>,
}

/// Those that are installed, and the names of those that are not.
pub fn find() -> (Vec<Installed>, Vec<&'static str>) {
    let apps = if cfg!(target_os = "macos") { applications() } else { Vec::new() };
    let (mut found, mut missing) = (Vec::new(), Vec::new());
    for kind in Kind::ALL {
        let one = if cfg!(target_os = "macos") {
            apps.iter().find(|(identifier, _)| identifier == kind.identifier()).map(|(_, path)| path.clone())
        } else {
            kind.program().and_then(installed)
        };
        match one {
            Some(path) => {
                let version = information(&path, "CFBundleShortVersionString");
                found.push(Installed { kind, path, version });
            }
            None => missing.push(kind.name()),
        }
    }
    (found, missing)
}

/// Every application of a Mac and its identifier.
fn applications() -> Vec<(String, PathBuf)> {
    let home = std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Applications"));
    let folders = ["/Applications", "/Applications/Utilities", "/System/Applications/Utilities"].map(PathBuf::from);
    folders
        .into_iter()
        .chain(home)
        .filter_map(|folder| std::fs::read_dir(folder).ok())
        .flatten()
        .filter_map(|entry| Some(entry.ok()?.path()))
        .filter(|path| path.extension().is_some_and(|extension| extension == "app"))
        .filter_map(|path| Some((information(&path, "CFBundleIdentifier")?, path)))
        .collect()
}

/// What an application says about itself.
fn information(app: &Path, what: &str) -> Option<String> {
    let list = app.join("Contents/Info.plist");
    if !list.is_file() {
        return None;
    }
    let mut command = quiet("/usr/bin/plutil");
    // `output` only listens to what nobody has sent somewhere else.
    command.args(["-extract", what, "raw", "-o", "-"]).arg(list).stdout(Stdio::piped());
    let output = command.output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| text.trim().to_owned()).filter(|text| !text.is_empty())
}

fn quiet(program: &str) -> Command {
    let mut command = Command::new(program);
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    command
}

fn done(command: &mut Command, what: &str) -> io::Result<()> {
    let output = command.stderr(Stdio::piped()).output()?;
    if output.status.success() {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&output.stderr);
    let why = lab_core::private::scrub(why.lines().next().unwrap_or("it does not say why"));
    Err(io::Error::other(format!("{what}: {why}")))
}

/// Those that are installed and that somebody wants, and why the others are not there.
pub(crate) fn chosen(only: &[String]) -> (Vec<Installed>, Vec<String>) {
    let is_wanted = |name: &str| only.is_empty() || only.iter().any(|only| only == name);
    let (mut found, missing) = find();
    found.retain(|one| is_wanted(one.kind.name()));
    let missing = missing.into_iter().filter(|name| is_wanted(name));
    (found, missing.map(|name| format!("{name}: not installed")).collect())
}

/// Whether there is a screen here to open windows in.
pub(crate) fn has_screen() -> bool {
    cfg!(target_os = "macos") || ["DISPLAY", "WAYLAND_DISPLAY"].iter().any(|name| std::env::var_os(name).is_some())
}

/// What is said if there is none.
pub(crate) const NO_SCREEN: &str = "there is no screen here to open a window in";

/// One terminal in one way, seen or not.
pub(crate) struct Case {
    /// Which one of those that are ready.
    pub terminal: usize,
    pub way: Way,
    pub seen: Option<Seen>,
    /// Nothing yet, with its labels.
    pub measure: Measure,
}

/// Every way, each one seen in all of these ways too, if somebody asks for that.
fn turns(ways: &[Way], seen: &[Seen]) -> Vec<(Way, Option<Seen>)> {
    let seen: Vec<_> = if seen.is_empty() { vec![None] } else { seen.iter().copied().map(Some).collect() };
    ways.iter().flat_map(|way| seen.iter().map(|seen| (*way, *seen))).collect()
}

/// Nothing yet, and what it is of.
fn labelled(probe: &str, terminal: &str, version: Option<&str>, way: Way, seen: Option<Seen>) -> Measure {
    let measure = Measure::new(probe).label("terminal", terminal).label("way", way.name());
    let measure = seen.into_iter().fold(measure, |measure, seen| measure.label("seen", seen.name()));
    version.into_iter().fold(measure, |measure, version| measure.label("version", version))
}

/// Gets those that are wanted ready, in all the ways. The last thing that it gives is what was left out, and why.
pub(crate) fn prepare(
    probe: &str,
    only: &[String],
    ways: &[Way],
    seen: &[Seen],
    folder: &Path,
) -> (Vec<Ours>, Vec<Case>, Vec<String>) {
    let (found, mut left_out) = chosen(only);
    let (mut ready, mut cases) = (Vec::new(), Vec::new());
    let mut turns = turns(ways, seen);
    if seen.contains(&Seen::Hidden)
        && let Some(why) = seen::cannot_hide()
    {
        turns.retain(|(_, seen)| *seen != Some(Seen::Hidden));
        left_out.push(format!("hidden: {why}"));
        if turns.is_empty() {
            return (ready, cases, left_out);
        }
    }
    for one in found {
        let name = one.kind.name();
        match Ours::prepare(&one, folder) {
            Ok(ours) => ready.push(ours),
            Err(problem) => {
                left_out.push(format!("{name}: {problem}"));
                continue;
            }
        }
        for (way, seen) in &turns {
            let measure = labelled(probe, name, one.version.as_deref(), *way, *seen);
            cases.push(Case { terminal: ready.len() - 1, way: *way, seen: *seen, measure });
        }
    }
    (ready, cases, left_out)
}

/// What whoever reads the numbers of a case has to know, whatever was measured.
pub(crate) fn notes(kind: Kind, way: Way, seen: Option<Seen>) -> Vec<String> {
    let mut notes = Vec::new();
    if kind == Kind::AppleTerminal {
        notes.push("With the font that it has when nobody says one.".to_owned());
    }
    notes.extend(seen.and_then(Seen::note).map(str::to_owned));
    if let Some(times) = way.frames_per_second() {
        notes.push(format!(
            "Through our renderer, that draws {times} times a second at most. Its processor and its memory are apart."
        ));
    }
    notes
}

/// Opens a window of each one and measures it. The second thing that it gives is what was left out, and why.
pub fn measure(recording: &Recording, options: &Options) -> io::Result<(Vec<Measure>, Vec<String>)> {
    if !has_screen() {
        return Ok((Vec::new(), vec![NO_SCREEN.into()]));
    }
    // What macOS asks a person before it lets a program read the desktop or the documents would never be answered.
    let folder = short_folder()?;
    let output = folder.path().join("output.cast");
    let mut bytes = Vec::new();
    recording.write(&mut bytes)?;
    put(&output, &bytes)?;

    let (terminals, cases, left_out) =
        prepare("term.terminals", &options.only, &options.ways, &options.seen, folder.path());
    let mut cases: Vec<(Case, Vec<Measure>)> = cases.into_iter().map(|case| (case, Vec::new())).collect();
    let mut rng = Rng::new(options.seed);
    let mut order: Vec<usize> = (0..cases.len()).collect();
    for round in 0..options.rounds {
        rng.shuffle(&mut order);
        for at in &order {
            if signals::stopped().is_some() {
                break;
            }
            let (Case { terminal, way, seen, measure }, latency) = &mut cases[*at];
            let ours = &terminals[*terminal];
            let place = folder.path().join(format!("{round}-{at}"));
            std::fs::create_dir(&place)?;
            let job = Job {
                rounds: options.times,
                round_trips: options.round_trips,
                settle_ms: SETTLE.as_millis() as u64,
                far: true,
                whose: Some(ours.whose.clone()),
                renderer: way.frames_per_second(),
                looked_at: seen.map(|_| place.clone()),
                ..Job::new(output.clone(), recording.size, place.join("report"))
            };
            match one_window(ours, &place, &job, *seen) {
                Ok((launched, report, watcher, note)) => {
                    if let Some(note) = note.filter(|note| !measure.notes.iter().any(|before| before == note)) {
                        measure.notes.push(note.to_owned());
                    }
                    write_down(measure, latency, launched, &report, recording.size);
                    if report.error.is_none() {
                        watcher.write_down(measure, report.began_ns, report.ended_ns);
                    }
                }
                Err(problem) => measure.failed(problem.to_string()),
            }
        }
    }
    let mut measures = Vec::new();
    for (Case { terminal, way, seen, mut measure }, mut latency) in cases {
        measure
            .notes
            .push(format!("Order drawn with the seed {}. That it has read it is not that it drew it.", options.seed));
        measure.notes.extend(notes(terminals[terminal].kind, way, seen));
        if way == Way::Render {
            for one in
                latency.iter_mut().filter(|one| one.labels.get("question").is_some_and(|question| question != "da1"))
            {
                one.notes.push("Our renderer answers this question, and not the terminal.".into());
            }
        }
        measures.push(measure);
        measures.extend(latency);
    }
    Ok((measures, left_out))
}

/// Starts it with our program inside, and waits until it is over. The first thing that it gives is when it started, and
/// the last one is what there is to know about who saw the window.
fn one_window(
    ours: &Ours,
    place: &Path,
    job: &Job,
    seen: Option<Seen>,
) -> io::Result<(u64, Report, Watcher, Option<&'static str>)> {
    let mut watcher = Watcher::start();
    let mut opened = ours.open(place, std::slice::from_ref(job), &mut || 0)?;
    let note = seen.map(|seen| look_at(ours, &mut opened, place, job, seen)).transpose()?.flatten();
    let report = opened.report(job, LIMIT)?;
    watcher.stop();
    // Most close when their program ends. The others are asked to, and then made to.
    opened.end(Duration::from_secs(3));
    Ok((opened.launched_ns, report, watcher, note))
}

/// Has the window as somebody wants it before our program inside begins, and looks at it again before that one ends.
fn look_at(ours: &Ours, opened: &mut Opened, place: &Path, job: &Job, seen: Seen) -> io::Result<Option<&'static str>> {
    let gate = Gate::new(place);
    let job = std::slice::from_ref(job);
    opened.everybody(&gate, step::READY, 1, LIMIT, job)?;
    let watched = opened.watch(ours, seen, 1)?;
    gate.open(step::WRITE, Duration::ZERO)?;
    opened.everybody(&gate, step::REST, 1, LIMIT, job)?;
    let note = watched.end()?;
    gate.open(step::REST, Duration::ZERO)?;
    Ok(note)
}

/// Why nobody waits any longer. A terminal that asks something on its screen looks like one that does nothing.
pub(crate) fn nothing_came(what: &str, last_words: Option<String>) -> io::Error {
    let said = last_words.map_or_else(String::new, |words| format!(" The last that it said: {words}"));
    let why = format!("{what}. Is the screen locked, or does it ask somebody something?{said}");
    io::Error::new(io::ErrorKind::TimedOut, why)
}

/// Says in a measure that a window had another size, once.
pub(crate) fn check_size(measure: &mut Measure, report: &Report, size: Size) {
    let had = report.size.clone().unwrap_or_else(|| "no size".into());
    if had != size.to_string() {
        let note = format!("Its window had {had} and not {size}, so it is not the same work as in the others.");
        if !measure.notes.contains(&note) {
            measure.notes.push(note);
        }
    }
}

fn write_down(measure: &mut Measure, latency: &mut Vec<Measure>, launched: u64, report: &Report, size: Size) {
    if let Some(problem) = &report.error {
        measure.failed(problem.clone());
        return;
    }
    let mut sample = |name: &str, unit, value| measure.sample(name, unit, value);
    sample("start_ms", Unit::Ms, report.started_ns.saturating_sub(launched) as f64 / 1e6);
    for time in &report.rounds_ms {
        sample("drain_ms", Unit::Ms, *time);
        sample("throughput_bytes_per_s", Unit::BytesPerSecond, report.bytes as f64 / (time / 1e3));
    }
    for (name, time) in [("cpu_ms", report.cpu_ms), ("renderer_cpu_ms", report.renderer_cpu_ms)] {
        if let Some(time) = time {
            sample(name, Unit::Ms, time);
        }
    }
    for (name, memory) in [
        ("memory_before_bytes", report.memory_before),
        ("memory_after_bytes", report.memory_after),
        ("renderer_memory_bytes", report.renderer_memory),
    ] {
        if let Some(memory) = memory {
            sample(name, Unit::Bytes, memory as f64);
        }
    }
    check_size(measure, report, size);
    for one in &report.latency {
        let mut one = one.clone();
        one.probe = "term.terminals.latency".into();
        one.labels.extend(measure.labels.clone());
        crate::report::join(latency, one);
    }
}

/// A terminal that is ready to be started as often as we want, away from the one of its owner.
#[derive(Debug)]
pub(crate) struct Ours {
    pub(crate) kind: Kind,
    /// The application or the program to start.
    path: PathBuf,
    /// Its configuration and whatever else it needs.
    folder: PathBuf,
    pub(crate) whose: Whose,
    /// The identifier of our copy.
    identifier: Option<String>,
}

/// Why a terminal cannot be opened now, if its owner is in it. All but one are copies on a Mac, or programs of their own.
pub(crate) fn is_in_use(one: &Installed) -> Option<String> {
    // It has one program for all its windows, that a copy would find too. So it is only started if there is none.
    let shares = cfg!(target_os = "macos") && one.kind == Kind::TernStencil;
    let whose = Whose { path: one.path.canonicalize().ok().filter(|_| shares)?, folder: None };
    (!whose.pids().is_empty()).then(|| "it is running, and nobody opens it next to that of its owner".to_owned())
}

impl Ours {
    pub(crate) fn prepare(one: &Installed, folder: &Path) -> io::Result<Self> {
        let name = one.kind.name();
        // Whatever we start has something of the folder in its words.
        let whose = Whose::with(&one.path, folder);
        let folder = folder.join(name);
        std::fs::create_dir(&folder)?;
        if !cfg!(target_os = "macos") || one.kind == Kind::TernStencil {
            if let Some(why) = is_in_use(one) {
                return Err(io::Error::other(why));
            }
            return Ok(Self { kind: one.kind, path: one.path.clone(), folder, whose, identifier: None });
        }
        forget_the_killed();

        let copy = folder.join(COPY);
        // A clone where the disk can, so it takes no room.
        done(quiet("/bin/cp").args(["-c", "-R"]).arg(&one.path).arg(&copy), "it could not be copied")
            .or_else(|_| done(quiet("/bin/cp").arg("-R").arg(&one.path).arg(&copy), "it could not be copied"))?;
        // Different each time, so that nothing of another run is remembered.
        static ONE_MORE: AtomicU32 = AtomicU32::new(0);
        let number = ONE_MORE.fetch_add(1, Ordering::Relaxed);
        let identifier = format!("{COPIES}{name}.{}.{number}", std::process::id());
        let list = copy.join("Contents/Info.plist");
        let ours = Self {
            kind: one.kind,
            path: copy.clone(),
            folder,
            whose: Whose { path: copy.canonicalize()?, folder: None },
            identifier: Some(identifier.clone()),
        };
        done(
            quiet("/usr/bin/plutil").args(["-replace", "CFBundleIdentifier", "-string", &identifier]).arg(&list),
            "its copy could not have another name",
        )?;
        done(quiet("/usr/bin/xattr").arg("-cr").arg(&copy), "its copy could not be cleaned")?;
        done(
            quiet("/usr/bin/codesign").args(["--force", "--deep", "--sign", "-"]).arg(&copy),
            "its copy could not be signed, and would not open",
        )?;
        for (name, value) in [
            ("SUEnableAutomaticChecks", "false"),
            ("SUHasLaunchedBefore", "true"),
            ("NSQuitAlwaysKeepsWindows", "false"),
        ] {
            done(
                quiet("/usr/bin/defaults").args(["write", &identifier, name, "-bool", value]),
                "its copy could not be configured",
            )?;
        }
        Ok(ours)
    }

    /// Opens a window for each of these jobs, one after another, and goes on when all are asked for. The windows of a
    /// terminal with one process for all have to wait for the first one, and `count_there` says how many have begun.
    ///
    /// Whatever happens, all is closed when what this gives is let go of.
    pub(crate) fn open(
        &self,
        place: &Path,
        jobs: &[Job],
        count_there: &mut dyn FnMut() -> usize,
    ) -> io::Result<Opened> {
        let is_mac = cfg!(target_os = "macos");
        let everybody = Whose { folder: None, ..self.whose.clone() };
        if is_mac && !everybody.pids().is_empty() {
            return Err(io::Error::other("it is running already, the last one or one of its owner"));
        }
        inside::put_jobs(place, jobs)?;
        let inside = [ourselves()?, "inside".into(), place.to_owned()];
        let size = jobs.first().map_or(Size::USUAL, |job| job.size);
        let mut opened = Opened {
            whose: self.whose.clone(),
            place: place.to_owned(),
            children: Vec::new(),
            stays: self.stays(),
            launched_ns: now_ns(),
            is_over: false,
        };
        for at in 0..jobs.len() {
            if signals::stopped().is_some() {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "somebody asked us to end"));
            }
            let command = if at == 0 { self.command(&inside, size)? } else { self.another(&inside, size)? };
            self.ask(&mut opened, command, at > 0)?;
            if at == 0 && jobs.len() > 1 && self.kind.shares() {
                let end = Instant::now() + TO_OPEN;
                while count_there() == 0 {
                    if let Some(why) = opened.has_ended() {
                        return Err(io::Error::other(why));
                    }
                    if Instant::now() > end || !signals::pause(Duration::from_millis(10)) {
                        let what = "its first window did not begin, so there are no others";
                        return Err(nothing_came(what, opened.last_words()));
                    }
                }
            }
        }
        if self.kind == Kind::Alacritty && jobs.len() > 1 {
            let (mut there, mut since) = (count_there(), Instant::now());
            let mut again = QUIET;
            while there < jobs.len() && since.elapsed() < TO_OPEN {
                if !signals::pause(Duration::from_millis(10)) {
                    return Err(io::Error::new(io::ErrorKind::Interrupted, "somebody asked us to end"));
                }
                let now = count_there();
                if now > there {
                    (there, since, again) = (now, Instant::now(), QUIET);
                } else if since.elapsed() > again {
                    again += QUIET;
                    // One too many finds nothing to do, and closes.
                    self.ask(&mut opened, self.another(&inside, size)?, true)?;
                }
            }
        }
        Ok(opened)
    }

    /// Whether the terminal is our child. On a Mac the system starts the others, and `open` ends at once.
    fn stays(&self) -> bool {
        !cfg!(target_os = "macos") || self.kind == Kind::TernStencil
    }

    /// Starts what opens a window, and waits until it has done so if it ends then.
    ///
    /// Alacritty 0.17 on a Mac hangs up on whoever has not said yet what it wants when it looks. Mostly that is an error of
    /// `alacritty msg`, and then it is asked again. When nobody is told, [`Ours::open`] sees that a window is missing.
    fn ask(&self, opened: &mut Opened, mut command: Command, is_one_more: bool) -> io::Result<()> {
        // `open` ends when the system has started the application. So they start one after another, as if a person did it,
        // and not all in the same moment. Whoever asks for one more window ends too. The program of Stencil may stay.
        let ends = !self.stays() || (is_one_more && self.kind.shares() && self.kind != Kind::TernStencil);
        let words = if ends { Stdio::piped() } else { std::fs::File::create(opened.place.join(SAID))?.into() };
        as_if_alone(&mut command).stdin(Stdio::null()).stdout(Stdio::null()).stderr(words);
        // A Ctrl-C for us is not for it: we close it.
        command.process_group(0);
        let limit = Instant::now() + TO_OPEN;
        loop {
            opened.children.push(command.spawn()?);
            if !ends {
                return Ok(());
            }
            match opened.wait_last(TO_OPEN) {
                Err(problem)
                    if is_one_more
                        && self.kind == Kind::Alacritty
                        && problem.kind() == io::ErrorKind::Other
                        && Instant::now() < limit =>
                {
                    opened.children.pop();
                    if !signals::pause(Duration::from_millis(20)) {
                        return Err(io::Error::new(io::ErrorKind::Interrupted, "somebody asked us to end"));
                    }
                }
                other => return other,
            }
        }
    }

    /// The processes that run the program of our application, on a Mac.
    fn main_processes(&self) -> io::Result<Vec<Pid>> {
        let program = self.path.join("Contents/MacOS").join(self.executable()).canonicalize()?;
        let mut all = self.whose.pids();
        all.retain(|pid| processes::path(*pid).is_some_and(|path| path == program));
        Ok(all)
    }

    /// The process that has the windows, on a Mac. There has to be one, and no more.
    pub(crate) fn main_process(&self) -> io::Result<Pid> {
        let mut main = self.main_processes()?.into_iter();
        match (main.next(), main.next()) {
            (Some(pid), None) => Ok(pid),
            (None, _) => Err(io::Error::other("its process is not there")),
            _ => Err(io::Error::other("it has several processes, and nobody can tell which one has the window")),
        }
    }

    /// Whether this process still runs from our copy.
    pub(crate) fn is_ours(&self, pid: Pid) -> bool {
        self.identifier.is_some() && processes::path(pid).is_some_and(|path| path.starts_with(&self.whose.path))
    }

    /// The name of the program inside of the application.
    fn executable(&self) -> String {
        information(&self.path, "CFBundleExecutable").unwrap_or_else(|| self.kind.name().to_owned())
    }

    /// What opens one more window when there is one.
    fn another(&self, inside: &[PathBuf; 3], size: Size) -> io::Result<Command> {
        if self.kind == Kind::AppleTerminal {
            // Whoever opens a file with settings gets a window that has them, in the process that is there.
            let file = self.folder.join("Bench.terminal");
            put(&file, apple_document(&apple_profile(&words(inside), size)).as_bytes())?;
            let mut command = Command::new("/usr/bin/open");
            command.arg("-a").arg(&self.path).arg(file);
            return Ok(command);
        }
        if self.kind != Kind::Alacritty {
            return self.command(inside, size);
        }
        // The first one listens at a socket, and opens the others itself.
        let program = if cfg!(target_os = "macos") {
            self.path.join("Contents/MacOS").join(self.executable())
        } else {
            self.path.clone()
        };
        let mut command = Command::new(program);
        command.arg("msg").arg("--socket").arg(self.socket()).args(["create-window", "-e"]).args(inside);
        Ok(command)
    }

    /// Where Alacritty listens.
    fn socket(&self) -> PathBuf {
        self.folder.join("s")
    }

    fn command(&self, inside: &[PathBuf; 3], size: Size) -> io::Result<Command> {
        let conf = self.folder.join("conf");
        let Size { cols, rows } = size;
        let mut command;
        if cfg!(target_os = "macos") {
            command = Command::new("/usr/bin/open");
            command.arg("-n").arg(&self.path);
        } else {
            command = Command::new(&self.path);
        }
        // `open` gives to the application what is behind this.
        let args = |command: &mut Command| {
            if cfg!(target_os = "macos") {
                command.arg("--args");
            }
        };
        match self.kind {
            Kind::Ghostty => {
                let text = format!(
                    "font-family = Menlo\nfont-size = 13\nwindow-width = {cols}\nwindow-height = {rows}\nwindow-save-state = never\nauto-update = off\nconfirm-close-surface = false\nquit-after-last-window-closed = true\nshell-integration = none\ninitial-command = direct:{}\n",
                    words(inside)
                );
                put(&conf, text.as_bytes())?;
                args(&mut command);
                command.arg("--config-default-files=false").arg(format!("--config-file={}", conf.display()));
            }
            Kind::Rio => {
                // It wants points and not cells: these are for Menlo 13.
                let (width, height) = (f64::from(cols) * 7.9 + 20.0, f64::from(rows) * 15.75 + 22.0);
                let text = format!(
                    "confirm-before-quit = false\nscrollback-history-limit = 10000\n\n[fonts]\nsize = 13\nfamily = \"Menlo\"\n\n[window]\nwidth = {width:.0}\nheight = {height:.0}\n"
                );
                put(&self.folder.join("config.toml"), text.as_bytes())?;
                if cfg!(target_os = "macos") {
                    command.arg("--env").arg(format!("RIO_CONFIG_HOME={}", self.folder.display()));
                } else {
                    command.env("RIO_CONFIG_HOME", &self.folder);
                }
                args(&mut command);
                command.arg("-e").args(inside);
            }
            Kind::Tern => {
                let text = format!(
                    "font-family = Menlo\nfont-size = 13\nwindow-width = {cols}\nwindow-height = {rows}\nscrollback-lines = 10000\nconfirm-close = false\nquit-after-last-window-closed = true\n"
                );
                put(&conf, text.as_bytes())?;
                args(&mut command);
                command.arg("--config-file").arg(&conf).arg("-e").args(inside);
            }
            Kind::TernStencil => {
                command = Command::new(self.path.join("Contents/MacOS").join(self.executable()));
                // Without its own settings, sessions and place to meet others of it, it would bring back those of its
                // owner. It only meets in a folder that is closed to everybody else.
                let own = inside[2].join(TERN);
                let (conf, meets) = (own.join("conf"), own.join("t"));
                DirBuilder::new().recursive(true).mode(0o700).create(&meets)?;
                command.env("TERN_CONFIG_DIR", &conf).env("TERN_DAEMON_SOCKET", own.join("s")).env("TMPDIR", meets);
                command.env("STENCIL_LOG_DIR", own.join("logs"));
                // The first time it asks whether somebody wants an account, permissions and one more program, each in a
                // card on top of its window. This is how it knows that it has asked.
                std::fs::create_dir_all(conf.join("omp"))?;
                put(&conf.join("welcomed"), b"")?;
                put(&conf.join("permissions-offered"), b"")?;
                put(&conf.join("omp/state.json"), br#"{"offered":true}"#)?;
                put(&conf.join("settings.json"), STENCIL_SETTINGS.as_bytes())?;
                command.arg("-e").args(inside);
            }
            Kind::Alacritty => {
                let conf = self.folder.join("conf.toml");
                let text = format!(
                    "[window]\ndimensions = {{ columns = {cols}, lines = {rows} }}\n\n[scrolling]\nhistory = 10000\n\n[font]\nsize = 13\nnormal = {{ family = \"Menlo\" }}\n"
                );
                put(&conf, text.as_bytes())?;
                // One that ended without closing its socket would be in the way of the next one.
                let _ = std::fs::remove_file(self.socket());
                args(&mut command);
                command.arg("--socket").arg(self.socket());
                command.arg("--config-file").arg(&conf).arg("-e").args(inside);
            }
            Kind::AppleTerminal => {
                let identifier =
                    self.identifier.as_deref().ok_or_else(|| io::Error::other("there is no copy of it"))?;
                put(&conf, apple_settings(&words(inside), size).as_bytes())?;
                done(
                    quiet("/usr/bin/defaults").args(["import", identifier]).arg(&conf),
                    "its copy could not be configured",
                )?;
            }
        }
        Ok(command)
    }
}

impl Drop for Ours {
    fn drop(&mut self) {
        let Some(identifier) = &self.identifier else { return };
        self.whose.end(Duration::from_secs(1));
        forget(identifier);
    }
}

/// The Tern of Stencil as the others are, and with nothing outside of its window. It is the application of its owner and no
/// copy, so unless `desktop_integration` says no, it leaves a link to itself in their home.
const STENCIL_SETTINGS: &str = r#"{
  "font_family": "Menlo",
  "font_size": 13,
  "scrollback_lines": 10000,
  "confirm_close": "never",
  "ask_to_move": false,
  "auto_update": false,
  "crash_reports": false,
  "desktop_integration": false,
  "notifications": false,
  "reconnect_hosts": false,
  "tray_icon": false,
  "update_tools": false
}
"#;

/// How the names of our copies begin, and what their folders are called. Nothing else has such a name.
const COPIES: &str = "cc-term.bench.";
const COPY: &str = "Bench.app";

fn library() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join("Library"))
}

/// Takes away what the system keeps for an application with the name of a copy.
fn forget(identifier: &str) {
    let _ = quiet("/usr/bin/defaults").args(["delete", identifier]).status();
    if let Some(library) = library() {
        let _ = std::fs::remove_file(library.join(format!("Preferences/{identifier}.plist")));
        let _ = std::fs::remove_dir_all(library.join(format!("Saved Application State/{identifier}.savedState")));
    }
}

/// The same for the copies of those of us who were killed, and could not do it. The Terminal of Apple goes on without a
/// window, so they are ended too.
fn forget_the_killed() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let copy = |pid| processes::path(pid)?.ancestors().find(|at| at.ends_with(COPY)).map(Path::to_owned);
        let copies: BTreeSet<PathBuf> = processes::all().into_iter().filter_map(|one| copy(one.pid)).collect();
        for path in copies {
            if information(&path, "CFBundleIdentifier").is_some_and(|name| is_of_the_killed(&name)) {
                Whose { path, folder: None }.end(Duration::from_millis(100));
            }
        }
        // One can be there without the other, if somebody was killed between the two.
        for (folder, ending) in [("Preferences", ".plist"), ("Saved Application State", ".savedState")] {
            let all = library().and_then(|library| std::fs::read_dir(library.join(folder)).ok());
            for file in all.into_iter().flatten().flatten() {
                let name = file.file_name();
                if let Some(name) = name.to_str().and_then(|name| name.strip_suffix(ending))
                    && is_of_the_killed(name)
                {
                    forget(name);
                }
            }
        }
    });
}

/// Whether this is the name of a copy, and whoever made it is not there any more.
fn is_of_the_killed(identifier: &str) -> bool {
    let maker = || {
        let mut parts = identifier.strip_prefix(COPIES)?.rsplit('.');
        parts.next()?.parse::<u32>().ok()?;
        Pid::from_raw(parts.next()?.parse().ok()?)
    };
    // Another program can have its number now. Then this one waits for the next time.
    maker().is_some_and(|maker| rustix::process::test_kill_process(maker) == Err(rustix::io::Errno::SRCH))
}

/// Windows that are open, with everything that was started for them. When it is let go of, nobody is left.
#[derive(Debug)]
pub(crate) struct Opened {
    pub(crate) whose: Whose,
    /// Where the programs inside took their jobs.
    place: PathBuf,
    /// `open`, or the terminals themselves.
    children: Vec<Child>,
    /// Whether they are the terminals.
    stays: bool,
    /// Just before the first one was started.
    pub(crate) launched_ns: u64,
    is_over: bool,
}

impl Opened {
    /// Waits for the last one that was started, and it is an error if it fails or takes longer than this.
    fn wait_last(&mut self, limit: Duration) -> io::Result<()> {
        let Some(child) = self.children.last_mut() else { return Ok(()) };
        let end = Instant::now() + limit;
        loop {
            match child.try_wait()? {
                Some(status) if status.success() => return Ok(()),
                Some(status) => {
                    let mut words = Vec::new();
                    if let Some(said) = child.stderr.take() {
                        said.take(LAST_WORDS).read_to_end(&mut words)?;
                    }
                    let words = String::from_utf8_lossy(&words);
                    let words = words.lines().map(str::trim).filter(|line| !line.is_empty()).collect::<Vec<_>>();
                    let words = if words.is_empty() { String::new() } else { format!(": {}", words.join(", ")) };
                    return Err(io::Error::other(format!("the system did not open it: {status}{words}")));
                }
                None if Instant::now() > end => {
                    return Err(io::Error::new(io::ErrorKind::TimedOut, "the system did not open it in time"));
                }
                None if !signals::pause(Duration::from_millis(5)) => {
                    return Err(io::Error::new(io::ErrorKind::Interrupted, "somebody asked us to end"));
                }
                None => {}
            }
        }
    }

    /// Those of our children that have not ended.
    fn those_there(&mut self) -> Vec<Pid> {
        let there = self.children.iter_mut().filter_map(|child| child.try_wait().ok()?.is_none().then_some(child));
        there.map(|child| Pid::from_child(child)).collect()
    }

    /// The processes of these terminals, without what runs in their windows.
    pub(crate) fn pids(&mut self, inside: Pid) -> Vec<Pid> {
        if cfg!(target_os = "macos") {
            return self.whose.pids();
        }
        let not_theirs = processes::with_children(&[inside]);
        let mut all = pids_of(&self.those_there());
        all.retain(|pid| !not_theirs.contains(&pid.as_raw_nonzero().get()));
        all
    }

    /// Has all of these windows in front, or hides them, when our programs in them have begun and before they write.
    pub(crate) fn watch(&mut self, ours: &Ours, seen: Seen, count: usize) -> io::Result<Watched> {
        // Whoever is still starting can come to the front once more, and would come back.
        if !signals::pause(SETTLE) {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "somebody asked us to end"));
        }
        let pids = if cfg!(target_os = "macos") { ours.main_processes()? } else { self.those_there() };
        Watched::begin(seen, count, &pids)
    }

    /// Why no window will come any more, if that is so.
    pub(crate) fn has_ended(&mut self) -> Option<String> {
        if !self.stays || !self.those_there().is_empty() {
            return None;
        }
        let last = self.last_words().unwrap_or_else(|| "it does not say why".to_owned());
        Some(format!("it ended before our program in it did: {last}"))
    }

    /// The last that it said, or wrote in its log.
    pub(crate) fn last_words(&self) -> Option<String> {
        [self.place.join(SAID), self.place.join(TERN).join("logs/tern.log")].iter().find_map(|path| {
            let said = std::fs::read(path).ok()?;
            let said = String::from_utf8_lossy(&said);
            let last = said.lines().map(str::trim).rfind(|line| !line.is_empty())?;
            Some(lab_core::private::scrub(last).chars().take(LAST_WORDS as usize).collect())
        })
    }

    /// Waits until so many of our programs have got to a step, and no longer than their terminal is there. It gives when
    /// each one did.
    pub(crate) fn everybody(
        &mut self,
        gate: &Gate,
        step: &str,
        count: usize,
        limit: Duration,
        jobs: &[Job],
    ) -> io::Result<Vec<u64>> {
        let came = gate.everybody(step, count, limit, &mut || {
            // Whoever says how it went ends, and its terminal too. So this is asked before looking for what they said.
            let ended = self.has_ended();
            let reports = jobs.iter().filter_map(|job| inside::wait_report(&job.report, Duration::ZERO).ok()?);
            reports.filter_map(|report| report.error).next().or(ended)
        });
        came.map_err(|problem| match problem.kind() {
            io::ErrorKind::TimedOut => nothing_came(&problem.to_string(), self.last_words()),
            _ => problem,
        })
    }

    /// Waits for what our program in a window says of how it went, and no longer than its terminal is there.
    fn report(&mut self, job: &Job, limit: Duration) -> io::Result<Report> {
        let end = Instant::now() + limit;
        loop {
            let ended = self.has_ended();
            if let Some(report) = inside::wait_report(&job.report, Duration::from_millis(50))? {
                return Ok(report);
            }
            if let Some(why) = ended {
                return Err(io::Error::other(why));
            }
            if signals::stopped().is_some() {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "somebody asked us to end"));
            }
            if Instant::now() >= end {
                return Err(nothing_came("nothing came out of it", self.last_words()));
            }
        }
    }

    /// Closes all. Whoever does not end by itself in this time is asked to, and then made to.
    pub(crate) fn end(&mut self, patience: Duration) {
        if std::mem::replace(&mut self.is_over, true) {
            return;
        }
        // Elsewhere the terminals are our children, and somebody can have started another one of the same program.
        if cfg!(target_os = "macos") {
            self.whose.end(patience);
        }
        processes::end(|| pids_of(&self.those_there()), patience);
        for child in &mut self.children {
            if !matches!(child.try_wait(), Ok(Some(_))) {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        // They end when their window goes. If one does not, it would be there for ever.
        inside::end_all(&self.place, Duration::from_secs(1));
    }
}

impl Drop for Opened {
    fn drop(&mut self) {
        // Something went wrong, or somebody wants us to end. There is nothing to wait for.
        self.end(Duration::from_millis(300));
    }
}

/// These processes and all that they started.
fn pids_of(roots: &[Pid]) -> Vec<Pid> {
    if roots.is_empty() {
        return Vec::new();
    }
    processes::with_children(roots).into_iter().filter_map(Pid::from_raw).collect()
}

/// What a terminal has to run, as one line.
fn words(inside: &[PathBuf; 3]) -> String {
    inside.each_ref().map(|part| part.to_string_lossy()).join(" ")
}

/// The settings of a Terminal that only has our program, and closes with it.
fn apple_settings(command: &str, size: Size) -> String {
    let profile = apple_profile(command, size);
    apple_document(&format!(
        "<dict>
<key>Default Window Settings</key><string>Bench</string>
<key>Startup Window Settings</key><string>Bench</string>
<key>NSQuitAlwaysKeepsWindows</key><false/>
<key>Window Settings</key><dict><key>Bench</key>{profile}</dict>
</dict>"
    ))
}

fn apple_document(inside: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">{inside}</plist>
"#
    )
}

/// The settings of its windows.
fn apple_profile(command: &str, size: Size) -> String {
    let command = command.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let Size { cols, rows } = size;
    format!(
        "<dict>
  <key>name</key><string>Bench</string>
  <key>type</key><string>Window Settings</string>
  <key>ProfileCurrentVersion</key><real>2.07</real>
  <key>CommandString</key><string>{command}</string>
  <key>RunCommandAsShell</key><false/>
  <key>columnCount</key><integer>{cols}</integer>
  <key>rowCount</key><integer>{rows}</integer>
  <key>ShouldLimitScrollback</key><integer>1</integer>
  <key>ScrollbackLines</key><integer>10000</integer>
  <key>shellExitAction</key><integer>0</integer>
  <key>warnOnShellCloseAction</key><integer>0</integer>
</dict>"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_here_is_told_from_what_is_not() {
        let (found, missing) = find();
        assert_eq!(found.len() + missing.len(), Kind::ALL.len());
        if cfg!(target_os = "macos") {
            let apple = found.iter().find(|one| one.kind == Kind::AppleTerminal).expect("every Mac has it");
            assert!(apple.path.ends_with("Terminal.app") && apple.version.is_some(), "{apple:?}");
        } else {
            assert!(missing.contains(&"apple-terminal"));
        }
    }

    #[test]
    fn each_way_is_seen_and_hidden_in_turns_of_its_own_and_only_then_a_label_says_it() {
        let both = [Way::Pass, Way::Render];
        assert_eq!(turns(&both, &[]), [(Way::Pass, None), (Way::Render, None)]);
        let (front, hidden) = (Some(Seen::Front), Some(Seen::Hidden));
        assert_eq!(
            turns(&both, &[Seen::Front, Seen::Hidden]),
            [(Way::Pass, front), (Way::Pass, hidden), (Way::Render, front), (Way::Render, hidden)]
        );
        let labels = |seen| {
            let measure = labelled("x", "rio", Some("1.2"), Way::Pass, seen);
            measure.labels.into_iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>()
        };
        assert_eq!(labels(None), ["terminal=rio", "version=1.2", "way=pass"]);
        assert_eq!(labels(hidden), ["seen=hidden", "terminal=rio", "version=1.2", "way=pass"]);
    }

    #[test]
    fn what_is_left_of_a_copy_goes_when_whoever_made_it_has_ended() {
        let mut ended = Command::new("true").spawn().unwrap();
        ended.wait().unwrap();
        let name = |pid: u32| format!("cc-term.bench.apple-terminal.{pid}.3");
        assert!(is_of_the_killed(&name(ended.id())) && !is_of_the_killed(&name(std::process::id())));
        for other in ["com.apple.Terminal", "cc-term.bench.rio", "cc-term.bench.rio.x.0", "cc-term.bench.rio.0.0"] {
            assert!(!is_of_the_killed(other), "{other}");
        }
    }

    #[test]
    fn those_with_one_process_for_all_open_the_next_window_there() {
        let folder = tempfile::tempdir().unwrap();
        let ours = |kind| Ours {
            kind,
            path: "/nowhere/alacritty".into(),
            folder: folder.path().to_owned(),
            whose: Whose { path: "/nowhere".into(), folder: None },
            identifier: None,
        };
        let inside = ["/us", "inside", "/jobs"].map(PathBuf::from);
        let words = |command: Command| -> Vec<String> {
            command.get_args().map(|word| word.to_string_lossy().into_owned()).collect()
        };
        let socket = folder.path().join("s").to_string_lossy().into_owned();
        let one = ours(Kind::Alacritty);
        let first = words(one.command(&inside, Size::USUAL).unwrap());
        assert!(first.windows(2).any(|two| two == ["--socket", &socket]), "{first:?}");
        assert!(first.ends_with(&["-e".into(), "/us".into(), "inside".into(), "/jobs".into()]), "{first:?}");
        let next = words(one.another(&inside, Size::USUAL).unwrap());
        assert_eq!(next, ["msg", "--socket", &socket, "create-window", "-e", "/us", "inside", "/jobs"]);
        // A copy of the Terminal of Apple that is there opens a file with the settings of the next window.
        let next = words(ours(Kind::AppleTerminal).another(&inside, Size::USUAL).unwrap());
        let file = folder.path().join("Bench.terminal");
        assert_eq!(next, ["-a", "/nowhere/alacritty", &file.to_string_lossy()]);
        let text = std::fs::read_to_string(file).unwrap();
        assert!(text.contains("<key>CommandString</key><string>/us inside /jobs</string>"), "{text}");
        assert!(!text.contains("Startup Window Settings"), "{text}");
        // The others start again.
        let other = ours(Kind::Rio);
        let [first, next] = [other.command(&inside, Size::USUAL), other.another(&inside, Size::USUAL)];
        assert_eq!(words(first.unwrap()), words(next.unwrap()));
    }

    #[test]
    fn the_tern_of_stencil_has_asked_already_and_leaves_nothing_in_the_home_of_its_owner() {
        let folder = tempfile::tempdir().unwrap();
        let ours = Ours {
            kind: Kind::TernStencil,
            path: "/nowhere/Tern.app".into(),
            folder: folder.path().to_owned(),
            whose: Whose { path: "/nowhere".into(), folder: None },
            identifier: None,
        };
        let inside = |place: &str| ["/us".into(), "inside".into(), folder.path().join(place)];
        let first = ours.command(&inside("0"), Size::USUAL).unwrap();
        // One more window is asked for in the same way, and finds what the first one did. The next time it finds nothing.
        let [another, next] = [ours.another(&inside("0"), Size::USUAL), ours.command(&inside("1"), Size::USUAL)];
        for (command, place) in [(first, "0"), (another.unwrap(), "0"), (next.unwrap(), "1")] {
            let own = folder.path().join(place).join("tern");
            let told = |name: &str| command.get_envs().find(|(one, _)| *one == name)?.1.map(PathBuf::from);
            for (name, what) in
                [("TERN_CONFIG_DIR", "conf"), ("TERN_DAEMON_SOCKET", "s"), ("TMPDIR", "t"), ("STENCIL_LOG_DIR", "logs")]
            {
                assert_eq!(told(name), Some(own.join(what)), "{name}");
            }
            let conf = own.join("conf");
            assert!(conf.join("welcomed").is_file() && conf.join("permissions-offered").is_file());
            let read = |name: &str| -> serde_json::Value {
                serde_json::from_slice(&std::fs::read(conf.join(name)).unwrap()).unwrap()
            };
            assert_eq!(read("omp/state.json")["offered"], true);
            assert_eq!(read("settings.json")["desktop_integration"], false);
        }
    }

    #[test]
    fn a_terminal_that_ends_or_does_nothing_leaves_its_last_words() {
        use std::os::unix::fs::PermissionsExt;
        let folder = tempfile::tempdir().unwrap();
        let app = folder.path().join("Tern.app");
        let program = app.join("Contents/MacOS").join(Kind::TernStencil.name());
        std::fs::create_dir_all(program.parent().unwrap()).unwrap();
        let ours = Ours {
            kind: Kind::TernStencil,
            path: app.clone(),
            folder: folder.path().join("ours"),
            whose: Whose { path: app, folder: None },
            identifier: None,
        };
        let open = |name: &str, script: &str| {
            // Another file each time: whoever writes to a program that runs is told no.
            let _ = std::fs::remove_file(&program);
            std::fs::write(&program, format!("#!/bin/bash\n{script}\n")).unwrap();
            std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
            let place = folder.path().join(name);
            std::fs::create_dir(&place).unwrap();
            let jobs = [Job::new("x".into(), Size::USUAL, place.join("report"))];
            let opened = ours.open(&place, &jobs, &mut || 0).unwrap();
            (opened, Gate::new(&place), jobs)
        };

        let long = Duration::from_secs(60);
        let ended = "it ended before our program in it did: there is no screen";
        let (mut opened, gate, jobs) = open("ends", "echo 'there is no screen' >&2; exit 3");
        let start = Instant::now();
        assert_eq!(opened.report(&jobs[0], long).unwrap_err().to_string(), ended);
        assert_eq!(opened.everybody(&gate, step::READY, 1, long, &jobs).unwrap_err().to_string(), ended);
        assert!(start.elapsed() < long / 2, "{:?}", start.elapsed());

        let waits =
            r#"mkdir -p "$STENCIL_LOG_DIR"; echo 'asks for a key' > "$STENCIL_LOG_DIR/tern.log"; exec sleep 60"#;
        let (mut opened, gate, jobs) = open("waits", waits);
        while opened.last_words().is_none() {
            assert!(start.elapsed() < long, "it does not start");
            std::thread::sleep(Duration::from_millis(5));
        }
        let short = Duration::from_millis(100);
        for problem in [
            opened.report(&jobs[0], short).unwrap_err(),
            opened.everybody(&gate, step::READY, 1, short, &jobs).unwrap_err(),
        ] {
            assert_eq!(problem.kind(), io::ErrorKind::TimedOut);
            assert!(problem.to_string().ends_with("The last that it said: asks for a key"), "{problem}");
        }
        opened.end(Duration::ZERO);
    }

    #[test]
    fn a_path_with_strange_letters_does_not_break_the_settings() {
        let text = apple_settings("/tmp/a&b<c>/x inside", Size::USUAL);
        assert!(text.contains("<string>/tmp/a&amp;b&lt;c&gt;/x inside</string>"));
        assert!(text.contains("<key>rowCount</key><integer>40</integer>"));
    }
}
