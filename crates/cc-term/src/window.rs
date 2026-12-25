//! A real terminal, or a multiplexer, that shows what somebody else runs.
//!
//! ```text
//! a program ── its pseudo-terminal ── Shown ── a socket ── our program inside ── the terminal, or tmux in one of ours
//! ```
//!
//! [`Window::open`] opens it with our program inside, that makes a socket. Whoever opens it is the first one there and
//! holds the line: when that one goes, however it ends, our program ends and the window closes with it. After that comes
//! whoever has something to show, one after another. Each one hears how large the window is and which variables it gives
//! to what runs in it, and gets it empty.
//!
//! So a program that is shown stays our child, and works as in that window. **There is one hop more than in reality**:
//! through a socket and through our program. What is written waits until the window has read what came before, apart from
//! the few kilobytes that fit in the socket.

use crate::inside::{self, Job};
use crate::probe::mux::{self, Mux};
use crate::probe::terminals::{self, Installed, Kind, Opened, Ours};
use crate::processes::{self, Usage};
use crate::pty::{Session, timespec};
use crate::screen::Screen;
use crate::tty::Outer;
use crate::{Size, probe, signals};
use cc_host::Who;
use lab_core::experiment::Terminal;
use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::Errno;
use rustix::process::Pid;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// How long a window can take to be there. A dialog that waits for somebody looks like this too.
const TO_BEGIN: Duration = Duration::from_secs(60);
/// How long it has to close by itself, and then to do so because it is asked.
const TO_CLOSE: Duration = Duration::from_secs(2);
/// How long our program inside can take to answer. It can still be writing what the last one left.
const TO_ANSWER: Duration = Duration::from_secs(20);
/// How much fits in the socket, more or less: a real terminal holds as little. The system can take some more.
const FITS: usize = 4096;
/// Of what is typed, how much waits for a program that does not read.
const MOST_TYPED: usize = 1 << 16;
/// While the window does not read, we look this often whether to go on.
const LOOK: Duration = Duration::from_millis(20);
/// As from the beginning, without what the last one left.
const EMPTY: &[u8] = b"\x1bc";

/// What is said when it is not there any more. The error is a [`BrokenPipe`](io::ErrorKind::BrokenPipe).
const GONE: &str = "the window of its terminal went away";

fn gone() -> io::Error {
    io::Error::new(io::ErrorKind::BrokenPipe, GONE)
}

/// What terminals and multiplexers tell to what runs in them about themselves.
pub const VARIABLES: [&str; 26] = [
    "TERM",
    "COLORTERM",
    "TERM_PROGRAM",
    "TERM_PROGRAM_VERSION",
    "TERM_SESSION_ID",
    "TERMINFO",
    "TERMINFO_DIRS",
    "TMUX",
    "TMUX_PANE",
    "ZELLIJ",
    "ZELLIJ_SESSION_NAME",
    "ZELLIJ_PANE_ID",
    "STY",
    "ALACRITTY_LOG",
    "ALACRITTY_SOCKET",
    "ALACRITTY_WINDOW_ID",
    "GHOSTTY_BIN_DIR",
    "GHOSTTY_RESOURCES_DIR",
    "GHOSTTY_SHELL_FEATURES",
    "ITERM_SESSION_ID",
    "KITTY_WINDOW_ID",
    "LC_TERMINAL",
    "LC_TERMINAL_VERSION",
    "VTE_VERSION",
    "WEZTERM_PANE",
    "WINDOWID",
];

/// A terminal or a multiplexer that is here and can be opened.
#[derive(Debug, Clone)]
pub struct Found {
    /// Which one.
    pub terminal: Terminal,
    /// Its version, if it says it.
    pub version: Option<String>,
    what: What,
}

#[derive(Debug, Clone)]
enum What {
    Window(Installed),
    Mux(Mux, PathBuf),
}

/// Looks for it. It opens nothing, and the error is why it cannot be opened here.
pub fn find(terminal: Terminal) -> Result<Found, String> {
    let name = terminal.name();
    let version = |path: &Path| cc_host::environment::version(&path.to_string_lossy());
    let of_mux = |mux| {
        let path = probe::installed(name).ok_or_else(|| format!("{name}: not installed"))?;
        Ok(Found { terminal, version: version(&path), what: What::Mux(mux, path) })
    };
    let kind = match terminal {
        Terminal::Tmux => return of_mux(Mux::Tmux),
        Terminal::Zellij => return of_mux(Mux::Zellij),
        Terminal::Ghostty => Kind::Ghostty,
        Terminal::Rio => Kind::Rio,
        Terminal::Tern => Kind::Tern,
        Terminal::TernStencil => Kind::TernStencil,
        Terminal::Alacritty => Kind::Alacritty,
        Terminal::AppleTerminal => Kind::AppleTerminal,
    };
    let one = terminals::find().0.into_iter().find(|one| one.kind == kind);
    let one = one.ok_or_else(|| format!("{name}: not installed"))?;
    if let Some(why) = terminals::is_in_use(&one) {
        return Err(format!("{name}: {why}"));
    }
    if !terminals::has_screen() {
        return Err(terminals::NO_SCREEN.to_owned());
    }
    // An application says it without being started.
    let version = one.version.clone().or_else(|| if one.path.is_file() { version(&one.path) } else { None });
    Ok(Found { terminal, version, what: What::Window(one) })
}

/// What our program inside says to whoever comes.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Hello {
    size: Size,
    variables: BTreeMap<String, String>,
    /// Its number.
    pid: i32,
    /// Who started it: something of the terminal, or what holds the sessions of a multiplexer.
    parent: Option<i32>,
}

/// Goes to the socket of a window. Nothing: nobody listens there yet.
fn connect(socket: &Path) -> io::Result<Option<(UnixStream, Hello)>> {
    let mut stream = match UnixStream::connect(socket) {
        Ok(stream) => stream,
        Err(problem) if [io::ErrorKind::NotFound, io::ErrorKind::ConnectionRefused].contains(&problem.kind()) => {
            return Ok(None);
        }
        Err(problem) => return Err(problem),
    };
    stream.set_read_timeout(Some(TO_ANSWER))?;
    // One by one, because what is behind the line is not for us to lose.
    let (mut line, mut one) = (Vec::new(), [0]);
    while !line.ends_with(b"\n") {
        stream.read_exact(&mut one)?;
        line.push(one[0]);
    }
    Ok(Some((stream, serde_json::from_slice(&line)?)))
}

/// What our program does in the window until whoever opened it goes, or the window does.
pub(crate) fn show(outer: &Outer, socket: &Path) -> io::Result<()> {
    let listener = UnixListener::bind(socket)?;
    let variables = VARIABLES.iter().filter_map(|name| Some(((*name).to_owned(), std::env::var(name).ok()?))).collect();
    let mut hello = Hello {
        size: outer.size().unwrap_or(Size::USUAL),
        variables,
        pid: rustix::process::getpid().as_raw_nonzero().get(),
        parent: rustix::process::getppid().map(|pid| pid.as_raw_nonzero().get()),
    };
    let (mut owner, mut shown): (Option<UnixStream>, Option<UnixStream>) = (None, None);
    let mut piece = [0; FITS];
    while signals::stopped().is_none() {
        let (typed, came, left, has_more) = {
            let waker = signals::waker();
            let mut all = vec![PollFd::new(outer, PollFlags::IN)];
            // Whoever comes too early waits until the one who is there has gone.
            let nobody = PollFlags::empty();
            all.push(PollFd::new(&listener, if shown.is_some() { nobody } else { PollFlags::IN }));
            let owner_at = owner.as_ref().map(|one| push(&mut all, PollFd::new(one, PollFlags::IN)));
            let shown_at = shown.as_ref().map(|one| push(&mut all, PollFd::new(one, PollFlags::IN)));
            if let Some(waker) = &waker {
                all.push(PollFd::new(waker, PollFlags::IN));
            }
            match poll(&mut all, None) {
                Ok(_) | Err(Errno::INTR) => {}
                Err(problem) => return Err(problem.into()),
            }
            let is = |at: usize| !all[at].revents().is_empty();
            (is(0), is(1), owner_at.is_some_and(is), shown_at.is_some_and(is))
        };
        signals::forget();
        if left {
            return Ok(());
        }
        if typed {
            match outer.read_until(&mut piece, Instant::now())? {
                Some(0) => return Ok(()),
                // Whoever does not hear it any more has gone, and is seen below.
                Some(count) => _ = shown.as_mut().map(|shown| shown.write_all(&piece[..count])),
                None => {}
            }
        }
        if has_more && let Some(stream) = &mut shown {
            match stream.read(&mut piece) {
                Ok(count) if count > 0 => outer.write_all(&piece[..count])?,
                Err(problem) if problem.kind() == io::ErrorKind::Interrupted => {}
                _ => shown = None,
            }
        }
        if came && shown.is_none() {
            let (mut stream, _) = listener.accept()?;
            hello.size = outer.size().unwrap_or(hello.size);
            if owner.is_some() {
                outer.write_all(EMPTY)?;
            }
            let mut line = serde_json::to_vec(&hello)?;
            line.push(b'\n');
            if stream.write_all(&line).is_ok() {
                if owner.is_none() { owner = Some(stream) } else { shown = Some(stream) }
            }
        }
    }
    Ok(())
}

fn push<'a>(all: &mut Vec<PollFd<'a>>, one: PollFd<'a>) -> usize {
    all.push(one);
    all.len() - 1
}

/// A program in a pseudo-terminal of ours, and the window that shows it, if there is one.
#[derive(Debug)]
pub struct Shown {
    /// The program.
    pub session: Session,
    window: Option<UnixStream>,
    /// What answers if there is no window.
    screen: Option<Screen>,
    /// What came from the window, or from our screen, and the program has not read yet.
    typed: Vec<u8>,
}

impl Shown {
    /// Starts a program with the size and the variables of the window that listens at this socket. Without one, it gets
    /// a terminal of [the usual size](Size::USUAL) that nobody sees. That one answers too what a program asks its
    /// terminal, such as which kind it is: Claude Code waits for that, and takes a quarter of a second more to leave if
    /// nobody ever said it.
    pub fn start(command: &mut Command, socket: Option<&Path>) -> io::Result<Self> {
        let Some(socket) = socket else {
            command.env("TERM", "xterm-256color").env("COLORTERM", "truecolor");
            let session = Session::start(command, Size::USUAL)?;
            let screen = Some(Screen::new(Size::USUAL));
            return Ok(Self { session, window: None, screen, typed: Vec::new() });
        };
        // Whatever the error is, there is no window to work in.
        let Ok(Some((window, hello))) = connect(socket) else { return Err(gone()) };
        rustix::net::sockopt::set_socket_send_buffer_size(&window, FITS)?;
        window.set_nonblocking(true)?;
        for name in VARIABLES {
            command.env_remove(name);
        }
        let session = Session::start(command.envs(hello.variables), hello.size)?;
        Ok(Self { session, window: Some(window), screen: None, typed: Vec::new() })
    }

    /// What the program writes, once the window has it, as [`Session::read_within`]. What the window answers and what
    /// somebody types there goes to the program meanwhile. If the window goes away it is an error of the kind
    /// [`BrokenPipe`](io::ErrorKind::BrokenPipe).
    ///
    /// A window that does not read holds it here, until `goes_on` says no.
    pub fn read_within(
        &mut self,
        buffer: &mut [u8],
        limit: Duration,
        goes_on: &dyn Fn() -> bool,
    ) -> io::Result<Option<usize>> {
        if let Some(screen) = &mut self.screen {
            let count = self.session.read_within(buffer, limit)?;
            screen.feed(&buffer[..count.unwrap_or(0)]);
            self.typed.extend(screen.take_answers());
            self.pass_typed()?;
            return Ok(count);
        }
        let end = Instant::now() + limit;
        loop {
            self.pass_typed()?;
            if let Some(count) = self.session.read_within(buffer, Duration::ZERO)? {
                self.write(&buffer[..count], goes_on)?;
                return Ok(Some(count));
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Ok(None);
            }
            self.wait(PollFlags::IN, Some(PollFlags::IN), left)?;
        }
    }

    fn write(&mut self, mut bytes: &[u8], goes_on: &dyn Fn() -> bool) -> io::Result<()> {
        while let Some(window) = self.window.as_ref().filter(|_| !bytes.is_empty()) {
            match rustix::io::write(window, bytes) {
                Ok(count) => bytes = &bytes[count..],
                Err(Errno::INTR) => {}
                Err(Errno::AGAIN) if goes_on() => {
                    self.pass_typed()?;
                    self.wait(PollFlags::IN | PollFlags::OUT, None, LOOK)?;
                }
                Err(Errno::AGAIN) => break,
                Err(_) => return Err(gone()),
            }
        }
        Ok(())
    }

    /// Waits for something of the window, or of the program if somebody asks for that. What is typed can wait too.
    fn wait(&self, window: PollFlags, program: Option<PollFlags>, limit: Duration) -> io::Result<()> {
        let typed = if self.typed.is_empty() { PollFlags::empty() } else { PollFlags::OUT };
        let mut all = Vec::new();
        if let Some(program) = program.map(|how| how | typed).or((!typed.is_empty()).then_some(typed)) {
            all.push(PollFd::new(&self.session, program));
        }
        all.extend(self.window.as_ref().map(|one| PollFd::new(one, window)));
        match poll(&mut all, Some(&timespec(limit))) {
            Ok(_) | Err(Errno::INTR) => Ok(()),
            Err(problem) => Err(problem.into()),
        }
    }

    /// Gives to the program what has come from the window, as far as it reads.
    fn pass_typed(&mut self) -> io::Result<()> {
        let mut piece = [0; FITS];
        while let Some(window) = self.window.as_ref().filter(|_| self.typed.len() < MOST_TYPED) {
            match rustix::io::read(window, &mut piece) {
                Ok(count) if count > 0 => self.typed.extend_from_slice(&piece[..count]),
                Err(Errno::INTR) => {}
                Err(Errno::AGAIN) => break,
                _ => return Err(gone()),
            }
        }
        // It may have ended, and nobody reads it any more.
        let count = self.session.write_some(&self.typed).unwrap_or(self.typed.len());
        self.typed.drain(..count);
        Ok(())
    }
}

/// What the terminal used until some moment, by its processes.
#[derive(Debug, Clone, Default)]
pub struct Used(BTreeMap<i32, Usage>);

impl Used {
    /// How much processor from that moment to this one. Nothing if the system says nothing of them now.
    pub fn since(&self, before: &Self) -> Option<Duration> {
        (!self.0.is_empty()).then(|| processes::spent(&before.0, &self.0))
    }

    /// The memory that they had, all together.
    pub fn memory_bytes(&self) -> Option<u64> {
        processes::together(&self.0).map(|usage| usage.memory_bytes)
    }
}

/// A window, or a session of a multiplexer, that is open. When it is let go of it closes, and nobody is left.
#[derive(Debug)]
pub struct Window {
    /// While it is there, our program inside is.
    owner: Option<UnixStream>,
    place: PathBuf,
    hello: Hello,
    around: Around,
}

#[derive(Debug)]
enum Around {
    /// What was made for it goes away after the window.
    Terminal {
        opened: Opened,
        _ours: Ours,
    },
    Mux(Outside),
}

impl Window {
    /// Opens it and waits until our program runs inside. All that it needs goes into `folder`, that has to be ours, empty
    /// and with a short path: a socket cannot have a long one. `stop` says whether to leave it.
    ///
    /// Our program is the one that runs now, so it has to do [`inside::run`] when it is started with `inside PATH`.
    pub fn open(found: &Found, folder: &Path, stop: &dyn Fn() -> bool) -> io::Result<Self> {
        let place = folder.join("w");
        std::fs::create_dir(&place)?;
        let socket = place.join("s");
        let report = place.join("report");
        let job = Job { window: Some(socket.clone()), ..Job::new(PathBuf::new(), Size::USUAL, report.clone()) };
        let mut around = match &found.what {
            What::Window(one) => {
                let ours = Ours::prepare(one, folder)?;
                Around::Terminal { opened: ours.open(&place, &[job], &mut || 0)?, _ours: ours }
            }
            What::Mux(mux, program) => {
                inside::put_jobs(&place, &[job])?;
                Around::Mux(Outside::start(*mux, program, folder, &place)?)
            }
        };
        let limit = Instant::now() + TO_BEGIN;
        let (owner, hello) = loop {
            if let Some(there) = connect(&socket)? {
                break there;
            }
            if let Some(report) = inside::wait_report(&report, Duration::ZERO)? {
                return Err(io::Error::other(report.error.unwrap_or_else(|| GONE.to_owned())));
            }
            let ended = match &mut around {
                Around::Terminal { opened, .. } => opened.has_ended(),
                Around::Mux(outside) => outside.has_ended(),
            };
            if let Some(why) = ended {
                return Err(io::Error::other(why));
            }
            if stop() {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "somebody asked us to end"));
            }
            if Instant::now() > limit {
                let said = match &around {
                    Around::Terminal { opened, .. } => opened.last_words(),
                    Around::Mux(_) => None,
                };
                return Err(terminals::nothing_came("no window came", said));
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        if let Around::Mux(outside) = &mut around {
            outside.holds(&owner, &hello)?;
        }
        Ok(Self { owner: Some(owner), place, hello, around })
    }

    /// Where whoever has something to show goes: see [`Shown::start`].
    pub fn socket(&self) -> PathBuf {
        self.place.join("s")
    }

    /// How large it was when it opened. It can be another one than [the usual one](Size::USUAL), that it is asked for.
    pub fn size(&self) -> Size {
        self.hello.size
    }

    /// The processes of the terminal or of the multiplexer, without our program inside.
    fn pids(&mut self) -> Vec<Pid> {
        let Some(inside) = Pid::from_raw(self.hello.pid) else { return Vec::new() };
        match &mut self.around {
            Around::Terminal { opened, .. } => opened.pids(inside),
            Around::Mux(outside) => outside.pids(inside),
        }
    }

    /// What it has used until now. Neither what the system does to put it on the screen nor our program is in it.
    pub fn used(&mut self) -> Used {
        Used(processes::each(self.pids()))
    }

    /// All that is there for it, to be known again by somebody else if we are killed.
    pub fn who(&mut self) -> Vec<Who> {
        let inside = u32::try_from(self.hello.pid).ok();
        let others = self.pids().into_iter().filter_map(|pid| u32::try_from(pid.as_raw_nonzero().get()).ok());
        others.chain(inside).filter_map(Who::now).collect()
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // Our program ends, and most close with it.
        self.owner = None;
        match &mut self.around {
            Around::Terminal { opened, .. } => opened.end(TO_CLOSE),
            Around::Mux(outside) => outside.end(),
        }
        inside::end_all(&self.place, Duration::from_secs(1));
    }
}

/// A multiplexer, and the terminal of ours where somebody looks at it.
#[derive(Debug)]
struct Outside {
    stop: Option<Command>,
    client: Option<Who>,
    server: Option<Who>,
    /// Whether it may end.
    is_over: Arc<AtomicBool>,
    /// Whether it did, and nobody looks any more.
    has_gone: Arc<AtomicBool>,
    owner: Arc<OnceLock<UnixStream>>,
    /// It says what was on the screen at the end.
    thread: Option<JoinHandle<String>>,
}

impl Outside {
    fn start(mux: Mux, program: &Path, folder: &Path, place: &Path) -> io::Result<Self> {
        let (mut command, stop) = mux.commands(program, folder, place, Size::USUAL, true)?;
        // What this terminal understands.
        command.env("COLORTERM", "truecolor");
        let mut session = Session::start(&mut command, Size::USUAL)?;
        let client = u32::try_from(session.pid().as_raw_nonzero().get()).ok().and_then(Who::now);
        let (is_over, has_gone) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicBool::new(false)));
        let owner = Arc::new(OnceLock::<UnixStream>::new());
        let (over, gone, line) = (is_over.clone(), has_gone.clone(), owner.clone());
        let thread = std::thread::spawn(move || {
            let ended = mux::run_until(&mut session, || true, || over.load(Ordering::SeqCst));
            gone.store(true, Ordering::SeqCst);
            // The session of the multiplexer goes on without anybody who sees it. That is not what was asked for.
            if let Some(line) = line.get() {
                let _ = line.shutdown(Shutdown::Both);
            }
            ended.map_or_else(|problem| problem.to_string(), |(_, _, said)| said)
        });
        Ok(Self { stop, client, server: None, is_over, has_gone, owner, thread: Some(thread) })
    }

    /// Our program inside is there.
    fn holds(&mut self, owner: &UnixStream, hello: &Hello) -> io::Result<()> {
        self.server = hello.parent.and_then(|pid| u32::try_from(pid).ok()).and_then(Who::now);
        let _ = self.owner.set(owner.try_clone()?);
        if self.has_gone.load(Ordering::SeqCst) { Err(gone()) } else { Ok(()) }
    }

    fn has_ended(&mut self) -> Option<String> {
        if !self.has_gone.load(Ordering::SeqCst) {
            return None;
        }
        let said = self.thread.take().and_then(|thread| thread.join().ok()).unwrap_or_default();
        Some(mux::did_not_answer(&said).to_string())
    }

    fn pids(&self, inside: Pid) -> Vec<Pid> {
        let not_theirs = processes::with_children(&[inside]);
        let mut all = tree_of([&self.client, &self.server]);
        all.retain(|pid| !not_theirs.contains(&pid.as_raw_nonzero().get()));
        all
    }

    fn end(&mut self) {
        let is_there = |who: &Option<Who>| who.as_ref().is_some_and(Who::is_there);
        let start = Instant::now();
        while is_there(&self.server) && start.elapsed() < TO_CLOSE {
            std::thread::sleep(Duration::from_millis(5));
        }
        // If nobody knows its number, it is only asked.
        if (self.server.is_none() || is_there(&self.server))
            && let Some(stop) = &mut self.stop
        {
            mux::tell_to_end(stop);
        }
        self.is_over.store(true, Ordering::SeqCst);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
        processes::end(|| tree_of([&self.server]), Duration::from_secs(1));
    }
}

impl Drop for Outside {
    fn drop(&mut self) {
        if self.thread.is_some() {
            self.end();
        }
    }
}

/// Those of these that are still there, and all that they started.
fn tree_of<'a>(roots: impl IntoIterator<Item = &'a Option<Who>>) -> Vec<Pid> {
    let there = roots.into_iter().flatten().filter(|who| who.is_there());
    let roots: Vec<Pid> = there.filter_map(|who| Pid::from_raw(i32::try_from(who.pid).ok()?)).collect();
    if roots.is_empty() {
        return Vec::new();
    }
    processes::with_children(&roots).into_iter().filter_map(Pid::from_raw).collect()
}
