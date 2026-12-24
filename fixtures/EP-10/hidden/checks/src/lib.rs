//! What it takes to look at one format, from outside: the command is all that the checks know.

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

/// Rows of values, the names first.
pub type Rows<'a> = &'a [&'a [&'a str]];

/// The example of the pages.
pub const EXAMPLE: Rows = &[&["name", "qty", "note"], &["pear", "3", "ripe, soft"], &["fig", "", "say \"hi\""]];
/// The one of those that say something about equal values.
pub const REPEATED: Rows =
    &[&["name", "qty", "note"], &["pear", "3", "ripe, soft"], &["fig", "", "say \"hi\""], &["fig", "", "ripe"]];
/// Values that are hard to write.
pub const HARD: Rows = &[
    &["a", "b-2"],
    &[" edge ", "two\nlines"],
    &["a\\b\tc", "x|y, \"z\"; 'q' & <i>"],
    &["", "=é日🙂#"],
    &["null", "007"],
];
pub const NO_ROWS: Rows = &[&["a", "b-2"]];

pub struct Job(pub &'static str);

/// Compiles the command once.
fn command() -> &'static str {
    static BUILT: OnceLock<()> = OnceLock::new();
    BUILT.get_or_init(|| {
        let built = Command::new(env!("CARGO"))
            .args(["build", "--release", "--offline", "--quiet", "--manifest-path"])
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/../Cargo.toml"))
            .arg("--target-dir")
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/built"))
            .output()
            .unwrap();
        assert!(built.status.success(), "it does not compile: {}", String::from_utf8_lossy(&built.stderr));
    });
    concat!(env!("CARGO_MANIFEST_DIR"), "/built/release/reshape")
}

/// What it prints, or why it does not. Whatever ends in another way than with 0 or 1 is a mistake.
#[track_caller]
fn convert(from: &str, to: &str, text: &str) -> Result<String, String> {
    let mut child = Command::new(command())
        .args([from, to])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // A command that has already said no does not read the rest.
    let _ = child.stdin.take().unwrap().write_all(text.as_bytes());
    let said = child.wait_with_output().unwrap();
    let why = String::from_utf8_lossy(&said.stderr).into_owned();
    match said.status.code() {
        Some(0) => Ok(String::from_utf8(said.stdout).unwrap()),
        Some(1) => {
            assert!(said.stdout.is_empty() && !why.is_empty(), "from {from} to {to} it fails and prints: {text:?}");
            Err(why)
        }
        code => panic!("from {from} to {to} it ends with {code:?}: {why}\n{text:?}"),
    }
}

fn as_pipe(rows: Rows) -> String {
    let value =
        |value: &&str| value.replace('\\', "\\\\").replace('|', "\\|").replace('\n', "\\n").replace('\t', "\\t");
    rows.iter().map(|row| row.iter().map(value).collect::<Vec<_>>().join("|") + "\n").collect()
}

impl Job {
    /// What the page has as its example.
    #[track_caller]
    pub fn example(&self, rows: Rows) {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples").join(format!("{}.txt", self.0));
        self.writes(rows, &std::fs::read_to_string(file).unwrap());
    }

    /// It writes exactly this, and can read it, also without its last newline.
    #[track_caller]
    pub fn writes(&self, rows: Rows, text: &str) {
        let said =
            convert("pipe", self.0, &as_pipe(rows)).unwrap_or_else(|why| panic!("{} cannot write: {why}", self.0));
        assert!(said == text, "{} writes\n{said}\nand not\n{text}", self.0);
        self.reads(text, rows);
        // If the last line is empty, its newline is all that says that it is there.
        if !text.ends_with("\n\n") {
            self.reads(text.strip_suffix('\n').unwrap_or(text), rows);
        }
    }

    #[track_caller]
    pub fn reads(&self, text: &str, rows: Rows) {
        let said =
            convert(self.0, "pipe", text).unwrap_or_else(|why| panic!("{} does not read {text:?}: {why}", self.0));
        let expected = as_pipe(rows);
        assert!(said == expected, "{} reads {text:?} as\n{said}\nand not\n{expected}", self.0);
    }

    #[track_caller]
    pub fn refuses(&self, texts: &[&str]) {
        // Who refuses everything has refused nothing.
        for text in texts.iter().chain(&[""]) {
            let said = convert(self.0, "pipe", text);
            assert!(said.is_err(), "{} takes {text:?} for\n{}", self.0, said.unwrap_or_default());
        }
    }

    /// There is no place for these.
    #[track_caller]
    pub fn cannot_write(&self, tables: &[Rows]) {
        for rows in tables {
            let said = convert("pipe", self.0, &as_pipe(rows));
            assert!(said.is_err(), "{} writes {rows:?} as\n{}", self.0, said.unwrap_or_default());
        }
    }

    /// Those that lose their columns without rows.
    #[track_caller]
    pub fn is_by_name(&self) {
        self.cannot_write(&[NO_ROWS]);
    }

    /// Those that have no place for tabs, newlines, and spaces at the ends.
    #[track_caller]
    pub fn is_simple(&self) {
        self.cannot_write(&[
            &[&["a"], &["x\ty"]],
            &[&["a"], &["x\ny"]],
            &[&["a"], &[" x"]],
            &[&["a"], &["x "]],
            &[&["a "], &["x"]],
        ]);
    }

    /// Tables of these pieces come back as they were, and what is broken in the middle never makes it panic.
    #[track_caller]
    pub fn comes_back(&self, pieces: &[&str]) {
        let mut chance = Chance(self.0.bytes().fold(7, |sum, one| sum * 31 + u64::from(one)));
        for _ in 0..25 {
            let columns = 1 + chance.below(4);
            let value = |chance: &mut Chance| {
                let many = chance.below(4);
                (0..many).map(|_| pieces[chance.below(pieces.len())]).collect::<String>()
            };
            let mut rows = vec![(0..columns).map(|at| format!("c{at}")).collect::<Vec<_>>()];
            for _ in 0..1 + chance.below(5) {
                rows.push((0..columns).map(|_| value(&mut chance)).collect());
            }
            let rows: Vec<Vec<&str>> = rows.iter().map(|row| row.iter().map(String::as_str).collect()).collect();
            let rows: Vec<&[&str]> = rows.iter().map(Vec::as_slice).collect();
            let text = convert("pipe", self.0, &as_pipe(&rows));
            let text = text.unwrap_or_else(|why| panic!("{} cannot write {rows:?}: {why}", self.0));
            self.reads(&text, &rows);

            let mut broken: Vec<char> = text.chars().collect();
            let at = chance.below(broken.len());
            match chance.below(3) {
                0 => broken.truncate(at),
                1 => drop(broken.remove(at)),
                _ => broken.insert(at, ['"', '\\', '|', '0', '\n', '&', '%', ':', '日'][chance.below(9)]),
            }
            // It can be a table still. What counts is that it ends well.
            let _ = convert(self.0, "pipe", &broken.into_iter().collect::<String>());
        }
    }
}

/// For the formats that have a place for everything.
pub const ANYTHING: [&str; 26] = [
    "a", "B7", " ", "\n", "\t", "\\", "\"", "'", ",", ";", "|", "=", ":", "&", "<", ">", "%", "#", "[", "]", "{", "e",
    "日", "🙂", "\\n", "--",
];
/// For the others. Those that cannot have one of them leave it out.
pub const INSIDE: [&str; 20] =
    ["a", "B7", "x y", "\\", "\"", "'", ",", ";", "=", ":", "&", "<", "%", "#", "[", "{", "}", "~", "日", "-"];

/// Numbers that look like chance and are the same every time (SplitMix64).
struct Chance(u64);

impl Chance {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mixed = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((mixed ^ (mixed >> 31)) % limit as u64) as usize
    }
}
