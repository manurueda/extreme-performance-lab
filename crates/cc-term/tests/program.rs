//! The program itself, as somebody uses it. If it needs a terminal, this is the terminal.

use cc_term::Size;
use cc_term::pty::Session;
use cc_term::recording::{Recording, What};
use cc_term::screen::Screen;
use lab_core::measure::Measure;
use rustix::process::{Pid, Signal, test_kill_process};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Output, Stdio};
use std::time::{Duration, Instant};

const LONG: Duration = Duration::from_secs(60);

fn program() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cc-term"));
    for name in ["TMUX", "ZELLIJ", "STY"] {
        command.env_remove(name);
    }
    command
}

/// Runs it without any terminal, not even the one of whoever runs the tests.
fn run(args: &[&str]) -> Output {
    use std::os::unix::process::CommandExt;
    let mut command = program();
    // SAFETY: between fork and exec there is only one system call.
    unsafe { command.pre_exec(|| rustix::process::setsid().map(|_| ()).map_err(Into::into)) };
    command.args(args).stdin(Stdio::null()).output().unwrap()
}

fn good(output: Output) -> String {
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

fn measures(text: &str) -> Vec<Measure> {
    text.lines().map(|line| serde_json::from_str(line).unwrap_or_else(|_| panic!("{line}"))).collect()
}

/// Somebody with a terminal in front.
struct Person {
    session: Session,
    screen: Screen,
    bytes: usize,
    /// A terminal that does not answer, if not.
    answers: bool,
}

impl Person {
    fn starts(command: &mut Command, size: Size) -> Self {
        let session = Session::start(command.env("TERM", "xterm-256color"), size).unwrap();
        Self { session, screen: Screen::new(size), bytes: 0, answers: true }
    }

    /// Reads once. False: it is over.
    fn looks(&mut self) -> bool {
        let mut piece = [0; 1 << 14];
        let count = self.session.read_within(&mut piece, LONG).unwrap().expect("nothing for a minute");
        self.screen.feed(&piece[..count]);
        self.bytes += count;
        let answers = self.screen.take_answers();
        if self.answers && !answers.is_empty() {
            let _ = self.session.write_all(&answers);
        }
        count > 0
    }

    fn waits_for(&mut self, text: &str) {
        while !self.screen.text().contains(text) {
            assert!(self.looks(), "it ended without {text:?}:\n{}", self.screen.text());
        }
    }

    fn until_the_end(mut self) -> (ExitStatus, String, usize) {
        while self.looks() {}
        (self.session.wait().unwrap(), self.screen.text(), self.bytes)
    }
}

fn synth(folder: &Path, args: &[&str]) -> PathBuf {
    let path = folder.join(format!("{}.cast", args.join("")));
    let output = program().arg("synth").arg("-o").arg(&path).args(args).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    path
}

#[test]
fn a_program_is_recorded_and_ends_as_it_would() {
    use std::os::unix::fs::PermissionsExt;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("one.cast");
    let to = path.to_str().unwrap();
    let args = ["record", "-o", to, "--size", "77x22", "--", "sh", "-c", "stty size; printf '\\033[31mred 字'; exit 3"];
    let output = run(&args);
    assert_eq!(output.status.code(), Some(3), "{output:?}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), "22 77\r\n\x1b[31mred 字");
    assert!(String::from_utf8_lossy(&output.stderr).contains("as it is"), "it says what is in the file");
    let recording = Recording::read(&path).unwrap();
    assert_eq!((recording.size, recording.text().as_str()), (Size::new(77, 22), "22 77\r\n\x1b[31mred 字"));
    assert_eq!(path.metadata().unwrap().permissions().mode() & 0o777, 0o600);

    let again = run(&args);
    assert_eq!(again.status.code(), Some(2), "it does not write over a file");
    assert!(String::from_utf8_lossy(&again.stderr).contains("--force"));
    assert_eq!(Recording::read(&path).unwrap(), recording);
    assert_eq!(run(&["record", "--force", "-o", to, "--", "/nowhere/at/all"]).status.code(), Some(2));
}

#[test]
fn what_is_typed_reaches_who_is_recorded_and_is_not_written_down() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("one.cast");
    let script = "stty -echo; echo ready; read word; trap 'stty size; exit 0' WINCH; echo \"got ${#word}\"; \
                  while :; do sleep 0.05; done";
    let mut command = program();
    command.args(["record", "-o"]).arg(&path).args(["--", "sh", "-c", script]);
    let mut person = Person::starts(&mut command, Size::new(90, 20));
    person.waits_for("ready");
    person.session.write_all(b"hunter2\r").unwrap();
    person.waits_for("got 7");
    person.session.resize(Size::new(60, 15)).unwrap();
    person.waits_for("15 60");
    let (status, ..) = person.until_the_end();
    assert!(status.success());
    let recording = Recording::read(&path).unwrap();
    assert!(recording.moments.iter().any(|moment| moment.what == What::Resize(Size::new(60, 15))));
    assert!(!std::fs::read_to_string(&path).unwrap().contains("hunter2"));
}

#[test]
fn a_recording_can_be_shared_after_it_is_sanitized() {
    let folder = tempfile::tempdir().unwrap();
    let (one, two) = (folder.path().join("one.cast"), folder.path().join("two.cast"));
    let to = one.to_str().unwrap();
    run(&["record", "-o", to, "--", "sh", "-c", "printf 'secret \\033[1mZanahoria 4815162342\\033[m\\r\\nsecret'"]);
    good(run(&["sanitize", to, two.to_str().unwrap()]));
    let text = std::fs::read_to_string(&two).unwrap();
    assert!(!text.contains("secret") && !text.contains("Zanahoria") && !text.contains("4815162342"), "{text}");
    let lengths = |path: &Path| Recording::read(path).unwrap().text().chars().map(char::len_utf8).collect::<Vec<_>>();
    assert_eq!(lengths(&one), lengths(&two));
}

#[test]
fn the_same_seed_is_the_same_file() {
    let folder = tempfile::tempdir().unwrap();
    let one = synth(folder.path(), &["--seed", "7", "--seconds", "20"]);
    let other = folder.path().join("again");
    good(run(&["synth", "-o", other.to_str().unwrap(), "--seed", "7", "--seconds", "20"]));
    assert_eq!(std::fs::read(one).unwrap(), std::fs::read(&other).unwrap());
    let recording = Recording::read(&other).unwrap();
    assert!((20..30).contains(&recording.length().as_secs()));
    assert_eq!(run(&["synth", "-o", "x", "--kind", "nothing"]).status.code(), Some(2));
}

#[test]
fn a_replay_ends_when_the_terminal_has_read_it() {
    let folder = tempfile::tempdir().unwrap();
    let recording = synth(folder.path(), &["--bytes", "400000"]);
    let answer = folder.path().join("answer");
    let script = format!("\"$0\" replay --json --max --times 3 \"$1\" > \"{}\"", answer.display());
    let mut shell = Command::new("sh");
    shell.args(["-c", &script, env!("CARGO_BIN_EXE_cc-term")]).arg(&recording);
    let (status, _, bytes) = Person::starts(&mut shell, Size::USUAL).until_the_end();
    assert!(status.success());
    let all = measures(&std::fs::read_to_string(&answer).unwrap());
    let [measure] = &all[..] else { panic!("{all:?}") };
    assert_eq!(measure.metrics["drain_ms"].samples.len(), 3);
    let written: f64 = measure.metrics["written_bytes"].samples.iter().sum();
    assert!(bytes as f64 >= written && written > 1.2e6, "{bytes} {written}");
    assert!(!measure.notes.iter().any(|note| note.contains("not the same work")), "{measure:?}");

    // At its own pace it takes what it took.
    let short = synth(folder.path(), &["--seconds", "2"]);
    let mut command = program();
    command.args(["replay", "--speed", "2"]).arg(&short);
    let start = Instant::now();
    let (status, text, _) = Person::starts(&mut command, Size::new(80, 30)).until_the_end();
    assert!(status.success() && start.elapsed() > Duration::from_millis(950), "{:?}", start.elapsed());
    assert!(text.contains("term.replay  pace=own") && text.contains("late_ms"), "{text}");
    // The terminal has cut the line in two.
    assert!(text.replace('\n', "").contains("not the same work"), "{text}");
    assert_eq!(run(&["replay", short.to_str().unwrap()]).status.code(), Some(2), "there is no terminal");
}

#[test]
fn through_the_renderer_the_screen_is_the_same_with_less() {
    let folder = tempfile::tempdir().unwrap();
    for kind in ["session", "redraw", "wide"] {
        let recording = Recording::read(&synth(folder.path(), &["--kind", kind, "--bytes", "500000"])).unwrap();
        let text = folder.path().join("text");
        std::fs::write(&text, recording.text()).unwrap();
        // Something is there before, and the shell goes on after.
        let run = |how: &str| {
            let mut shell = Command::new("sh");
            shell.args(["-c", &format!("echo before; echo also; {how}; echo after"), env!("CARGO_BIN_EXE_cc-term")]);
            shell.arg(&text);
            let (status, screen, bytes) = Person::starts(&mut shell, Size::USUAL).until_the_end();
            assert!(status.success(), "{screen}");
            (screen, bytes)
        };
        let (plain, all) = run("cat \"$1\"");
        assert!(plain.contains("after"));
        for how in ["\"$0\" render -- cat \"$1\"", "cat \"$1\" | \"$0\" render"] {
            let (screen, bytes) = run(how);
            assert_eq!(screen, plain, "{kind}: {how}");
            // What only writes new things has little to save.
            assert!(kind == "wide" || bytes < all / 2, "{kind}: {bytes} of {all}");
        }
    }
}

#[test]
fn somebody_can_type_through_the_renderer() {
    let mut command = program();
    command.args(["render", "--stats", "--", "sh", "-c", "echo ready; read a; read b; echo \"[$a$b]\"; exit 5"]);
    let mut person = Person::starts(&mut command, Size::new(70, 12));
    person.waits_for("ready");
    person.session.write_all(b"one\r").unwrap();
    person.waits_for("one");
    person.session.write_all(b"two\r").unwrap();
    person.waits_for("[onetwo]");
    let (status, text, _) = person.until_the_end();
    assert_eq!(status.code(), Some(5));
    assert!(text.contains("bytes in"), "{text}");

    // Ctrl-C is for the program inside.
    let mut command = program();
    command.args(["render", "--", "sh", "-c", "echo ready; sleep 1000"]);
    let mut person = Person::starts(&mut command, Size::new(70, 12));
    person.waits_for("ready");
    person.session.write_all(b"\x03").unwrap();
    assert_eq!(person.until_the_end().0.code(), Some(130));
}

#[test]
fn a_hidden_session_keeps_its_screen_and_draws_nothing() {
    let output =
        run(&["render", "--headless", "--size", "30x5", "--", "sh", "-c", "stty size; printf 'a\\rb\\n\\033[31mlast'"]);
    assert_eq!(good(output), "5 30\nb\nlast\n");
    // Fish and others ask the terminal something and wait for it.
    let ask = "stty raw -echo; printf '\\033[c'; head -c 5 | od -An -c";
    assert!(good(run(&["render", "--headless", "--", "sh", "-c", ask])).contains("033"), "nobody answers");
}

#[test]
fn whoever_ends_us_ends_what_is_inside_too() {
    let folder = tempfile::tempdir().unwrap();
    let pid = folder.path().join("pid");
    let script = format!(
        "trap '' TERM HUP; echo $$ > \"{0}.new\"; mv \"{0}.new\" \"{0}\"; while :; do sleep 1; done",
        pid.display()
    );
    let mut us = program()
        .args(["render", "--headless", "--", "sh", "-c", &script])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let start = Instant::now();
    while !pid.exists() {
        assert!(start.elapsed() < LONG);
        std::thread::sleep(Duration::from_millis(5));
    }
    let inside = Pid::from_raw(std::fs::read_to_string(&pid).unwrap().trim().parse().unwrap()).unwrap();
    assert!(test_kill_process(inside).is_ok());
    rustix::process::kill_process(Pid::from_child(&us), Signal::TERM).unwrap();
    assert_eq!(us.wait().unwrap().code(), Some(143));
    // We took it away ourselves, so there is nobody left.
    assert!(test_kill_process(inside).is_err());
}

#[test]
fn round_trips_are_measured_from_inside() {
    let folder = tempfile::tempdir().unwrap();
    let answer = folder.path().join("answer");
    let script = format!("\"$0\" probe latency --json --times 5 > \"{}\"", answer.display());
    let shell = || {
        let mut shell = Command::new("sh");
        shell.args(["-c", &script, env!("CARGO_BIN_EXE_cc-term")]);
        shell
    };
    let (status, text, _) = Person::starts(&mut shell(), Size::USUAL).until_the_end();
    assert!(status.success(), "{text}");
    let all = measures(&std::fs::read_to_string(&answer).unwrap());
    assert_eq!(all.len(), 6);
    for measure in &all {
        let times = &measure.metrics["round_trip_ms"].samples;
        assert!(times.len() == 5 && times.iter().all(|time| (0.0..5000.0).contains(time)), "{measure:?}");
    }

    let script = script.replace("--times 5", "--times 1");
    let mut mute = Command::new("sh");
    mute.args(["-c", &script, env!("CARGO_BIN_EXE_cc-term")]);
    let mut person = Person::starts(&mut mute, Size::USUAL);
    person.answers = false;
    assert_eq!(person.until_the_end().0.code(), Some(1), "a terminal that does not answer is not a fast one");
    let all = measures(&std::fs::read_to_string(&answer).unwrap());
    assert!(all.iter().all(|one| one.metrics.is_empty() && one.failures["no answer in 2 s"] == 1), "{all:?}");
}

#[test]
fn a_multiplexer_is_compared_with_nothing() {
    let args = ["probe", "mux", "--json", "--rounds", "2", "--times", "2", "--round-trips", "2", "--bytes", "300000"];
    let output = run(&args);
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    let all = measures(&good(output));
    let of =
        |mux: &str| all.iter().filter(|one| one.probe == "term.mux" && one.labels["mux"] == mux).collect::<Vec<_>>();
    let none = of("none");
    assert_eq!(none.len(), 1);
    assert_eq!(none[0].metrics["drain_ms"].samples.len(), 4, "{none:?}");
    assert!(none[0].metrics["outside_bytes"].samples[0] > 600_000.0);
    for mux in ["tmux", "zellij"] {
        if said.contains(&format!("{mux}: not installed")) {
            eprintln!("{mux} is not here, so it is not looked at");
            continue;
        }
        for one in of(mux) {
            assert!(one.failures.is_empty(), "{one:?}");
            assert_eq!(one.metrics["drain_ms"].samples.len(), 4, "{one:?}");
            assert!(one.metrics["mux_memory_bytes"].samples[0] > 100_000.0, "{one:?}");
        }
        assert_eq!(of(mux).len(), 2);
    }
}

#[test]
fn a_multiplexer_that_hangs_is_a_failure_and_the_rest_goes_on() {
    use std::os::unix::fs::PermissionsExt;
    let folder = tempfile::tempdir().unwrap();
    let pids = folder.path().join("pids");
    // Whatever they are asked, to stop too, they do not end. The second one leaves somebody behind that keeps its
    // terminal open, and ends.
    let write = |name: &str, script: &str| {
        let path = folder.path().join(name);
        std::fs::write(&path, format!("#!/bin/sh\ntrap '' HUP TERM INT\n{script}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    };
    write("tmux", &format!("echo $$ >> '{}'; while :; do sleep 1; done", pids.display()));
    write("zellij", &format!("(while :; do sleep 1; done) & echo $! >> '{}'", pids.display()));
    let paths = format!("{}:{}", folder.path().display(), std::env::var("PATH").unwrap());
    let args = ["--json", "--rounds", "3", "--times", "1", "--round-trips", "1", "--bytes", "100000"];
    let start = Instant::now();
    let output = program()
        .args(["probe", "mux", "--limit-seconds", "4"])
        .args(args)
        .env("PATH", paths)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    // Four cases of 4 seconds, what it takes to stop them, and three times nothing.
    assert!(start.elapsed() < Duration::from_secs(55), "{:?}", start.elapsed());
    let all = measures(&good(output));
    let of = |mux: &str| {
        let of = all.iter().filter(|one| one.probe == "term.mux" && one.labels["mux"] == mux);
        of.cloned().collect::<Vec<_>>()
    };
    let none = of("none");
    assert!(none[0].failures.is_empty() && none[0].metrics["drain_ms"].samples.len() == 3, "{none:?}");
    for mux in ["tmux", "zellij"] {
        let cases = of(mux);
        assert_eq!(cases.len(), 2);
        for case in cases {
            assert!(case.metrics.is_empty() && case.failures.values().sum::<u64>() == 1, "{case:?}");
        }
    }
    let late = |one: &Measure| one.failures.contains_key("it did not end in 4 s");
    assert!(of("tmux").iter().all(late), "{all:?}");
    let pids = std::fs::read_to_string(&pids).unwrap();
    assert!(pids.lines().count() >= 4, "{pids}");
    for pid in pids.lines() {
        let pid = Pid::from_raw(pid.parse().unwrap()).unwrap();
        // Whoever was left behind is taken away by the system, soon but not at once.
        while test_kill_process(pid).is_ok() {
            assert!(start.elapsed() < LONG * 2, "somebody is still there");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[test]
fn more_and_more_terminals_until_somebody_says() {
    let args = ["probe", "scale", "--json", "--terminals", "1,6", "--seconds", "1.5", "--late-ms", "100000"];
    let output = run(&args);
    let all = measures(&good(output));
    assert!(!all.is_empty());
    for (measure, count) in all.iter().zip([1, 6]) {
        assert_eq!(measure.labels["terminals"], count.to_string());
        assert!(measure.failures.is_empty(), "{measure:?}");
        for metric in ["ready_ms", "late_ms_p95", "round_trip_ms_p50"] {
            assert_eq!(measure.metrics[metric].samples.len(), count, "{metric}: {measure:?}");
        }
        assert!((0.0..=1.5).contains(&measure.metrics["cpu_ratio"].samples[0]), "{measure:?}");
        assert!(measure.notes.iter().any(|note| note.contains("not agents")));
    }
    let late = run(&["probe", "scale", "--terminals", "1,2", "--seconds", "1", "--late-ms", "0"]);
    assert!(String::from_utf8_lossy(&late.stderr).contains("There is no more"), "{late:?}");
    assert!(String::from_utf8_lossy(&late.stdout).matches("term.scale").count() == 1, "{late:?}");
}

#[test]
fn windows_are_only_opened_for_whoever_asks() {
    let output = run(&["probe", "terminals"]);
    assert!(output.status.success() && output.stdout.is_empty(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stderr).contains("--open-windows"));
    assert_eq!(run(&["probe", "terminals", "--only", "xterm"]).status.code(), Some(2));
}

/// Whoever runs an experiment asks this before each terminal, and leaves out what is missing.
#[test]
fn whether_a_terminal_is_installed_is_asked_without_opening_it() {
    let folder = a_terminal_that_nobody_sees();
    let ask = |only: &str| {
        let mut command = program();
        command.args(["probe", "terminals", "--installed", "--only", only]);
        let path = std::env::join_paths([folder.path(), Path::new("/usr/bin"), Path::new("/bin")]).unwrap();
        let output = command.env("PATH", path).env("DISPLAY", ":no-such-screen").output().unwrap();
        (output.status.code(), String::from_utf8(output.stdout).unwrap())
    };
    let (code, said) = ask("alacritty");
    assert!(code == Some(0) || (code == Some(1) && said.contains("alacritty: not installed")), "{code:?} {said}");
    // On a Mac an application is looked for by its identifier, so this one that is only a program is not one.
    if cfg!(target_os = "linux") {
        assert_eq!(ask("rio").0, Some(0));
        assert_eq!(ask("rio,apple-terminal"), (Some(1), "apple-terminal: not installed\n".to_owned()));
    }
    assert_eq!(ask("xterm").0, Some(2));
}

#[test]
fn the_renderer_is_compared_with_nothing() {
    let all = measures(&good(run(&["probe", "render", "--json", "--times", "1", "--bytes", "200000", "--seed", "4"])));
    assert_eq!(all.len(), 12);
    assert!(all.iter().all(|one| one.failures.is_empty()), "{all:?}");
}

/// A folder with a `rio` that is no Rio: it does what a terminal does, and nobody sees it.
fn a_terminal_that_nobody_sees() -> tempfile::TempDir {
    use std::os::unix::fs::PermissionsExt;
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("rio");
    // Rio is told `-e` and what to run.
    let script = format!(
        "#!/bin/sh\nshift\nexec '{}' render --headless --size 120x40 -- \"$@\" > /dev/null\n",
        env!("CARGO_BIN_EXE_cc-term")
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    folder
}

fn with_that_terminal(folder: &Path, args: &[&str]) -> Command {
    let mut command = program();
    let paths = format!("{}:{}", folder.display(), std::env::var("PATH").unwrap());
    command.args(["probe", "terminals", "--open-windows", "--only", "rio", "--json"]).args(args);
    command.env("PATH", paths).env("DISPLAY", ":no-screen").stdin(Stdio::null());
    command
}

#[test]
fn several_windows_do_the_same_at_once_in_both_ways() {
    if cfg!(target_os = "macos") {
        eprintln!("on a Mac it would open real windows");
        return;
    }
    let folder = a_terminal_that_nobody_sees();
    let args = ["--windows", "1,4", "--ways", "pass,render", "--rounds", "2", "--times", "2", "--round-trips", "5"];
    let output =
        with_that_terminal(folder.path(), &args).args(["--bytes", "300000", "--late-ms", "60000"]).output().unwrap();
    let all = measures(&good(output));
    let what: Vec<_> = all.iter().map(|one| (one.labels["windows"].as_str(), one.labels["way"].as_str())).collect();
    assert_eq!(what, [("1", "pass"), ("1", "render"), ("4", "pass"), ("4", "render")]);
    for one in &all {
        let windows: usize = one.labels["windows"].parse().unwrap();
        assert!(one.probe == "term.windows" && one.failures.is_empty(), "{one:?}");
        for (metric, count) in [
            ("ready_ms", windows * 2),
            ("all_ready_ms", 2),
            ("drain_ms", windows * 4),
            ("throughput_bytes_per_s", windows * 4),
            ("all_throughput_bytes_per_s", 2),
            ("round_trip_ms", 10),
        ] {
            assert_eq!(one.metrics[metric].samples.len(), count, "{metric}: {one:?}");
        }
        assert_eq!(one.metrics.contains_key("renderer_memory_bytes"), one.labels["way"] == "render", "{one:?}");
        assert!(!one.notes.iter().any(|note| note.contains("Its window had")), "{one:?}");
    }
}

/// Alacritty on a Mac hangs up on some of those who ask it for a window, and does not always tell them.
#[test]
fn a_window_that_nobody_heard_of_is_asked_for_again() {
    if cfg!(target_os = "macos") {
        eprintln!("on a Mac it would open real windows");
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let folder = tempfile::tempdir().unwrap();
    let (path, asked) = (folder.path().join("alacritty"), folder.path().join("asked"));
    // The first time it says that it failed, and the second one it only looks as if it had not. Five words are of
    // Alacritty, in both forms, and the others are what to run.
    let script = format!(
        r#"#!/bin/sh
if [ "$1" = msg ]; then
  echo once >> '{asked}'
  case "$(wc -l < '{asked}' | tr -d ' ')" in
    1) echo 'Error: Broken pipe' >&2; exit 1 ;;
    2) exit 0 ;;
  esac
  shift 5
  '{us}' render --headless --size 120x40 -- "$@" > /dev/null 2>&1 &
  exit 0
fi
shift 5
exec '{us}' render --headless --size 120x40 -- "$@" > /dev/null
"#,
        asked = asked.display(),
        us = env!("CARGO_BIN_EXE_cc-term")
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut command = program();
    command.args(["probe", "terminals", "--open-windows", "--only", "alacritty", "--json", "--windows", "3"]);
    command.args(["--rounds", "1", "--times", "2", "--round-trips", "2", "--bytes", "300000", "--late-ms", "60000"]);
    let paths = format!("{}:{}", folder.path().display(), std::env::var("PATH").unwrap());
    let output = command.env("PATH", paths).env("DISPLAY", ":no-screen").stdin(Stdio::null()).output().unwrap();
    let all = measures(&good(output));
    assert!(all.len() == 1 && all[0].failures.is_empty(), "{all:?}");
    assert_eq!(all[0].metrics["ready_ms"].samples.len(), 3);
    assert_eq!(std::fs::read_to_string(asked).unwrap().lines().count(), 4);
}

#[test]
fn one_window_through_the_renderer_and_without_it() {
    if cfg!(target_os = "macos") {
        eprintln!("on a Mac it would open real windows");
        return;
    }
    let folder = a_terminal_that_nobody_sees();
    let args = ["--ways", "render,pass", "--rounds", "1", "--times", "2", "--round-trips", "2", "--bytes", "300000"];
    let all = measures(&good(with_that_terminal(folder.path(), &args).output().unwrap()));
    for way in ["pass", "render"] {
        let of = |probe: &str| {
            all.iter().filter(|one| one.probe == probe && one.labels["way"] == way).cloned().collect::<Vec<_>>()
        };
        let whole = of("term.terminals");
        assert!(whole.len() == 1 && whole[0].failures.is_empty(), "{whole:?}");
        assert_eq!(whole[0].metrics["drain_ms"].samples.len(), 2);
        assert_eq!(whole[0].metrics.contains_key("renderer_cpu_ms"), way == "render", "{whole:?}");
        let latency = of("term.terminals.latency");
        assert_eq!(latency.len(), 6);
        let not_the_terminal = |one: &Measure| one.notes.iter().any(|note| note.contains("and not the terminal"));
        assert_eq!(latency.iter().filter(|one| not_the_terminal(one)).count(), if way == "render" { 4 } else { 0 });
    }
}

/// A folder with that terminal and an `xdotool` that says that it has one window, until it is told to unmap it. After
/// that it is gone for so many looks.
fn with_an_xdotool(looks: u32) -> tempfile::TempDir {
    use std::os::unix::fs::PermissionsExt;
    let folder = a_terminal_that_nobody_sees();
    let path = folder.path().join("xdotool");
    let script = format!(
        r#"#!/bin/sh
cd '{folder}'
if [ "$1" = windowunmap ]; then
  [ "$2" = 42 ] && [ -e left ] || echo {looks} > left
  exit 0
fi
[ "$1 $2 $3" = "search --onlyvisible --pid" ] || {{ echo "what is $*?" >&2; exit 1; }}
read left 2> /dev/null < left || left=0
[ "$left" -gt 0 ] || {{ echo 42; exit 0; }}
echo $((left - 1)) > left
exit 1
"#,
        folder = folder.path().display()
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    folder
}

/// Asks for that terminal, seen and hidden, with nothing else to be found.
fn seen_and_hidden(folder: &Path, more: &[&str]) -> (Vec<Measure>, String) {
    let args = ["--seen", "front,hidden,front", "--rounds", "1", "--times", "2", "--round-trips", "2", "--bytes"];
    let mut command = with_that_terminal(folder, &args);
    command.args(["300000"]).args(more).env("PATH", folder).env_remove("WAYLAND_DISPLAY");
    let output = command.output().unwrap();
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    (measures(&good(output)), said)
}

fn of<'a>(all: &'a [Measure], probe: &str, seen: &str) -> &'a Measure {
    let mut found = all.iter().filter(|one| one.probe == probe && one.labels["seen"] == seen);
    let one = found.next().unwrap_or_else(|| panic!("no {probe}, {seen}: {all:?}"));
    assert!(found.next().is_none(), "{all:?}");
    one
}

#[test]
fn a_hidden_window_is_measured_as_the_one_in_front() {
    if cfg!(target_os = "macos") {
        eprintln!("on a Mac it would open real windows");
        return;
    }
    // One look says that it is gone, and the other one that it still is.
    let folder = with_an_xdotool(2);
    let (all, _) = seen_and_hidden(folder.path(), &[]);
    for seen in ["front", "hidden"] {
        let one = of(&all, "term.terminals", seen);
        assert!(one.failures.is_empty() && one.metrics["drain_ms"].samples.len() == 2, "{one:?}");
        let answers = all.iter().filter(|one| one.probe == "term.terminals.latency" && one.labels["seen"] == seen);
        assert_eq!(answers.count(), 6);
    }
    assert!(of(&all, "term.terminals", "hidden").notes.iter().any(|note| note.contains("unmapped")), "{all:?}");
}

#[test]
fn several_windows_are_hidden_together() {
    if cfg!(target_os = "macos") {
        eprintln!("on a Mac it would open real windows");
        return;
    }
    // Two windows, so two processes to ask for in each look.
    let folder = with_an_xdotool(4);
    let (all, _) = seen_and_hidden(folder.path(), &["--windows", "2", "--late-ms", "60000"]);
    for seen in ["front", "hidden"] {
        let one = of(&all, "term.windows", seen);
        assert!(one.failures.is_empty() && one.metrics["drain_ms"].samples.len() == 4, "{one:?}");
    }
}

#[test]
fn a_window_that_does_not_hide_or_comes_back_is_a_failure_and_not_a_number() {
    if cfg!(target_os = "macos") {
        eprintln!("on a Mac it would open real windows");
        return;
    }
    for (looks, why) in [(0, "did not in 10 s"), (1, "came back")] {
        let folder = with_an_xdotool(looks);
        let (all, _) = seen_and_hidden(folder.path(), &[]);
        let hidden = of(&all, "term.terminals", "hidden");
        assert!(hidden.metrics.is_empty() && hidden.failures.len() == 1, "{hidden:?}");
        assert!(hidden.failures.keys().all(|said| said.contains(why)), "{hidden:?}");
        assert!(of(&all, "term.terminals", "front").failures.is_empty(), "{all:?}");
    }
}

#[test]
fn where_nothing_can_be_hidden_only_that_is_left_out_with_its_reason() {
    assert_eq!(run(&["probe", "terminals", "--seen", "sideways"]).status.code(), Some(2));
    if cfg!(target_os = "macos") {
        eprintln!("on a Mac it would open real windows");
        return;
    }
    let folder = a_terminal_that_nobody_sees();
    let (all, said) = seen_and_hidden(folder.path(), &[]);
    assert!(said.contains("left out: hidden: xdotool is not installed"), "{said}");
    assert!(all.iter().all(|one| one.labels["seen"] == "front"), "{all:?}");
    assert!(of(&all, "term.terminals", "front").notes.iter().any(|note| note.contains("Nobody here says")), "{all:?}");
    // Alone there is nothing left to do, and no window is opened for it.
    let mut command = with_that_terminal(folder.path(), &["--seen", "hidden"]);
    let output = command.env("WAYLAND_DISPLAY", "no-screen").output().unwrap();
    assert!(output.status.code() == Some(1) && output.stdout.is_empty(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stderr).contains("under Wayland"), "{output:?}");
}

/// Alacritty and `xdotool` as they are, on the screen of nobody that `CC_TERM_SCREEN` names. Between the probe and
/// `xdotool` there is a script that asks `xwininfo` for that window after each call, so nobody has to look in time.
#[test]
fn a_real_window_is_unmapped_and_reads_everything() {
    use std::os::unix::fs::PermissionsExt;
    let Some(screen) = std::env::var_os("CC_TERM_SCREEN") else {
        eprintln!("skipped: CC_TERM_SCREEN does not say on which screen Alacritty can open a window");
        return;
    };
    let folder = tempfile::tempdir().unwrap();
    let (path, log) = (folder.path().join("xdotool"), folder.path().join("log"));
    let script = format!(
        r#"#!/bin/sh
PATH="${{PATH#*:}}"
xdotool "$@"
code=$?
cd '{folder}'
[ "$1" = windowunmap ] && echo "$2" > window
if [ -e window ]; then
  echo "$1: $(xwininfo -id "$(cat window)" 2>&1 | grep -E 'Map State|error')" >> log
else
  echo "$1" >> log
fi
exit $code
"#,
        folder = folder.path().display()
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut command = program();
    command.args(["probe", "terminals", "--open-windows", "--only", "alacritty", "--json", "--seen", "hidden"]);
    command.args(["--rounds", "1", "--times", "2", "--round-trips", "2", "--bytes", "300000"]);
    let paths = format!("{}:{}", folder.path().display(), std::env::var("PATH").unwrap());
    command.env("PATH", paths).env("DISPLAY", screen).env("LIBGL_ALWAYS_SOFTWARE", "1").env_remove("WAYLAND_DISPLAY");
    let output = command.stdin(Stdio::null()).output().unwrap();
    let log = std::fs::read_to_string(log).unwrap_or_default();
    eprintln!("{log}{output:?}");
    let all = measures(&good(output));
    let one = of(&all, "term.terminals", "hidden");
    assert!(one.failures.is_empty() && one.metrics["drain_ms"].samples.len() == 2, "{one:?}");
    // From when it was unmapped until the last look, that comes when all was read, it was never on the screen.
    let after: Vec<&str> = log.lines().skip_while(|line| !line.starts_with("windowunmap")).collect();
    assert!(after.len() >= 3 && after.iter().all(|line| line.ends_with("Map State: IsUnMapped")), "{log}");
}

#[test]
fn a_window_that_never_begins_is_too_much_and_nobody_is_left() {
    if cfg!(target_os = "macos") {
        eprintln!("on a Mac it would open real windows");
        return;
    }
    use std::os::unix::fs::PermissionsExt;
    let folder = tempfile::tempdir().unwrap();
    let (path, pids) = (folder.path().join("rio"), folder.path().join("pids"));
    std::fs::write(&path, format!("#!/bin/sh\necho $$ >> '{}'\nexec sleep 1000\n", pids.display())).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    let mut us = with_that_terminal(folder.path(), &["--windows", "3"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let start = Instant::now();
    let numbers = || std::fs::read_to_string(&pids).unwrap_or_default();
    while numbers().lines().count() < 3 {
        assert!(start.elapsed() < LONG, "the windows do not open");
        std::thread::sleep(Duration::from_millis(5));
    }
    // Somebody presses Ctrl-C while we wait for them.
    rustix::process::kill_process(Pid::from_child(&us), Signal::INT).unwrap();
    assert_eq!(us.wait().unwrap().code(), Some(130));
    for pid in numbers().lines() {
        assert!(test_kill_process(Pid::from_raw(pid.parse().unwrap()).unwrap()).is_err(), "{pid} is still there");
    }
}

#[test]
fn whoever_took_a_job_is_ended_with_its_terminal() {
    if cfg!(target_os = "macos") {
        eprintln!("on a Mac it would open real windows");
        return;
    }
    let folder = a_terminal_that_nobody_sees();
    // So much to write that it does not end by itself before we are asked to.
    let args = ["--windows", "3", "--ways", "render", "--bytes", "2000000", "--times", "100000"];
    let mut us = with_that_terminal(folder.path(), &args).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    let start = Instant::now();
    let root = Pid::from_child(&us);
    // Three terminals, three renderers and three that write, and us.
    let everybody = loop {
        let everybody = cc_term::processes::with_children(&[root]);
        if everybody.len() >= 10 {
            break everybody;
        }
        assert!(start.elapsed() < LONG, "{everybody:?}");
        std::thread::sleep(Duration::from_millis(5));
    };
    rustix::process::kill_process(root, Signal::TERM).unwrap();
    assert_eq!(us.wait().unwrap().code(), Some(143));
    for pid in everybody {
        // Whoever was left behind is taken away by the system, soon but not at once.
        while test_kill_process(Pid::from_raw(pid).unwrap()).is_ok() {
            assert!(start.elapsed() < LONG * 2, "{pid} is still there");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[test]
fn a_key_is_timed_from_whoever_posts_it_to_who_reads_it() {
    use cc_term::inside::{self, Job};
    use cc_term::probe::keys::{self, Keys};
    use std::sync::atomic::{AtomicBool, Ordering};
    let folder = tempfile::Builder::new().prefix("cc-term-").tempdir_in("/tmp").unwrap();
    let recording = synth(folder.path(), &["--kind", "log", "--bytes", "300000"]);
    let socket = folder.path().join("s");
    let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    let job = Job { far: true, keys: Some(socket), ..Job::new(recording, Size::USUAL, folder.path().join("report")) };
    inside::put_jobs(folder.path(), &[job]).unwrap();
    let session = Session::start(program().arg("inside").arg(folder.path()), Size::USUAL).unwrap();
    let mut keys = Keys::new(&[("terminal", "ours")]);
    let is_over = AtomicBool::new(false);
    let done = std::thread::scope(|scope| {
        // The terminal of the test, that reads all the time and answers.
        scope.spawn(|| {
            let (mut screen, mut piece) = (Screen::new(Size::USUAL), [0; 1 << 14]);
            while !is_over.load(Ordering::SeqCst) {
                if let Some(count) = session.read_within(&mut piece, Duration::from_millis(20)).unwrap() {
                    screen.feed(&piece[..count]);
                    let _ = session.write_all(&screen.take_answers());
                }
            }
        });
        let mut at = 0;
        let done = keys::ask(&listener, 6, &mut cc_term::rng::Rng::new(3), &mut keys, &mut || {
            use lab_core::clock::{Clock, SystemClock};
            at += 1;
            let posted = SystemClock.now().mono_ns;
            // Once it is another key, and the others are the right one, in several ways.
            let bytes: &[u8] = match at {
                3 => b"\x1b[24~",
                4 => b"\x1b[57376u",
                _ => b"\x1b[25~",
            };
            session.write_all(bytes)?;
            Ok(posted)
        });
        let report = inside::wait_report(&folder.path().join("report"), LONG);
        is_over.store(true, Ordering::SeqCst);
        done.and(report)
    });
    let report = done.unwrap().expect("it says how it went");
    assert_eq!(report.error, None);
    let times: Vec<f64> =
        [&keys.idle, &keys.busy].iter().flat_map(|one| one.metrics["key_ms"].samples.clone()).collect();
    assert!(times.len() == 11 && times.iter().all(|time| (0.0..2000.0).contains(time)), "{keys:?}");
    let failed: Vec<&String> = keys.idle.failures.keys().chain(keys.busy.failures.keys()).collect();
    assert_eq!(failed, ["something else came: \\x1b[24~"]);
}

#[test]
fn keys_are_only_posted_for_whoever_asks_and_where_it_can_be() {
    let output = run(&["probe", "keys"]);
    assert!(output.status.success() && output.stdout.is_empty(), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stderr).contains("--open-windows"));
    assert_eq!(run(&["probe", "keys", "--only", "xterm"]).status.code(), Some(2));
    assert_eq!(run(&["probe", "terminals", "--windows", "0"]).status.code(), Some(2));
    assert_eq!(run(&["probe", "terminals", "--ways", "sideways"]).status.code(), Some(2));
    if !cfg!(target_os = "macos") {
        let output = run(&["probe", "keys", "--open-windows"]);
        assert_eq!(output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&output.stderr).contains("only macOS"), "{output:?}");
    }
}
