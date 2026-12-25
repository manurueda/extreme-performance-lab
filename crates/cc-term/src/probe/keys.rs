//! How long a key takes from the system until a program in a terminal has it.
//!
//! We post a key to the terminal ([`keyboard`]) and note the moment. Our program inside of its window reads it and notes
//! the moment too, by the same clock. In between are the system, the terminal and the pseudo-terminal. **What is not in
//! between is the way back**: how long it takes until somebody sees the letter needs a camera or a capture of the screen.
//!
//! The key only goes to a process that we started ourselves, and only while it has a window on the screen.

use crate::Size;
use crate::gate::now_ns;
use crate::inside::{Job, millis};
use crate::keyboard::{self, Heard, heard};
use crate::probe::terminals::{self, Kind, Ours};
use crate::probe::{put, short_folder};
use crate::pty::wait_for;
use crate::replay::{PIECE, Ready};
use crate::rng::Rng;
use crate::signals;
use crate::synth::{self, Length};
use crate::tty::Outer;
use lab_core::measure::{Measure, Unit};
use lab_core::socket::unless_gone;
use rustix::event::PollFlags;
use rustix::process::Pid;
use serde::{Deserialize, Serialize};
use std::io::{self, BufRead, BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How long a key can take.
const LIMIT: Duration = Duration::from_secs(2);

/// How long we wait for a window that has to say something else.
const PATIENCE: Duration = Duration::from_secs(60);

/// After so many keys in a row that did not arrive, there will be none.
const ENOUGH: u64 = 3;

/// How long a terminal is left alone when it has started, and when it has read what kept it busy.
const SETTLE: Duration = Duration::from_millis(1500);
const REST: Duration = Duration::from_millis(30);

/// The most bytes that one of the two says at once.
const LONGEST_LINE: u64 = 4096;

/// What to do.
#[derive(Debug, Clone)]
pub struct Options {
    /// How many times each terminal is started.
    pub rounds: u32,
    /// How many keys of each kind each time.
    pub times: u32,
    /// Only those with these names. None: all.
    pub only: Vec<String>,
    /// For the order.
    pub seed: u64,
}

/// What we ask of the program in the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Ask {
    /// Wait for a key, with nothing to draw.
    Idle,
    /// Wait for a key, and write all the time.
    Busy,
    /// It is over.
    End,
}

/// What it says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Said {
    /// The window is there.
    Ready,
    /// The key can come.
    Waiting,
    /// It came at this moment.
    Key(u64),
    /// It did not come.
    Nothing,
    /// Something else came.
    Other(String),
}

/// One end of the socket between the two.
struct Line {
    from: BufReader<UnixStream>,
}

impl Line {
    fn new(stream: UnixStream) -> io::Result<Self> {
        // What it said before it went still counts.
        unless_gone(stream.set_read_timeout(Some(PATIENCE)))?;
        unless_gone(stream.set_write_timeout(Some(PATIENCE)))?;
        Ok(Self { from: BufReader::new(stream) })
    }

    fn say(&mut self, what: &impl Serialize) -> io::Result<()> {
        let mut line = serde_json::to_vec(what)?;
        line.push(b'\n');
        self.from.get_mut().write_all(&line)
    }

    fn hear<T: for<'a> Deserialize<'a>>(&mut self) -> io::Result<T> {
        let mut line = Vec::new();
        let read = self.from.by_ref().take(LONGEST_LINE).read_until(b'\n', &mut line);
        match read {
            Ok(0) => Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the other side has gone")),
            Ok(_) => Ok(serde_json::from_slice(&line)?),
            Err(problem) if problem.kind() == io::ErrorKind::WouldBlock => {
                Err(io::Error::new(io::ErrorKind::TimedOut, "the other side says nothing"))
            }
            Err(problem) => Err(problem),
        }
    }
}

/// What our program does inside of the window: it waits for each key that is asked for, and says when it came. The
/// terminal has to be [raw](Outer::raw).
pub(crate) fn listen(outer: &Outer, busy: &Ready, socket: &Path) -> io::Result<()> {
    let mut line = Line::new(UnixStream::connect(socket)?)?;
    // Terminals that know it have a sequence for every key, and the others do not care.
    outer.write_all(b"\x1b[>1u")?;
    let done = answer_all(outer, busy, &mut line);
    outer.write_all(b"\x1b[<u")?;
    done
}

fn answer_all(outer: &Outer, busy: &Ready, line: &mut Line) -> io::Result<()> {
    line.say(&Said::Ready)?;
    loop {
        // Whatever came before is not the answer to the next one.
        outer.forget_input();
        let said = match line.hear()? {
            Ask::End => return Ok(()),
            Ask::Idle => {
                line.say(&Said::Waiting)?;
                wait_key(outer)?
            }
            Ask::Busy => {
                let is_over = AtomicBool::new(false);
                std::thread::scope(|scope| {
                    // So that the terminal has something in front of the key from the beginning.
                    outer.write_all(&busy.text()[..busy.text().len().min(PIECE)])?;
                    let writer = scope.spawn(|| busy.keep_writing(outer, &mut || is_over.load(Ordering::SeqCst)));
                    let said = line.say(&Said::Waiting).and_then(|()| wait_key(outer));
                    is_over.store(true, Ordering::SeqCst);
                    writer.join().map_err(|_| io::Error::other("whoever writes has failed"))??;
                    said
                })?
            }
        };
        if said == Said::Nothing || matches!(said, Said::Other(_)) {
            outer.forget_input();
        }
        // The next one can be with nothing to draw, so what is on its way has to be read first.
        busy.ask(outer)?;
        signals::pause(REST);
        line.say(&said)?;
    }
}

fn wait_key(outer: &Outer) -> io::Result<Said> {
    let end = Instant::now() + LIMIT;
    let (mut all, mut piece, mut first) = (Vec::new(), [0; 256], None);
    loop {
        match outer.read_until(&mut piece, end)? {
            None if all.is_empty() => return Ok(Said::Nothing),
            None => return Ok(Said::Other(describe(&all))),
            Some(0) => return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the terminal has gone")),
            Some(count) => {
                // The first byte is what counts, if it comes in pieces.
                let at = *first.get_or_insert_with(now_ns);
                all.extend_from_slice(&piece[..count]);
                match heard(&all) {
                    Heard::Key => return Ok(Said::Key(at)),
                    Heard::Part => {}
                    Heard::Other => return Ok(Said::Other(describe(&all))),
                }
            }
        }
    }
}

/// What came instead of the key. What somebody types is not repeated, and a sequence of the terminal is.
fn describe(bytes: &[u8]) -> String {
    let is_sequence = bytes.first() == Some(&0x1b) && bytes.len() <= 16;
    if is_sequence { bytes.escape_ascii().to_string() } else { "something that somebody typed".to_owned() }
}

/// What came out, for a terminal with nothing to draw and for one that draws.
#[derive(Debug, Clone)]
pub struct Keys {
    /// With nothing to draw.
    pub idle: Measure,
    /// While it draws.
    pub busy: Measure,
}

impl Keys {
    /// Nothing yet, with these labels.
    pub fn new(labels: &[(&str, &str)]) -> Self {
        let new = |load| {
            let mut measure = Measure::new("term.keys").label("load", load);
            measure.labels.extend(labels.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())));
            measure
        };
        Self { idle: new("idle"), busy: new("busy") }
    }
}

/// Waits at this socket for the program in the window, and asks it for so many keys of each kind, in a drawn order.
///
/// `press` makes the key come and gives the moment just before. If it fails there are no more keys: the window may not be
/// ours any more.
pub fn ask(
    listener: &UnixListener,
    times: u32,
    rng: &mut Rng,
    keys: &mut Keys,
    press: &mut dyn FnMut() -> io::Result<u64>,
) -> io::Result<()> {
    let mut line = Line::new(accept(listener)?)?;
    expect(&mut line, &Said::Ready)?;
    let mut cases = [(Ask::Idle, &mut keys.idle, 0), (Ask::Busy, &mut keys.busy, 0)];
    for _ in 0..times {
        rng.shuffle(&mut cases);
        for (load, measure, in_a_row) in &mut cases {
            if *in_a_row >= ENOUGH {
                continue;
            }
            line.say(load)?;
            expect(&mut line, &Said::Waiting)?;
            // Not always at the same distance from the moment in which it draws.
            if !signals::pause(Duration::from_micros(rng.between(500, 12_000) as u64)) {
                return Err(io::Error::new(io::ErrorKind::Interrupted, "somebody asked us to end"));
            }
            let posted = press()?;
            let why = match line.hear()? {
                Said::Key(at) if at >= posted => {
                    measure.sample("key_ms", Unit::Ms, millis(Duration::from_nanos(at - posted)));
                    *in_a_row = 0;
                    continue;
                }
                Said::Key(_) => "a key came before we posted it".to_owned(),
                Said::Nothing => format!("it did not come in {} s", LIMIT.as_secs()),
                Said::Other(what) => format!("something else came: {what}"),
                Said::Ready | Said::Waiting => return Err(io::Error::other("the window does not follow")),
            };
            measure.failed(why);
            *in_a_row += 1;
        }
    }
    line.say(&Ask::End)
}

fn expect(line: &mut Line, what: &Said) -> io::Result<()> {
    let said: Said = line.hear()?;
    if said == *what { Ok(()) } else { Err(io::Error::other(format!("the window said {said:?} and not {what:?}"))) }
}

/// Waits for whoever comes, but not for ever.
fn accept(listener: &UnixListener) -> io::Result<UnixStream> {
    let end = Instant::now() + PATIENCE;
    while signals::stopped().is_none() && Instant::now() < end {
        if wait_for(listener, PollFlags::IN, (Instant::now() + Duration::from_millis(100)).min(end))? {
            return Ok(listener.accept()?.0);
        }
    }
    Err(io::Error::new(
        io::ErrorKind::TimedOut,
        "nothing came out of it. Is the screen locked, or does it ask somebody something?",
    ))
}

/// Opens a window of each terminal and posts keys to it. The second thing that it gives is what was left out, and why.
/// Whoever calls this has asked [`keyboard::allowed`] first.
pub fn measure(options: &Options) -> io::Result<(Vec<Measure>, Vec<String>)> {
    keyboard::allowed()?;
    let folder = short_folder()?;
    let output = folder.path().join("output.cast");
    let mut bytes = Vec::new();
    synth::recording(synth::Kind::Log, 1, Size::USUAL, Length::bytes(1_000_000)).write(&mut bytes)?;
    put(&output, &bytes)?;

    let (found, mut left_out) = terminals::chosen(&options.only);
    let mut ready: Vec<(Ours, Keys)> = Vec::new();
    for one in found {
        let name = one.kind.name();
        if one.kind == Kind::TernStencil {
            // Its one program has all of its windows, so a key could go to one that is not ours.
            left_out.push(format!("{name}: its windows share one program with those of its owner"));
            continue;
        }
        let mut labels = vec![("terminal", name)];
        labels.extend(one.version.as_deref().map(|version| ("version", version)));
        match Ours::prepare(&one, folder.path()) {
            Ok(ours) => ready.push((ours, Keys::new(&labels))),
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
            let place = folder.path().join(format!("{round}-{at}"));
            std::fs::create_dir(&place)?;
            let (ours, keys) = &mut ready[*at];
            if let Err(problem) = one_window(ours, keys, &place, &output, options.times, &mut rng) {
                keys.idle.failed(problem.to_string());
                keys.busy.failed(problem.to_string());
            }
        }
    }
    let note = "Until our program had the key. It is not the time until somebody sees the letter: that needs a camera or a \
                capture of the screen.";
    let mut measures = Vec::new();
    for (_, keys) in ready {
        for mut measure in [keys.idle, keys.busy] {
            measure.notes.push(note.to_owned());
            measure.notes.push(format!("Order drawn with the seed {}.", options.seed));
            measures.push(measure);
        }
    }
    Ok((measures, left_out))
}

fn one_window(ours: &Ours, keys: &mut Keys, place: &Path, output: &Path, times: u32, rng: &mut Rng) -> io::Result<()> {
    let socket = place.join("s");
    let listener = UnixListener::bind(&socket)?;
    let job = Job {
        settle_ms: SETTLE.as_millis() as u64,
        far: true,
        keys: Some(socket),
        ..Job::new(output.to_owned(), Size::USUAL, place.join("report"))
    };
    let mut opened = ours.open(place, &[job], &mut || 0)?;
    let mut whom: Option<Pid> = None;
    ask(&listener, times, rng, keys, &mut || {
        let pid = match whom {
            Some(pid) => pid,
            None => *whom.insert(ours.main_process()?),
        };
        // Its number could be of somebody else by now, and its window could have been closed.
        if !ours.is_ours(pid) || keyboard::windows(pid).is_none_or(|count| count == 0) {
            return Err(io::Error::other("its window is not there any more, so no key was posted"));
        }
        keyboard::press(pid)
    })?;
    opened.end(Duration::from_secs(3));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_somebody_types_is_not_repeated() {
        assert_eq!(describe(b"\x1b[24~"), "\\x1b[24~");
        assert!(!describe(b"hunter2").contains("hunter2"));
        assert!(!describe(b"\x1b[200~a long secret that was pasted\x1b[201~").contains("secret"));
    }

    #[test]
    fn a_window_that_says_nonsense_is_an_error() {
        for (said, why) in [("\"later\"\n", "unknown variant"), ("", "has gone"), ("\"waiting\"\n", "and not Ready")] {
            let folder = short_folder().unwrap();
            let socket = folder.path().join("s");
            let listener = UnixListener::bind(&socket).unwrap();
            let mut stream = UnixStream::connect(&socket).unwrap();
            stream.write_all(said.as_bytes()).unwrap();
            drop(stream);
            let mut keys = Keys::new(&[]);
            let problem = ask(&listener, 1, &mut Rng::new(1), &mut keys, &mut || panic!("no key")).unwrap_err();
            assert!(problem.to_string().contains(why), "{said:?}: {problem}");
        }
    }
}
