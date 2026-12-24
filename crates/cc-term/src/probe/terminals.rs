//! Every terminal that is installed, with the same recording: how long each one takes to start, to read it and to
//! answer, and what it uses.
//!
//! **It opens windows** that take the keyboard for some seconds, so it is only done if somebody asks for it by name.
//!
//! On a Mac each terminal is started from a copy of its application, in a folder that goes away, with an identifier and a
//! configuration of our own. So the windows, the settings and the sessions that somebody has are not touched, and all that
//! runs from the copy is ours to measure and to end. The way to start each one is the one of the benchmark of Tern, by Kai
//! Wen Cui (<https://github.com/kaiwencui/tern/blob/main/scripts/bench.sh>).

use crate::Size;
use crate::inside::{self, Job, Report, Whose};
use crate::probe::{as_if_alone, installed, ourselves, put, short_folder};
use crate::recording::Recording;
use crate::rng::Rng;
use crate::signals;
use lab_core::clock::{Clock, SystemClock};
use lab_core::measure::{Measure, Unit};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// How long a terminal can take with everything. A dialog that waits for somebody looks like this too.
const LIMIT: Duration = Duration::from_secs(120);

/// How long the terminal is left alone before the first round.
const SETTLE: Duration = Duration::from_millis(1500);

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

/// Opens a window of each one and measures it. The second thing that it gives is what was left out, and why.
pub fn measure(recording: &Recording, options: &Options) -> io::Result<(Vec<Measure>, Vec<String>)> {
    let (found, missing) = find();
    let mut left_out: Vec<String> = missing.into_iter().map(|name| format!("{name}: not installed")).collect();
    if !cfg!(target_os = "macos") && std::env::var_os("DISPLAY").or(std::env::var_os("WAYLAND_DISPLAY")).is_none() {
        left_out.push("there is no screen here to open a window in".into());
        return Ok((Vec::new(), left_out));
    }
    // What macOS asks a person before it lets a program read the desktop or the documents would never be answered.
    let folder = short_folder()?;
    let output = folder.path().join("output.cast");
    let mut bytes = Vec::new();
    recording.write(&mut bytes)?;
    put(&output, &bytes)?;

    let mut ready: Vec<(Ours, Measure, Vec<Measure>)> = Vec::new();
    for one in found {
        let name = one.kind.name();
        if !options.only.is_empty() && !options.only.iter().any(|only| only == name) {
            continue;
        }
        let mut measure = Measure::new("term.terminals").label("terminal", name);
        if let Some(version) = &one.version {
            measure = measure.label("version", version.clone());
        }
        match Ours::prepare(&one, folder.path()) {
            Ok(ours) => ready.push((ours, measure, Vec::new())),
            Err(problem) => left_out.push(format!("{name}: {problem}")),
        }
    }

    let mut rng = Rng::new(options.seed);
    let mut order: Vec<usize> = (0..ready.len()).collect();
    for round in 0..options.rounds {
        rng.shuffle(&mut order);
        for at in &order {
            if signals::stopped().is_some() {
                break;
            }
            let (ours, measure, latency) = &mut ready[*at];
            let job = Job {
                recording: output.clone(),
                rounds: options.times,
                own_pace: false,
                round_trips: options.round_trips,
                size: recording.size,
                settle_ms: SETTLE.as_millis() as u64,
                wait_for_go: false,
                whose: Some(ours.whose.clone()),
                report: folder.path().join(format!("{round}-{at}.report")),
            };
            match ours.run(&job) {
                Ok((launched, report)) => write_down(measure, latency, launched, &report, recording.size),
                Err(problem) => measure.failed(problem.to_string()),
            }
        }
    }
    let mut measures = Vec::new();
    for (ours, mut measure, latency) in ready {
        measure
            .notes
            .push(format!("Order drawn with the seed {}. That it has read it is not that it drew it.", options.seed));
        if ours.kind == Kind::AppleTerminal {
            measure.notes.push("With the font that it has when nobody says one.".into());
        }
        measures.push(measure);
        measures.extend(latency);
    }
    Ok((measures, left_out))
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
    if let Some(time) = report.cpu_ms {
        sample("cpu_ms", Unit::Ms, time);
    }
    for (name, memory) in [("memory_before_bytes", report.memory_before), ("memory_after_bytes", report.memory_after)] {
        if let Some(memory) = memory {
            sample(name, Unit::Bytes, memory as f64);
        }
    }
    let had = report.size.clone().unwrap_or_else(|| "no size".into());
    if had != size.to_string() {
        let note = format!("Its window had {had} and not {size}, so it is not the same work as in the others.");
        if !measure.notes.contains(&note) {
            measure.notes.push(note);
        }
    }
    for one in &report.latency {
        let mut one = one.clone();
        one.probe = "term.terminals.latency".into();
        one.labels.extend(measure.labels.clone());
        crate::report::join(latency, one);
    }
}

/// A terminal that is ready to be started as often as we want, away from the one of its owner.
struct Ours {
    kind: Kind,
    /// The application or the program to start.
    path: PathBuf,
    /// Its configuration and whatever else it needs.
    folder: PathBuf,
    whose: Whose,
    /// The identifier of our copy.
    identifier: Option<String>,
}

impl Ours {
    fn prepare(one: &Installed, folder: &Path) -> io::Result<Self> {
        let name = one.kind.name();
        let folder = folder.join(name);
        std::fs::create_dir(&folder)?;
        if !cfg!(target_os = "macos") {
            let whose = Whose::from_now_on(&one.path);
            return Ok(Self { kind: one.kind, path: one.path.clone(), folder, whose, identifier: None });
        }
        if one.kind == Kind::TernStencil {
            // It has one program for all its windows, that a copy would find too. So it is only started if there is none.
            let whose = Whose { path: one.path.canonicalize()?, others: Vec::new() };
            if !whose.pids().is_empty() {
                return Err(io::Error::other("it is running, and it would open a tab among those of its owner"));
            }
            return Ok(Self { kind: one.kind, path: one.path.clone(), folder, whose, identifier: None });
        }

        let copy = folder.join("Bench.app");
        // A clone where the disk can, so it takes no room.
        done(quiet("/bin/cp").args(["-c", "-R"]).arg(&one.path).arg(&copy), "it could not be copied")
            .or_else(|_| done(quiet("/bin/cp").arg("-R").arg(&one.path).arg(&copy), "it could not be copied"))?;
        // Different each time, so that nothing of another run is remembered.
        let identifier = format!("cc-term.bench.{name}.{}", std::process::id());
        let list = copy.join("Contents/Info.plist");
        let ours = Self {
            kind: one.kind,
            path: copy.clone(),
            folder,
            whose: Whose { path: copy.canonicalize()?, others: Vec::new() },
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

    /// Starts it with our program inside, and waits until it is over. The first thing that it gives is when it started.
    fn run(&self, job: &Job) -> io::Result<(u64, Report)> {
        if self.identifier.is_some() && !self.whose.pids().is_empty() {
            return Err(io::Error::other("the last one is still there"));
        }
        let path = self.folder.join("job");
        put(&path, &serde_json::to_vec(job)?)?;
        let inside = [ourselves()?, "inside".into(), path];
        let mut command = self.command(&inside, job.size)?;
        as_if_alone(&mut command).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let launched = SystemClock.now().mono_ns;
        let mut child = Launched(command.spawn()?);
        let report = inside::wait_report(&job.report, LIMIT)?;
        // Most close when their program ends. The others are asked to, and then made to.
        self.whose.end(Duration::from_secs(3));
        child.end();
        let report = report.ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::TimedOut,
                "nothing came out of it. Is the screen locked, or does it ask somebody something?",
            )
        })?;
        Ok((launched, report))
    }

    fn command(&self, inside: &[PathBuf; 3], size: Size) -> io::Result<Command> {
        let conf = self.folder.join("conf");
        let words: Vec<String> = inside.iter().map(|part| part.to_string_lossy().into_owned()).collect();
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
                    words.join(" ")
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
                let program = information(&self.path, "CFBundleExecutable").unwrap_or_else(|| "tern".into());
                command = Command::new(self.path.join("Contents/MacOS").join(program));
                command.arg("-e").args(inside);
            }
            Kind::Alacritty => {
                let conf = self.folder.join("conf.toml");
                let text = format!(
                    "[window]\ndimensions = {{ columns = {cols}, lines = {rows} }}\n\n[scrolling]\nhistory = 10000\n\n[font]\nsize = 13\nnormal = {{ family = \"Menlo\" }}\n"
                );
                put(&conf, text.as_bytes())?;
                args(&mut command);
                command.arg("--config-file").arg(&conf).arg("-e").args(inside);
            }
            Kind::AppleTerminal => {
                let identifier =
                    self.identifier.as_deref().ok_or_else(|| io::Error::other("there is no copy of it"))?;
                put(&conf, apple_settings(&words.join(" "), size).as_bytes())?;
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
        // What the system keeps for an application with the name of our copy. Nothing else has that name.
        let _ = quiet("/usr/bin/defaults").args(["delete", identifier]).status();
        if let Some(home) = std::env::var_os("HOME") {
            let library = PathBuf::from(home).join("Library");
            let _ = std::fs::remove_file(library.join(format!("Preferences/{identifier}.plist")));
            let _ = std::fs::remove_dir_all(library.join(format!("Saved Application State/{identifier}.savedState")));
        }
    }
}

/// `open`, or the terminal itself. It is waited for, whatever happens.
struct Launched(Child);

impl Launched {
    fn end(&mut self) {
        if !matches!(self.0.try_wait(), Ok(Some(_))) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

impl Drop for Launched {
    fn drop(&mut self) {
        self.end();
    }
}

/// The settings of a Terminal that only has our program, and closes with it.
fn apple_settings(command: &str, size: Size) -> String {
    let command = command.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    let Size { cols, rows } = size;
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Default Window Settings</key><string>Bench</string>
<key>Startup Window Settings</key><string>Bench</string>
<key>NSQuitAlwaysKeepsWindows</key><false/>
<key>Window Settings</key><dict><key>Bench</key><dict>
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
</dict></dict>
</dict></plist>
"#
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
    fn a_path_with_strange_letters_does_not_break_the_settings() {
        let text = apple_settings("/tmp/a&b<c>/x inside", Size::USUAL);
        assert!(text.contains("<string>/tmp/a&amp;b&lt;c&gt;/x inside</string>"));
        assert!(text.contains("<key>rowCount</key><integer>40</integer>"));
    }
}
