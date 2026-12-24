//! Recordings that nobody recorded, made from a seed. They look like the terminal of a session of an agent, and have
//! nothing of anybody in them, so they can be shared and are the same everywhere.
//!
//! They look like it, and that is all: how much of each thing there is, is our choice. For what a session of yours does
//! there is `record`.

use crate::Size;
use crate::recording::{Moment, Origin, Recording, What};
use crate::rng::Rng;
use std::fmt::{self, Write as _};
use std::str::FromStr;
use std::time::Duration;

/// We do not make more than this at once.
pub const MOST_BYTES: usize = 1 << 30;

/// What a recording looks like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// One line that is drawn again ten times a second, with a letter that turns.
    Spinner,
    /// The whole screen drawn again each time, although little changes.
    Redraw,
    /// Changes of code, in colour.
    Diff,
    /// A build that writes one line after another, as fast as it can.
    Log,
    /// Letters of two cells, accents and pictures.
    Wide,
    /// A bit of everything, as in a session: text that arrives, a spinner below, tools, changes and logs.
    Session,
}

impl Kind {
    /// All of them.
    pub const ALL: [Self; 6] = [Self::Spinner, Self::Redraw, Self::Diff, Self::Log, Self::Wide, Self::Session];

    /// Its name.
    pub fn name(self) -> &'static str {
        match self {
            Self::Spinner => "spinner",
            Self::Redraw => "redraw",
            Self::Diff => "diff",
            Self::Log => "log",
            Self::Wide => "wide",
            Self::Session => "session",
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.pad(self.name())
    }
}

impl FromStr for Kind {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let names = || Self::ALL.map(Self::name).join(", ");
        Self::ALL.into_iter().find(|kind| kind.name() == text).ok_or_else(|| format!("it can be {}", names()))
    }
}

/// How long a recording is: it ends when it has one of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Length {
    /// So many bytes, up to [`MOST_BYTES`].
    pub bytes: usize,
    /// So much time.
    pub time: Duration,
}

impl Length {
    /// So many bytes, whatever the time.
    pub fn bytes(bytes: usize) -> Self {
        Self { bytes, time: Duration::MAX }
    }

    /// So much time, whatever the bytes.
    pub fn time(time: Duration) -> Self {
        Self { bytes: MOST_BYTES, time }
    }
}

/// Makes one. The same seed, kind, size and length are always the same recording.
pub fn recording(kind: Kind, seed: u64, size: Size, length: Length) -> Recording {
    let length = Length { bytes: length.bytes.min(MOST_BYTES), ..length };
    let mut writer = Writer {
        rng: Rng::new(seed),
        size,
        length,
        now: Duration::ZERO,
        bytes: 0,
        moments: Vec::new(),
        below: 0,
        started: Duration::ZERO,
        turn: 0,
    };
    match kind {
        Kind::Spinner => writer.spinner(),
        Kind::Redraw => writer.redraw(),
        Kind::Diff => writer.repeat(|writer| {
            let diff = writer.diff();
            writer.write(diff, 40);
        }),
        Kind::Log => writer.repeat(|writer| {
            let lines = writer.log(20);
            writer.write(lines, 2);
        }),
        Kind::Wide => writer.repeat(|writer| {
            let line = writer.wide_line();
            writer.write(line, 20);
        }),
        Kind::Session => writer.session(),
    }
    writer.write("\x1b[m\x1b[?25h\r\n".into(), 1);
    let origin = Some(Origin::Invented { seed, kind: kind.name().to_owned() });
    Recording { size, origin, moments: writer.moments }
}

const TURNS: [char; 6] = ['·', '✢', '✳', '✶', '✻', '✽'];
const DOING: [&str; 6] = ["Thinking", "Reading", "Compiling", "Searching", "Writing", "Checking"];
const NAMES: [&str; 16] = [
    "parser", "buffer", "index", "token", "window", "cache", "graph", "reader", "queue", "clock", "shard", "matrix",
    "socket", "ledger", "cursor", "planet",
];
const WORDS: [&str; 24] = [
    "the", "a", "is", "now", "each", "value", "before", "returns", "and", "with", "when", "of", "moves", "keeps",
    "test", "only", "after", "every", "line", "that", "because", "empty", "first", "result",
];
const WIDE: [&str; 10] = ["終端", "速度", "測試", "字幕", "완료", "빌드", "🚀", "✅", "e\u{301}clair", "ｆｕｌｌ"];

struct Writer {
    rng: Rng,
    size: Size,
    length: Length,
    now: Duration,
    bytes: usize,
    moments: Vec<Moment>,
    /// How many lines are drawn below the text and are drawn again each time.
    below: usize,
    started: Duration,
    turn: usize,
}

impl Writer {
    fn is_over(&self) -> bool {
        self.bytes >= self.length.bytes || self.now >= self.length.time
    }

    /// Writes this, and then some time goes by: about so many milliseconds.
    fn write(&mut self, text: String, millis: usize) {
        self.bytes += text.len();
        self.moments.push(Moment { at: self.now, what: What::Output(text) });
        self.now += Duration::from_micros(self.rng.between(millis * 500, millis * 1500) as u64);
    }

    fn repeat(&mut self, mut one: impl FnMut(&mut Self)) {
        while !self.is_over() {
            one(self);
        }
    }

    fn cols(&self) -> usize {
        self.size.cols.into()
    }

    fn name(&mut self) -> &'static str {
        self.rng.pick::<&str>(&NAMES)
    }

    fn file(&mut self) -> String {
        format!("src/{}/{}.rs", self.name(), self.name())
    }

    fn sentence(&mut self, words: usize) -> String {
        let all: Vec<&str> =
            (0..words).map(|_| if self.rng.chance(15) { self.name() } else { self.rng.pick::<&str>(&WORDS) }).collect();
        all.join(" ")
    }

    fn code(&mut self) -> String {
        let (one, two) = (self.name(), self.name());
        let number = self.rng.below(1000);
        match self.rng.below(5) {
            0 => format!("let {one} = {two}.next({number});"),
            1 => format!("if {one}.len() > {number} {{"),
            2 => format!("return Err(Error::{two}({number}));"),
            3 => format!("fn {one}_{two}(&self) -> Option<u32> {{"),
            _ => "}".to_owned(),
        }
    }

    /// Cuts it so that it fits in a line, and ends it.
    fn line(&self, text: &str) -> String {
        text.chars().take(self.cols().saturating_sub(1)).collect()
    }

    fn spinner_line(&mut self) -> String {
        self.turn += 1;
        let letter = TURNS[self.turn % TURNS.len()];
        let doing = DOING[(self.now.as_secs() / 7) as usize % DOING.len()];
        let seconds = (self.now.saturating_sub(self.started)).as_secs();
        // One letter is lighter each time, as if something went over the word.
        let light = self.turn % (doing.len() + 4);
        let mut word = String::new();
        for (at, letter) in doing.chars().enumerate() {
            let color = if at == light { "255;190;150" } else { "215;119;87" };
            let _ = write!(word, "\x1b[38;2;{color}m{letter}");
        }
        if self.cols() < 60 {
            return format!("\x1b[38;2;215;119;87m{letter}\x1b[39m");
        }
        let tokens = self.turn * 13;
        format!(
            "\x1b[38;2;215;119;87m{letter} {word}…\x1b[39m\x1b[2m ({seconds}s · ↓ {tokens} tokens · esc to stop)\x1b[22m"
        )
    }

    fn spinner(&mut self) {
        self.write("\x1b[?25l".into(), 1);
        self.repeat(|writer| {
            let line = writer.spinner_line();
            writer.write(format!("\r\x1b[2K{line}"), 100);
        });
    }

    /// Draws every line, as a program that does not know what changed.
    fn redraw(&mut self) {
        let rows = usize::from(self.size.rows);
        let mut lines: Vec<String> = (0..rows).map(|_| String::new()).collect();
        for line in &mut lines {
            let words = self.rng.between(3, 14);
            *line = self.sentence(words);
        }
        self.write("\x1b[?1049h\x1b[?25l".into(), 1);
        self.repeat(|writer| {
            let changed = writer.rng.below(rows);
            lines[changed] = writer.sentence(8);
            let mut text = String::from("\x1b[H");
            for (at, line) in lines.iter().enumerate() {
                let line = writer.line(line);
                let mark = if at == changed { "\x1b[7m" } else { "" };
                let end = if at + 1 == rows { "" } else { "\r\n" };
                let _ = write!(text, "{mark}{line}\x1b[m\x1b[K{end}");
            }
            writer.write(text, 33);
        });
        self.write("\x1b[?25h\x1b[?1049l".into(), 1);
    }

    fn diff(&mut self) -> String {
        let file = self.file();
        let mut number = self.rng.between(1, 900);
        let mut text = format!("\x1b[1m● Update\x1b[22m({})\r\n", self.line(&file));
        for _ in 0..self.rng.between(3, 24) {
            number += 1;
            let code = self.code();
            let (sign, color) = match self.rng.below(4) {
                0 => ('-', "\x1b[48;2;74;34;29m"),
                1 => ('+', "\x1b[48;2;34;74;40m"),
                _ => (' ', ""),
            };
            // The colour goes to the end of the line, so the line is filled with spaces.
            let line = self.line(&format!("{number:>5} {sign} {code}"));
            let fill = if color.is_empty() { 0 } else { self.cols().saturating_sub(line.chars().count() + 1) };
            let colored =
                line.replacen("let ", "\x1b[38;5;204mlet\x1b[39m ", 1).replacen("fn ", "\x1b[38;5;81mfn\x1b[39m ", 1);
            let _ = write!(text, "{color}{colored}{:fill$}\x1b[49m\r\n", "");
        }
        text
    }

    fn log(&mut self, lines: usize) -> String {
        let mut text = String::new();
        for _ in 0..lines {
            let (name, number) = (self.name(), self.rng.below(100));
            let line = match self.rng.below(10) {
                0 => {
                    let file = self.file();
                    let sentence = self.sentence(7);
                    format!(
                        "\x1b[1;33mwarning\x1b[0m\x1b[1m: {sentence}\x1b[0m\r\n  \x1b[1;34m-->\x1b[0m {file}:{number}:5"
                    )
                }
                1..=5 => format!("\x1b[1;32m   Compiling\x1b[0m {name} v0.{number}.{}", self.rng.below(20)),
                6 | 7 => format!("test {name}::tests::{}_{number} ... \x1b[32mok\x1b[0m", self.name()),
                _ => self.sentence(16),
            };
            text.push_str(&line);
            text.push_str("\r\n");
        }
        text
    }

    fn wide_line(&mut self) -> String {
        let mut text = String::new();
        for _ in 0..self.rng.between(4, 16) {
            text.push_str(self.rng.pick::<&str>(&WIDE));
            if self.rng.chance(40) {
                text.push(' ');
                text.push_str(self.rng.pick::<&str>(&WORDS));
            }
        }
        text + "\r\n"
    }

    /// Takes away what is below, writes this above, and draws it again. It is how the programs that draw in the terminal
    /// without taking the whole of it do.
    fn above(&mut self, text: &str) -> String {
        let mut all = String::from("\x1b[?2026h");
        if self.below > 0 {
            all.push_str("\x1b[2K");
            for _ in 1..self.below {
                all.push_str("\x1b[1A\x1b[2K");
            }
            all.push_str("\x1b[G");
        }
        all.push_str(text);
        let edge = "─".repeat(self.cols().saturating_sub(1));
        let spinner = self.spinner_line();
        let _ = write!(
            all,
            "{spinner}\r\n\r\n\x1b[2m{edge}\x1b[22m\r\n> \x1b[7m \x1b[27m\r\n\x1b[2m{edge}\x1b[22m\r\n{}\x1b[?2026l",
            self.line("  ? for help")
        );
        self.below = 6;
        all
    }

    fn session(&mut self) {
        self.write("\x1b[?25l\x1b[?2004h\x1b]0;session\x07".into(), 5);
        self.repeat(|writer| {
            writer.started = writer.now;
            match writer.rng.below(12) {
                // Text arrives little by little, and the line is drawn again each time.
                0..=3 => {
                    let words = writer.rng.between(20, 60);
                    let sentence = writer.sentence(words);
                    let width = writer.cols().saturating_sub(4).max(1);
                    let mut line = String::new();
                    for word in sentence.split(' ') {
                        if line.len() + word.len() + 1 > width {
                            let whole = writer.above(&format!("  {line}\r\n"));
                            writer.write(whole, 40);
                            line.clear();
                        }
                        line.push_str(word);
                        line.push(' ');
                    }
                    let last = writer.above(&format!("  {line}\r\n\r\n"));
                    writer.write(last, 60);
                }
                // It thinks, and only the spinner moves.
                4..=6 => {
                    for _ in 0..writer.rng.between(5, 40) {
                        let frame = writer.above("");
                        writer.write(frame, 80);
                    }
                }
                7 | 8 => {
                    let file = writer.file();
                    let count = writer.rng.between(5, 900);
                    let tool = format!("\x1b[32m●\x1b[39m \x1b[1mRead\x1b[22m({file})\r\n  ⎿  {count} lines\r\n\r\n");
                    let tool = writer.above(&tool);
                    writer.write(tool, 300);
                }
                9 => {
                    let diff = writer.diff();
                    let diff = writer.above(&(diff + "\r\n"));
                    writer.write(diff, 400);
                }
                10 => {
                    let lines = writer.rng.between(20, 200);
                    let log = writer.log(lines);
                    let log = writer.above(&log);
                    writer.write(log, 100);
                }
                _ => {
                    let line = writer.wide_line();
                    let line = writer.above(&line);
                    writer.write(line, 100);
                }
            }
        });
        self.write("\x1b[?2004l".into(), 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::Screen;

    #[test]
    fn the_same_seed_is_the_same_recording_and_another_one_is_not() {
        for kind in Kind::ALL {
            let length = Length::bytes(50_000);
            let one = recording(kind, 1, Size::USUAL, length);
            assert_eq!(one, recording(kind, 1, Size::USUAL, length));
            assert_eq!(kind.name().parse(), Ok(kind));
            let bytes = one.text().len();
            assert!((50_000..80_000).contains(&bytes), "{kind}: {bytes}");
            if kind != Kind::Spinner {
                assert_ne!(one.text(), recording(kind, 2, Size::USUAL, length).text());
            }
        }
    }

    #[test]
    fn it_lasts_what_it_should() {
        let one = recording(Kind::Session, 5, Size::USUAL, Length::time(Duration::from_secs(60)));
        assert!((60..70).contains(&one.length().as_secs()), "{:?}", one.length());
        assert!(one.moments.windows(2).all(|two| two[0].at <= two[1].at));
    }

    #[test]
    fn what_is_drawn_again_takes_the_place_of_what_was_there() {
        let one = recording(Kind::Session, 9, Size::USUAL, Length::time(Duration::from_secs(30)));
        let mut screen = Screen::new(Size::USUAL);
        for (_, text) in one.output() {
            screen.feed(text.as_bytes());
            let helps = screen.text().matches("? for help").count();
            assert!(helps <= 1, "{}", screen.text());
        }
        assert!(screen.text().contains("? for help"));
        assert!(screen.dropped().is_empty(), "{:?}", screen.dropped());
    }

    #[test]
    fn any_size_is_good() {
        for size in [Size::new(1, 1), Size::new(2, 9), Size::new(400, 100)] {
            for kind in Kind::ALL {
                let one = recording(kind, 3, size, Length::bytes(20_000));
                Screen::new(size).feed(one.text().as_bytes());
            }
        }
    }
}
