//! A window that shows what somebody else runs. The terminal around it is ours here, so each side can be seen.

use cc_term::inside::Job;
use cc_term::pty::Session;
use cc_term::window::Shown;
use cc_term::{Size, inside};
use std::cell::Cell;
use std::io::{ErrorKind, Read};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, Instant};

const LONG: Duration = Duration::from_secs(30);
const SIZE: Size = Size { cols: 90, rows: 30 };

/// Our program in a terminal, and whoever opened it.
struct Window {
    terminal: Session,
    owner: UnixStream,
    folder: tempfile::TempDir,
}

impl Window {
    fn open() -> Self {
        // The path of a socket cannot be long.
        let folder = tempfile::tempdir_in("/tmp").unwrap();
        let socket = folder.path().join("s");
        let report = folder.path().join("report");
        let job = Job { window: Some(socket.clone()), ..Job::new(PathBuf::new(), SIZE, report) };
        inside::put_jobs(folder.path(), &[job]).unwrap();
        let mut command = Command::new(env!("CARGO_BIN_EXE_cc-term"));
        command.arg("inside").arg(folder.path()).env("TERM", "xterm-strange").env("TERM_PROGRAM", "strange");
        let terminal = Session::start(command.env_remove("COLORTERM"), SIZE).unwrap();
        let start = Instant::now();
        let mut owner = loop {
            match UnixStream::connect(&socket) {
                Ok(owner) => break owner,
                Err(problem) => assert!(start.elapsed() < LONG, "nobody listens: {problem}"),
            }
            std::thread::sleep(Duration::from_millis(5));
        };
        let mut one = [0];
        while one != *b"\n" {
            owner.read_exact(&mut one).unwrap();
        }
        Self { terminal, owner, folder }
    }

    /// Something in it. Whoever measures is in another terminal.
    fn shows(&self, script: &str) -> Shown {
        let mut command = Command::new("sh");
        command.args(["-c", script]).current_dir(self.folder.path()).env("COLORTERM", "mine").env("TERM_PROGRAM", "x");
        Shown::start(&mut command, Some(&self.folder.path().join("s"))).unwrap()
    }

    /// What it draws, until this is in it.
    fn draws(&self, text: &str) -> String {
        let (mut all, mut piece, start) = (String::new(), [0; 4096], Instant::now());
        while !all.contains(text) {
            assert!(start.elapsed() < LONG, "no {text:?}: {all:?}");
            let count = self.terminal.read_within(&mut piece, LONG).unwrap().expect("it draws nothing");
            all.push_str(&String::from_utf8_lossy(&piece[..count]));
        }
        all
    }
}

/// What the program writes, until this is in it.
fn writes(shown: &mut Shown, text: &str) -> String {
    let (mut all, mut piece) = (String::new(), [0; 4096]);
    while !all.contains(text) {
        let count = shown.read_within(&mut piece, LONG, &|| true).unwrap().expect("it writes nothing");
        assert!(count > 0, "it ended without {text:?}: {all:?}");
        all.push_str(&String::from_utf8_lossy(&piece[..count]));
    }
    all
}

#[test]
fn a_program_works_with_the_size_and_the_variables_of_the_window_and_hears_what_is_typed_there() {
    let window = Window::open();
    let script = "stty size; echo \"$TERM $TERM_PROGRAM ${COLORTERM-none}\"; read line; echo \"got $line\"; sleep 600";
    // One after another, and each one finds it empty.
    for _ in 0..2 {
        let mut shown = window.shows(script);
        let said = writes(&mut shown, "none\r\n");
        assert_eq!(said, "30 90\r\nxterm-strange strange none\r\n");
        let drawn = window.draws("none\r\n");
        assert!(drawn.starts_with("\x1bc") && drawn.ends_with(&said), "{drawn:?}");
        window.terminal.write_all(b"hello\r").unwrap();
        writes(&mut shown, "got hello");
        window.draws("got hello\r\n");
    }
}

#[test]
fn without_a_window_ours_says_which_terminal_it_is() {
    let mut command = Command::new("sh");
    command.args(["-c", "stty raw -echo; printf '\\033[c'; head -c 9 | od -An -c"]);
    let mut shown = Shown::start(&mut command, None).unwrap();
    let said = writes(&mut shown, "\n");
    // Each `od` leaves as much room as it likes.
    assert_eq!(said.split_whitespace().collect::<String>(), "\x1b[c033[?62;22c");
}

#[test]
fn a_window_that_does_not_read_holds_the_program() {
    let window = Window::open();
    let mut shown = window.shows("head -c 1000000 /dev/zero | tr '\\0' x; touch done; echo; echo end; sleep 600");
    let (mut piece, mut passed) = (vec![0; 1 << 16], 0);
    // It is full, and nobody makes room.
    let looks = Cell::new(0);
    let goes_on = || {
        looks.set(looks.get() + 1);
        looks.get() < 10
    };
    while looks.get() < 10 {
        passed += shown.read_within(&mut piece, LONG, &goes_on).unwrap().unwrap();
    }
    assert!(passed < 300_000, "{passed} bytes went by, and nobody has read them");
    assert!(!window.folder.path().join("done").exists());
    // When it reads again, all goes on.
    std::thread::scope(|scope| {
        scope.spawn(|| window.draws("end"));
        writes(&mut shown, "end");
    });
    assert!(window.folder.path().join("done").exists());
}

#[test]
fn a_window_that_dies_is_an_error_and_not_a_silence() {
    let mut window = Window::open();
    let mut shown = window.shows("echo ready; sleep 600");
    writes(&mut shown, "ready");
    window.terminal.kill().unwrap();
    let problem = shown.read_within(&mut [0; 100], LONG, &|| true).unwrap_err();
    assert_eq!(problem.kind(), ErrorKind::BrokenPipe, "{problem}");
    let mut command = Command::new("true");
    let nobody = Shown::start(&mut command, Some(&window.folder.path().join("s"))).unwrap_err();
    assert_eq!(nobody.kind(), ErrorKind::BrokenPipe, "{nobody}");
}

#[test]
fn it_ends_with_whoever_opened_it() {
    let Window { mut terminal, owner, folder } = Window::open();
    assert!(terminal.try_wait().unwrap().is_none());
    drop(owner);
    assert!(terminal.wait_within(LONG).unwrap().expect("it is still there").success());
    drop(folder);
}
