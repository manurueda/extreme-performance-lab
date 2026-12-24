//! The program, as somebody would start it.

use lab_core::lab::Lab;
use std::io::{BufRead, BufReader};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

/// A lab of its own, whose server ends with it.
struct Home(tempfile::TempDir);

impl Home {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn path(&self) -> &Path {
        self.0.path()
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cc-resources"));
        command.arg("--lab").arg(self.path()).args(arguments).stdin(Stdio::null());
        // These tests can run inside of a turn themselves.
        command.env_remove("CC_RESOURCES_TICKET").env_remove("CC_LAB_HOME");
        command
    }

    fn run(&self, arguments: &[&str]) -> Output {
        self.command(arguments).output().unwrap()
    }

    /// A machine of a test can be short of anything, and here that must not matter.
    fn serve(&self) {
        let output = self.run(&[
            "serve",
            "--background",
            "--cpus",
            "2",
            "--leave-memory",
            "0",
            "--leave-disk",
            "0",
            "--idle-exit-s",
            "60",
        ]);
        assert!(output.status.success(), "{output:?}");
    }

    fn status(&self) -> cc_resources::status::Status {
        let output = self.run(&["--json", "status"]);
        assert!(output.status.success(), "{output:?}");
        serde_json::from_slice(&output.stdout).unwrap()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let lab = Lab::open(self.path()).unwrap();
        if let Ok(Some(status)) = cc_resources::client::status(&lab) {
            // SAFETY: it takes two numbers, and it is the server of this lab.
            unsafe { libc::kill(status.pid as i32, libc::SIGTERM) };
        }
        let _ = std::fs::remove_dir_all(lab.sockets());
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn until(what: &str, good: impl Fn() -> bool) {
    let limit = Instant::now() + Duration::from_secs(30);
    while !good() {
        assert!(Instant::now() < limit, "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn it_starts_a_server_and_ends_as_the_command_ends() {
    let home = Home::new();
    assert_eq!(home.run(&["status"]).status.code(), Some(1));
    let output = home.run(&["run", "--require", "--", "sh", "-c", "echo $CARGO_MAKEFLAGS; exit 42"]);
    assert_eq!(output.status.code(), Some(42), "{output:?}");
    assert!(text(&output.stdout).contains("--jobserver-auth=fifo:/tmp/"), "{output:?}");
    // It stays for the next one, and has counted this one.
    until("it is counted", || home.status().totals.failed == 1);
    assert!(text(&home.run(&["status"]).stdout).contains("1 failed"));
    assert!(text(&home.run(&["status", "--prometheus"]).stdout).contains("cc_resources_granted_total 1\n"));
    let output = home.run(&["run", "--", "sh", "-c", "kill -TERM $$"]);
    assert_eq!((output.status.code(), output.status.signal()), (None, Some(libc::SIGTERM)), "{output:?}");
    assert_eq!(home.run(&["run", "--", "/no/such/program"]).status.code(), Some(2));
    assert_eq!(home.run(&["stop"]).status.code(), Some(0));
    assert_eq!(home.run(&["status"]).status.code(), Some(1));
}

#[test]
fn what_is_sent_to_it_goes_to_the_command() {
    let home = Home::new();
    home.serve();
    let script = "trap 'echo told; exit 7' TERM; echo ready; while :; do sleep 0.05; done";
    let mut child = home.command(&["run", "--", "sh", "-c", script]).stdout(Stdio::piped()).spawn().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    assert_eq!(lines.next().unwrap().unwrap(), "ready");
    // SAFETY: it takes two numbers, and it is our child.
    unsafe { libc::kill(child.id() as i32, libc::SIGTERM) };
    assert_eq!(lines.next().unwrap().unwrap(), "told");
    assert_eq!(child.wait().unwrap().code(), Some(7));
}

#[test]
fn a_turn_ends_when_its_owner_is_killed() {
    let home = Home::new();
    home.serve();
    let script = "echo $$; exec sleep 100";
    let mut first =
        home.command(&["run", "--cpus", "2", "--", "sh", "-c", script]).stdout(Stdio::piped()).spawn().unwrap();
    let mut lines = BufReader::new(first.stdout.take().unwrap()).lines();
    let sleeper: i32 = lines.next().unwrap().unwrap().parse().unwrap();
    let output = home.run(&["run", "--patience-s", "1", "--", "true"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert_eq!(home.status().active[0].cpus, 2);
    first.kill().unwrap();
    first.wait().unwrap();
    let output = home.run(&["run", "--patience-s", "30", "--", "echo", "mine"]);
    assert_eq!(text(&output.stdout), "mine\n", "{output:?}");
    // Nobody can tell the command when its owner is killed like this, so it is still there, and goes here.
    // SAFETY: it takes two numbers, and it is the one that said its number to us.
    assert_eq!(unsafe { libc::kill(sleeper, libc::SIGKILL) }, 0);
}

#[test]
fn a_command_inside_of_another_does_not_wait_for_it() {
    let home = Home::new();
    home.serve();
    let ours = env!("CARGO_BIN_EXE_cc-resources");
    let lab = home.path().to_str().unwrap();
    let output = home.run(&["run", "--cpus", "2", "--", ours, "--lab", lab, "run", "--cpus", "2", "--", "echo", "in"]);
    assert_eq!(text(&output.stdout), "in\n", "{output:?}");
}

#[test]
fn without_a_server_it_runs_and_says_so() {
    let home = Home::new();
    // Something else is where the folder of the sockets should be.
    let sockets = Lab::open(home.path()).unwrap().sockets();
    std::fs::write(&sockets, "in the way").unwrap();
    let output = home.run(&["run", "--", "echo", "all the same"]);
    let refused = home.run(&["run", "--require", "--", "echo", "no"]);
    std::fs::remove_file(&sockets).unwrap();
    assert_eq!(text(&output.stdout), "all the same\n", "{output:?}");
    assert!(text(&output.stderr).contains("without a turn"), "{output:?}");
    assert_eq!((refused.status.code(), refused.stdout.len()), (Some(2), 0), "{refused:?}");
}

#[test]
fn services_of_the_lab() {
    let home = Home::new();
    std::fs::write(
        home.path().join("services.toml"),
        "[one]\ncommand = [\"sh\", \"-c\", \"touch up; sleep 100\"]\nhealth = { command = [\"test\", \"-e\", \"UP\"] }\n"
            .replace("UP", &home.path().join("up").display().to_string()),
    )
    .unwrap();
    home.serve();
    let ours = env!("CARGO_BIN_EXE_cc-resources");
    let lab = home.path().to_str().unwrap();
    let output = home.run(&["services", "with", "one", "--", ours, "--lab", lab, "--json", "services", "list"]);
    assert!(output.status.success(), "{output:?}");
    let one: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        (one["name"].as_str(), one["state"].as_str(), one["users"].as_u64()),
        (Some("one"), Some("ready"), Some(1))
    );
    assert_eq!(home.run(&["services", "with", "two", "--", "true"]).status.code(), Some(2));
    until("it is off", || text(&home.run(&["services", "list"]).stdout).contains("off"));
}

#[test]
fn a_service_does_not_get_the_secrets_of_whoever_came_first() {
    let home = Home::new();
    let up = home.path().join("up").display().to_string();
    let toml = "[one]\ncommand = [\"sh\", \"-c\", \"env > UP.new; mv UP.new UP; sleep 100\"]\n\
                health = { command = [\"test\", \"-e\", \"UP\"] }\nenv = { OWN_TOKEN = \"said\" }\n";
    std::fs::write(home.path().join("services.toml"), toml.replace("UP", &up)).unwrap();
    let mut first = home.command(&["serve", "--background", "--leave-disk", "0"]);
    let output = first.env("SOMEBODYS_API_KEY", "hunter2").env("PLAIN", "yes").output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let output = home.run(&["services", "with", "one", "--", "true"]);
    assert!(output.status.success(), "{output:?}");
    let has = std::fs::read_to_string(&up).unwrap();
    assert!(has.contains("PLAIN=yes") && has.contains("OWN_TOKEN=said") && !has.contains("hunter2"), "{has}");
}

/// A repository with three packages: `app` uses `base`, and `alone` nobody.
fn repository(folder: &Path) {
    let write = |path: &str, text: &str| {
        let path = folder.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n");
    for (name, uses) in [("base", ""), ("app", "[dependencies]\nbase = { path = \"../base\" }\n"), ("alone", "")] {
        let manifest = format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{uses}");
        write(&format!("crates/{name}/Cargo.toml"), &manifest);
        write(&format!("crates/{name}/src/lib.rs"), "");
    }
    write("README.md", "hello");
    write(".gitignore", "target\nCargo.lock\n");
    for arguments in [
        &["init", "-q", "-b", "main"][..],
        &["add", "-A"],
        &["-c", "user.name=x", "-c", "user.email=x@localhost", "-c", "commit.gpgsign=false", "commit", "-qm", "x"],
    ] {
        assert!(Command::new("git").args(arguments).current_dir(folder).status().unwrap().success());
    }
}

#[test]
fn what_a_change_can_break() {
    let home = Home::new();
    let folder = home.path().join("work");
    std::fs::create_dir(&folder).unwrap();
    repository(&folder);
    let ask = |arguments: &[&str]| {
        let output = home.command(arguments).current_dir(&folder).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        text(&output.stdout)
    };
    let changed = || ask(&["affected", "--base", "main"]);
    assert_eq!(changed(), "");
    std::fs::write(folder.join("README.md"), "bye").unwrap();
    assert_eq!(changed(), "");
    // Without a commit, and without Git knowing it.
    std::fs::write(folder.join("crates/base/src/new.rs"), "").unwrap();
    assert_eq!(changed(), "cargo nextest run -p app -p base\ncargo test --doc -p app -p base\n");
    std::fs::write(folder.join("Cargo.toml"), "[workspace]\nresolver = \"2\"\nmembers = [\"crates/*\"]\n").unwrap();
    assert!(changed().contains("--workspace"));
    assert!(ask(&["affected", "--all"]).starts_with("cargo fmt"));
    let output = home.command(&["affected", "--base", "nobody"]).current_dir(&folder).output().unwrap();
    assert_eq!(output.status.code(), Some(2), "{output:?}");
}

#[test]
fn a_real_cargo_in_short() {
    let home = Home::new();
    let folder = home.path().join("work");
    std::fs::create_dir(&folder).unwrap();
    repository(&folder);
    let code = "pub fn f() -> u32 { \"x\" }\n";
    std::fs::write(folder.join("crates/alone/src/lib.rs"), code).unwrap();
    let digest = |arguments: &[&str]| {
        let mut command = home.command(&["--json", "digest", "--"]);
        // Whatever is said to the Cargo that runs this test is not for that one.
        let ours = std::env::vars_os().map(|(name, _)| name);
        for name in ours.filter(|name| name.to_string_lossy().starts_with("CARGO_") && name != "CARGO_HOME") {
            command.env_remove(name);
        }
        let output = command.args(arguments).current_dir(&folder).output().unwrap();
        let digest: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|_| panic!("{output:?}"));
        (output.status.code(), digest)
    };
    let (code, found) = digest(&["cargo", "check", "--offline", "-p", "alone"]);
    assert_eq!((code, found["exit_code"].as_i64()), (Some(101), Some(101)), "{found}");
    assert_eq!(found["failures"][0]["name"], "E0308", "{found}");
    assert_eq!(found["failures"][0]["place"], "crates/alone/src/lib.rs:1:21", "{found}");
    assert_eq!(found["failures_total"], 1, "{found}");
    let log = std::fs::read_to_string(PathBuf::from(found["log"].as_str().unwrap())).unwrap();
    assert!(log.contains("mismatched types") && !log.contains("\"reason\""), "{log}");

    let tests = "#[test]\nfn good() {}\n#[test]\nfn bad() {\n    assert_eq!(1, 2, \"numbers\");\n}\n";
    std::fs::write(folder.join("crates/alone/src/lib.rs"), tests).unwrap();
    let (code, found) = digest(&["cargo", "test", "--offline", "-p", "alone"]);
    assert_eq!(code, Some(101), "{found}");
    assert_eq!((found["tests_passed"].as_u64(), found["tests_failed"].as_u64()), (Some(1), Some(1)), "{found}");
    assert_eq!(found["failures"][0]["name"], "bad", "{found}");
    assert_eq!(found["failures"][0]["place"], "crates/alone/src/lib.rs:5:5", "{found}");
}

#[test]
fn with_the_queue_and_without_it() {
    let home = Home::new();
    let script = "sleep 0.05; test -n \"{copy}\"";
    let output = home.run(&[
        "probe",
        "contention",
        "--copies",
        "3",
        "--repeat",
        "2",
        "--memory",
        "1M",
        "--",
        "sh",
        "-c",
        script,
    ]);
    assert!(output.status.success(), "{output:?}");
    let all: Vec<lab_core::measure::Measure> =
        text(&output.stdout).lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!(all.iter().map(|one| one.labels["queue"].as_str()).collect::<Vec<_>>(), ["without", "with"]);
    for one in &all {
        assert_eq!((one.metrics["wall_ms"].samples.len(), one.metrics["queue_ms"].samples.len()), (2, 6), "{one:?}");
    }
    let output = home.run(&["probe", "contention", "--copies", "1", "--repeat", "1", "--memory", "1M", "--", "false"]);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
}
