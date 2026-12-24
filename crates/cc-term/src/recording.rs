//! What a program wrote to its terminal, and when.
//!
//! The format is asciicast v2 (<https://docs.asciinema.org/manual/asciicast/v2/>), the one of asciinema: a first line
//! with the size, and then a line for each thing that happened, `[seconds, kind, text]`. So others can play them too. In
//! the first line we add `cc_term`, that says where the text comes from. Whoever does not know it ignores it.

use crate::Size;
use crate::screen::Screen;
use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{self, BufRead, BufReader, BufWriter, Write};
use std::path::Path;
use std::time::{Duration, Instant};

/// We do not read a file larger than this.
const LARGEST_FILE: u64 = 4 << 30;

/// Where the text of a recording comes from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "text")]
pub enum Origin {
    /// It is what a program wrote, as it was. It can have anything in it: code, names, keys.
    AsItWas,
    /// Its letters and numbers were replaced by others.
    Replaced,
    /// Nobody wrote it: it was made from this seed.
    Invented {
        /// Always the same recording for the same seed.
        seed: u64,
        /// What it looks like.
        kind: String,
    },
}

/// What happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    /// The program wrote this.
    Output(String),
    /// Somebody typed this. We never record it, but others do.
    Input(String),
    /// The terminal changed its size.
    Resize(Size),
    /// Somebody left a mark here, with this name.
    Marker(String),
}

/// Something that happened, and when: from the beginning of the recording.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moment {
    /// How long after the beginning.
    pub at: Duration,
    /// What it was.
    pub what: What,
}

/// What a program wrote to its terminal, and when.
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    /// How large the terminal was at the beginning.
    pub size: Size,
    /// Where the text comes from. Nothing: another program made it, and it does not say.
    pub origin: Option<Origin>,
    /// Everything that happened, in order.
    pub moments: Vec<Moment>,
}

#[derive(Serialize, Deserialize)]
struct Header {
    version: u32,
    width: u16,
    height: u16,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    cc_term: Option<Origin>,
}

impl Recording {
    /// How long it takes.
    pub fn length(&self) -> Duration {
        self.moments.last().map_or(Duration::ZERO, |last| last.at)
    }

    /// What the program wrote, piece by piece.
    pub fn output(&self) -> impl Iterator<Item = (Duration, &str)> {
        self.moments.iter().filter_map(|moment| match &moment.what {
            What::Output(text) => Some((moment.at, text.as_str())),
            _ => None,
        })
    }

    /// Everything that the program wrote, one after another.
    pub fn text(&self) -> String {
        self.output().map(|(_, text)| text).collect()
    }

    /// Reads a file.
    pub fn read(path: &Path) -> Result<Self, lab_core::Error> {
        let failed = |source| lab_core::Error::file(path, source);
        let file = File::open(path).map_err(failed)?;
        if file.metadata().map_err(failed)?.len() > LARGEST_FILE {
            return Err(lab_core::Error::content(path, "it has more than 4 GiB, and we do not read so much"));
        }
        Self::parse(BufReader::with_capacity(1 << 16, file)).map_err(|problem| match problem.kind() {
            io::ErrorKind::InvalidData => lab_core::Error::content(path, problem),
            _ => failed(problem),
        })
    }

    /// Reads what is in one.
    pub fn parse(lines: impl BufRead) -> io::Result<Self> {
        let wrong = |line: usize, problem: String| {
            io::Error::new(io::ErrorKind::InvalidData, format!("line {line}: {problem}"))
        };
        let mut lines = lines.lines().enumerate().map(|(at, line)| (at + 1, line));
        let first = lines.next().ok_or_else(|| wrong(1, "it is empty".into()))?.1?;
        let header: serde_json::Value =
            serde_json::from_str(&first).map_err(|_| wrong(1, "it is not a recording (asciicast v2)".into()))?;
        if header.get("version").and_then(serde_json::Value::as_u64) != Some(2) {
            return Err(wrong(1, "it is not version 2 of asciicast, the only one that we read".into()));
        }
        let header: Header = serde_json::from_value(header).map_err(|problem| wrong(1, problem.to_string()))?;
        if header.width == 0 || header.height == 0 {
            return Err(wrong(1, "a terminal without columns or without lines".into()));
        }
        let mut moments: Vec<Moment> = Vec::new();
        for (number, line) in lines {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }
            let (at, kind, text): (f64, String, String) =
                serde_json::from_str(&line).map_err(|problem| wrong(number, problem.to_string()))?;
            let at = Duration::try_from_secs_f64(at).map_err(|_| wrong(number, format!("{at} is not a time")))?;
            let what = match kind.as_str() {
                "o" => What::Output(text),
                "i" => What::Input(text),
                "r" => What::Resize(text.parse().map_err(|problem| wrong(number, problem))?),
                "m" => What::Marker(text),
                // Whoever comes later can have others.
                _ => continue,
            };
            // Nobody can play what goes back in time.
            let at = moments.last().map_or(at, |last| last.at.max(at));
            moments.push(Moment { at, what });
        }
        Ok(Self { size: Size::new(header.width, header.height), origin: header.cc_term, moments })
    }

    /// Writes it.
    pub fn write(&self, to: impl Write) -> io::Result<()> {
        let mut writer = Writer::start(to, self.size, self.origin.clone())?;
        self.moments.iter().try_for_each(|moment| writer.add(moment.at, &moment.what))?;
        writer.to.flush()
    }
}

/// Writes a recording while it happens.
struct Writer<W: Write> {
    to: W,
}

impl<W: Write> Writer<W> {
    fn start(mut to: W, size: Size, origin: Option<Origin>) -> io::Result<Self> {
        let header = Header { version: 2, width: size.cols, height: size.rows, cc_term: origin };
        serde_json::to_writer(&mut to, &header)?;
        to.write_all(b"\n")?;
        Ok(Self { to })
    }

    fn add(&mut self, at: Duration, what: &What) -> io::Result<()> {
        let size;
        let (kind, text) = match what {
            What::Output(text) => ("o", text),
            What::Input(text) => ("i", text),
            What::Marker(text) => ("m", text),
            What::Resize(new) => {
                size = new.to_string();
                ("r", &size)
            }
        };
        // Whole microseconds, so that what is read is what was written.
        serde_json::to_writer(&mut self.to, &(at.as_micros() as f64 / 1e6, kind, text))?;
        self.to.write_all(b"\n")
    }
}

/// Cuts bytes into text, because a program's writes and a terminal's reads do not end where letters do.
#[derive(Debug, Default)]
pub struct Letters {
    half: Vec<u8>,
    /// How many times there was something that is not UTF-8. It is replaced, as terminals do.
    pub wrong: u64,
}

impl Letters {
    /// The text until the last whole letter. The rest waits for the next bytes.
    pub fn add(&mut self, bytes: &[u8]) -> String {
        self.half.extend_from_slice(bytes);
        let mut text = String::with_capacity(self.half.len());
        let mut start = 0;
        while start < self.half.len() {
            match std::str::from_utf8(&self.half[start..]) {
                Ok(rest) => {
                    text.push_str(rest);
                    start = self.half.len();
                }
                Err(problem) => {
                    let good = start + problem.valid_up_to();
                    text.push_str(&String::from_utf8_lossy(&self.half[start..good]));
                    start = good;
                    // Without a length, it is a letter that has not ended.
                    let Some(length) = problem.error_len() else { break };
                    text.push(char::REPLACEMENT_CHARACTER);
                    self.wrong += 1;
                    start += length;
                }
            }
        }
        self.half.drain(..start);
        text
    }
}

/// Records a program: writes down what it writes, and gives it on.
pub struct Recorder {
    writer: Writer<BufWriter<File>>,
    start: Instant,
    letters: Letters,
    saved: Instant,
    /// If nobody else answers the program, this does.
    screen: Option<Screen>,
    /// How many bytes it has seen.
    pub bytes: u64,
}

impl Recorder {
    /// Begins now, in this file, that has to be empty. If there is no terminal where the program is seen, it has to
    /// answer what the program asks.
    pub fn start(file: File, size: Size, answers: bool) -> io::Result<Self> {
        let mut writer = Writer::start(BufWriter::with_capacity(1 << 16, file), size, Some(Origin::AsItWas))?;
        writer.to.flush()?;
        let start = Instant::now();
        Ok(Self {
            writer,
            start,
            letters: Letters::default(),
            saved: start,
            screen: answers.then(|| Screen::new(size)),
            bytes: 0,
        })
    }

    /// How many times there was something that is not UTF-8.
    pub fn wrong_letters(&self) -> u64 {
        self.letters.wrong
    }

    /// Ends, and leaves everything in the file.
    pub fn end(mut self) -> io::Result<()> {
        self.writer.to.flush()
    }
}

impl crate::relay::Through for Recorder {
    fn output(&mut self, bytes: &[u8], now: Instant, out: &mut Vec<u8>) -> io::Result<()> {
        out.extend_from_slice(bytes);
        self.bytes += bytes.len() as u64;
        if let Some(screen) = &mut self.screen {
            screen.feed(bytes);
        }
        let text = self.letters.add(bytes);
        if !text.is_empty() {
            self.writer.add(now.saturating_duration_since(self.start), &What::Output(text))?;
        }
        // If the machine goes down, little is lost.
        if now.saturating_duration_since(self.saved) > Duration::from_secs(1) {
            self.saved = now;
            self.writer.to.flush()?;
        }
        Ok(())
    }

    fn resized(&mut self, size: Size, now: Instant) -> io::Result<()> {
        self.writer.add(now.saturating_duration_since(self.start), &What::Resize(size))
    }

    fn answers(&mut self) -> Vec<u8> {
        self.screen.as_mut().map(Screen::take_answers).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::relay::Through;

    #[test]
    fn what_is_written_is_read() {
        let at = Duration::from_micros;
        let one = Recording {
            size: Size::USUAL,
            origin: Some(Origin::Invented { seed: 7, kind: "log".into() }),
            moments: vec![
                Moment { at: at(0), what: What::Output("\x1b[31m字\r\n\"quoted\"".into()) },
                Moment { at: at(1_234_567), what: What::Resize(Size::new(80, 24)) },
                Moment { at: at(1_234_568), what: What::Marker("here".into()) },
                Moment { at: at(9_999_999_999), what: What::Input("q".into()) },
            ],
        };
        let mut bytes = Vec::new();
        one.write(&mut bytes).unwrap();
        assert!(bytes.starts_with(
            br#"{"version":2,"width":120,"height":40,"cc_term":{"text":"invented","seed":7,"kind":"log"}}"#
        ));
        assert_eq!(Recording::parse(&bytes[..]).unwrap(), one);
        assert_eq!(one.length(), at(9_999_999_999));
    }

    #[test]
    fn one_of_asciinema_is_read() {
        let text = r#"{"version": 2, "width": 80, "height": 24, "timestamp": 1504467315, "title": "Demo", "env": {"TERM": "xterm-256color", "SHELL": "/bin/zsh"}}
[0.248848, "o", "\u001b[1;31mHello \u001b[32mWorld!\u001b[0m\n"]
[1.001376, "o", "That was ok\rThis is better."]
[1.500000, "m", ""]

[2.143733, "x", "what nobody knows yet"]
[2.0, "o", "back in time"]
"#;
        let one = Recording::parse(text.as_bytes()).unwrap();
        assert_eq!((one.size, one.origin.clone(), one.moments.len()), (Size::new(80, 24), None, 4));
        assert_eq!(one.output().count(), 3);
        assert_eq!(one.moments[0].at, Duration::from_micros(248_848));
        let late = Recording::parse(&b"{\"version\":2,\"width\":1,\"height\":1}\n[5,\"o\",\"a\"]\n[1,\"o\",\"b\"]"[..])
            .unwrap();
        assert_eq!(late.moments[1].at, Duration::from_secs(5));
    }

    #[test]
    fn what_is_not_a_recording_says_where() {
        let head = "{\"version\":2,\"width\":80,\"height\":24}\n";
        for (text, says) in [
            ("".to_owned(), "line 1"),
            ("hello".to_owned(), "line 1"),
            ("{\"version\":3,\"term\":{\"cols\":80,\"rows\":24}}".to_owned(), "version 2"),
            ("{\"version\":2,\"width\":0,\"height\":24}".to_owned(), "line 1"),
            (format!("{head}[0,\"o\",\"a\"]\n[1,\"o\"]"), "line 3"),
            (format!("{head}[-1,\"o\",\"a\"]"), "line 2"),
            (format!("{head}[1e300,\"o\",\"a\"]"), "line 2"),
            (format!("{head}[1,\"r\",\"80\"]"), "line 2"),
        ] {
            let problem = Recording::parse(text.as_bytes()).unwrap_err().to_string();
            assert!(problem.contains(says), "{text:?}: {problem}");
        }
    }

    #[test]
    fn letters_cut_anywhere_are_whole() {
        let text = "a字é🚀\u{301}z";
        for cut in 0..=text.len() {
            let mut letters = Letters::default();
            let (one, two) = text.as_bytes().split_at(cut);
            assert_eq!(letters.add(one) + &letters.add(two), text);
            assert_eq!(letters.wrong, 0);
        }
        let mut letters = Letters::default();
        assert_eq!(letters.add(b"a\xffb\xe5\xad"), "a\u{fffd}b");
        assert_eq!(letters.add(b"!"), "\u{fffd}!");
        assert_eq!(letters.wrong, 2);
    }

    #[test]
    fn a_recorder_keeps_what_it_gives_on() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("one.cast");
        let mut recorder = Recorder::start(File::create(&path).unwrap(), Size::USUAL, true).unwrap();
        let (now, mut out) = (Instant::now(), Vec::new());
        for piece in ["one 字".as_bytes(), &"字".as_bytes()[..1], &"字".as_bytes()[1..]] {
            recorder.output(piece, now, &mut out).unwrap();
        }
        recorder.output(b"\x1b[6n", now, &mut Vec::new()).unwrap();
        assert_eq!(recorder.answers(), "\x1b[1;9R".as_bytes());
        recorder.resized(Size::new(10, 5), now + Duration::from_secs(1)).unwrap();
        assert_eq!((String::from_utf8(out).unwrap().as_str(), recorder.bytes), ("one 字字", 14));
        recorder.end().unwrap();
        let read = Recording::read(&path).unwrap();
        assert_eq!((read.text().as_str(), read.origin), ("one 字字\x1b[6n", Some(Origin::AsItWas)));
        assert_eq!(read.moments.last().unwrap().what, What::Resize(Size::new(10, 5)));
    }
}
