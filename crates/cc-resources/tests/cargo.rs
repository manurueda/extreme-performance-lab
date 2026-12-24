//! Real Cargos at once, through the program: how many compilers run at the same time, and what is left when one dies.

use cc_resources::client;
use cc_resources::status::Status;
use lab_core::lab::Lab;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

/// The processors that the server gives.
const BUDGET: usize = 2;

/// How many crates each workspace has. Nobody uses another one, so all of them can be compiled at once.
const CRATES: usize = 6;

/// How many compilers each Cargo would start on its own, whatever machine this is.
const JOBS: &str = "4";

/// A lab with its server, three workspaces, and a compiler that writes down when it begins and ends.
struct Home {
    folder: tempfile::TempDir,
    lab: Lab,
}

impl Home {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let lab = Lab::open(folder.path().join("lab")).unwrap();
        std::fs::create_dir(lab.root()).unwrap();
        for name in ["one", "two", "three"] {
            let root = folder.path().join(name);
            for number in 0..CRATES {
                let one = root.join(format!("crates/{name}{number}"));
                std::fs::create_dir_all(one.join("src")).unwrap();
                let manifest =
                    format!("[package]\nname = \"{name}{number}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n");
                std::fs::write(one.join("Cargo.toml"), manifest).unwrap();
                std::fs::write(one.join("src/lib.rs"), "pub fn f() -> u32 {\n    7\n}\n").unwrap();
            }
            std::fs::write(root.join("Cargo.toml"), "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n")
                .unwrap();
        }
        // Cargo also asks the compiler what it is. That is not a compilation, and takes no turn. A line goes in one
        // write to the end of the file, so the lines are in the order in which things happened.
        let script = "#!/bin/sh\n\
                      case \" $* \" in *' --crate-name ___ '*) exec \"$@\" ;; *' --crate-name '*) ;; *) exec \"$@\" ;; esac\n\
                      echo \"begin $PPID\" >> \"$COMPILERS\"\n\
                      sleep 0.2\n\
                      \"$@\"\n\
                      code=$?\n\
                      echo \"end $PPID\" >> \"$COMPILERS\"\n\
                      exit $code\n";
        let wrapper = folder.path().join("wrapper");
        std::fs::write(&wrapper, script).unwrap();
        std::fs::set_permissions(&wrapper, std::fs::Permissions::from_mode(0o755)).unwrap();
        Self { folder, lab }
    }

    fn program(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cc-resources"));
        command.arg("--lab").arg(self.lab.root()).stdin(Stdio::null());
        command
    }

    fn serve(&self) {
        let budget = BUDGET.to_string();
        let output = self
            .program()
            .env_remove(client::INSIDE)
            .args(["serve", "--background", "--cpus", &budget, "--leave-memory", "0", "--leave-disk", "0"])
            .args(["--idle-exit-s", "120"])
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
    }

    /// Starts to build a workspace, with a turn or on its own. Its compilers write in the file `log`.
    fn build(&self, name: &str, queue: bool, log: &str) -> Child {
        let mut command = if queue {
            let mut command = self.program();
            command.args(["run", "--require", "--memory", "1M", "--", "cargo"]);
            command
        } else {
            Command::new("cargo")
        };
        // What is said to the Cargo that runs this test is not for these.
        for (variable, _) in std::env::vars_os() {
            let text = variable.to_string_lossy();
            if (text.starts_with("CARGO") && text != "CARGO_HOME") || text.starts_with("RUSTC") || text == "RUSTFLAGS" {
                command.env_remove(&variable);
            }
        }
        for variable in ["MAKEFLAGS", "MFLAGS", client::INSIDE] {
            command.env_remove(variable);
        }
        command
            .args(["build", "--offline"])
            .current_dir(self.folder.path().join(name))
            .env("CARGO_BUILD_JOBS", JOBS)
            .env("RUSTC_WRAPPER", self.folder.path().join("wrapper"))
            .env("COMPILERS", self.log(log))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap()
    }

    fn log(&self, name: &str) -> PathBuf {
        self.folder.path().join(name)
    }

    /// Builds the three at once, and gives the most compilers that there were at the same time.
    fn all_at_once(&self, queue: bool, log: &str) -> usize {
        let children = ["one", "two", "three"].map(|name| self.build(name, queue, log));
        children.into_iter().for_each(|child| good(&child.wait_with_output().unwrap()));
        peak(&self.log(log), 3 * CRATES)
    }

    fn forget_builds(&self) {
        for name in ["one", "two", "three"] {
            std::fs::remove_dir_all(self.folder.path().join(name).join("target")).unwrap();
        }
    }

    fn status(&self) -> Status {
        client::status(&self.lab).unwrap().unwrap()
    }

    fn until(&self, what: &str, done: impl Fn(&Status) -> bool) {
        let limit = Instant::now() + Duration::from_secs(60);
        loop {
            let status = self.status();
            if done(&status) {
                return;
            }
            assert!(Instant::now() < limit, "{what}: {status:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        if let Ok(Some(status)) = client::status(&self.lab) {
            // SAFETY: it takes two numbers, and it is the server of this lab.
            unsafe { libc::kill(status.pid as i32, libc::SIGTERM) };
        }
        let _ = std::fs::remove_dir_all(self.lab.sockets());
    }
}

fn good(output: &Output) {
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{}: {said}", output.status);
    // Cargo says so when it finds a jobserver that it cannot use, and then it makes one of its own.
    assert!(!said.contains("jobserver"), "{said}");
}

/// The most that ran at the same time, of so many that began and ended.
fn peak(log: &Path, expected: usize) -> usize {
    let text = std::fs::read_to_string(log).unwrap();
    let (mut now, mut most, mut began) = (0_usize, 0, 0);
    for line in text.lines() {
        if line.starts_with("begin ") {
            now += 1;
            began += 1;
            most = most.max(now);
        } else {
            now = now.checked_sub(1).expect("nobody ends before they begin");
        }
    }
    assert_eq!((began, now), (expected, 0), "{text}");
    most
}

#[test]
fn three_cargos_share_the_processors() {
    let home = Home::new();
    let without = home.all_at_once(false, "without");
    home.forget_builds();
    home.serve();
    let with = home.all_at_once(true, "with");
    println!("compilers at once: {without} without the queue, {with} with it");
    // Two turns fit in the budget, each with the compiler that it never asks for. The first one can have taken the token
    // that was left over, and keeps it while it has work: so there can be one more until it gives it back.
    let tokens = BUDGET - 1;
    assert!((BUDGET..=BUDGET + tokens).contains(&with), "{with} with the queue");
    assert!(without > BUDGET + 3, "{without} without the queue");
    home.until("everything is back", |status| {
        (status.active.len(), status.tokens, status.tokens_free) == (0, BUDGET as u32, BUDGET as u32)
    });
    assert_eq!((home.status().totals.granted, home.status().totals.failed), (3, 0));
}

#[test]
fn a_cargo_that_is_killed_takes_nothing_with_it() {
    let home = Home::new();
    home.serve();
    let first = home.build("one", true, "killed");
    // It is alone, so it has its own compiler and the token that is left.
    home.until("it has a token", |status| (status.active.len(), status.tokens, status.tokens_free) == (1, 1, 0));
    // Whoever takes the token starts its compiler a moment later.
    let limit = Instant::now() + Duration::from_secs(60);
    let cargo: i32 = loop {
        let text = std::fs::read_to_string(home.log("killed")).unwrap_or_default();
        if let Some(line) = text.lines().find(|line| line.starts_with("begin ")) {
            break line["begin ".len()..].parse().unwrap();
        }
        assert!(Instant::now() < limit, "no compiler has begun");
        std::thread::sleep(Duration::from_millis(5));
    };
    // Its token has to be in its hands at the end, or this shows nothing.
    assert_eq!(home.status().tokens_free, 0);
    // SAFETY: it takes two numbers. It is the Cargo that has just started a compiler, and our program waits for it.
    assert_eq!(unsafe { libc::kill(cargo, libc::SIGKILL) }, 0);
    let output = first.wait_with_output().unwrap();
    assert_eq!(output.status.signal(), Some(libc::SIGKILL), "{output:?}");
    home.until("its token is back", |status| {
        (status.active.len(), status.tokens, status.tokens_free) == (0, BUDGET as u32, BUDGET as u32)
    });

    // And it is a good one: the next Cargo, alone, has two compilers at once.
    good(&home.build("two", true, "next").wait_with_output().unwrap());
    assert_eq!(peak(&home.log("next"), CRATES), BUDGET);
}
