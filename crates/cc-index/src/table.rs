//! A file that never changes: keys in order, each with a value, and a check for every part that is read.
//!
//! ```text
//! magic | block | block | … | the first key, place, length and check of every block | footer
//! ```
//!
//! A key is found by reading one block. Nothing that comes from the disk is believed before its check says that it is
//! what was written, so a disk that fails, or a file that was cut, is [`Problem::Damaged`] and never a wrong answer.

use sha2::{Digest, Sha256};
use std::fs::File;
use std::io::{BufWriter, Write};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"ccindex1";
/// Where the index begins, how long it is, how many entries there are, their check, and the magic again.
const FOOTER: usize = 8 + 8 + 8 + 8 + 8;
/// A block is closed when it has this much. One very large value makes one very large block.
const BLOCK: usize = 8 * 1024;
/// Nothing that we write comes near this, so a length above it is damage.
const LARGEST: u64 = 1 << 31;

/// What can go wrong with a table.
#[derive(Debug, thiserror::Error)]
pub enum Problem {
    /// It does not say what was written.
    #[error("{0} is damaged")]
    Damaged(PathBuf),
    /// The system said no.
    #[error("{0}: {1}")]
    Io(PathBuf, std::io::Error),
}

fn check(parts: &[&[u8]]) -> [u8; 8] {
    let digest = parts.iter().fold(Sha256::new(), |all, part| all.chain_update(part)).finalize();
    digest[..8].try_into().expect("a SHA-256 has more than 8 bytes")
}

/// Writes a number in as few bytes as it needs.
pub fn put(out: &mut Vec<u8>, mut number: u64) {
    while number >= 0x80 {
        out.push(number as u8 | 0x80);
        number >>= 7;
    }
    out.push(number as u8);
}

/// Writes bytes with their length in front.
pub fn put_bytes(out: &mut Vec<u8>, bytes: &[u8]) {
    put(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

/// Reads what [`put`] and [`put_bytes`] wrote. Every answer is nothing if the bytes end too soon.
#[derive(Debug, Clone)]
pub struct Cursor<'a>(pub &'a [u8]);

impl<'a> Cursor<'a> {
    /// The next number.
    pub fn number(&mut self) -> Option<u64> {
        let mut number = 0;
        for shift in (0..64).step_by(7) {
            let (&byte, rest) = self.0.split_first()?;
            self.0 = rest;
            number |= u64::from(byte & 0x7f) << shift;
            if byte < 0x80 {
                return Some(number);
            }
        }
        None
    }

    /// The next number, if it fits.
    pub fn small(&mut self) -> Option<u32> {
        u32::try_from(self.number()?).ok()
    }

    /// So many bytes.
    pub fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let (bytes, rest) = self.0.split_at_checked(length)?;
        self.0 = rest;
        Some(bytes)
    }

    /// The next bytes that have their length in front.
    pub fn bytes(&mut self) -> Option<&'a [u8]> {
        let length = usize::try_from(self.number()?).ok()?;
        self.take(length)
    }

    /// The next text.
    pub fn text(&mut self) -> Option<&'a str> {
        std::str::from_utf8(self.bytes()?).ok()
    }

    /// Whether there is no more.
    pub fn done(&self) -> bool {
        self.0.is_empty()
    }
}

/// Writes a table. The keys have to come in order and only once.
pub struct Writer {
    path: PathBuf,
    out: BufWriter<File>,
    at: u64,
    block: Vec<u8>,
    first: Vec<u8>,
    last: Option<Vec<u8>>,
    index: Vec<u8>,
    entries: u64,
}

impl Writer {
    /// Begins a table here. Nobody else sees it until somebody gives the file its name.
    pub fn create(path: &Path) -> std::io::Result<Self> {
        let mut out = BufWriter::new(lab_core::private::private_file(path)?);
        out.write_all(MAGIC)?;
        Ok(Self {
            path: path.to_owned(),
            out,
            at: MAGIC.len() as u64,
            block: Vec::new(),
            first: Vec::new(),
            last: None,
            index: Vec::new(),
            entries: 0,
        })
    }

    /// Adds one.
    pub fn add(&mut self, key: &[u8], value: &[u8]) -> std::io::Result<()> {
        if self.last.as_deref().is_some_and(|last| last >= key) {
            return Err(std::io::Error::other(format!("{}: keys out of order", self.path.display())));
        }
        if self.block.is_empty() {
            self.first = key.to_vec();
        }
        put_bytes(&mut self.block, key);
        put_bytes(&mut self.block, value);
        self.last = Some(key.to_vec());
        self.entries += 1;
        if self.block.len() >= BLOCK { self.close() } else { Ok(()) }
    }

    fn close(&mut self) -> std::io::Result<()> {
        if self.block.is_empty() {
            return Ok(());
        }
        self.out.write_all(&self.block)?;
        put_bytes(&mut self.index, &self.first);
        put(&mut self.index, self.at);
        put(&mut self.index, self.block.len() as u64);
        self.index.extend(check(&[&self.block]));
        self.at += self.block.len() as u64;
        self.block.clear();
        Ok(())
    }

    /// Ends it, and says how large it is.
    pub fn finish(mut self) -> std::io::Result<u64> {
        self.close()?;
        let mut footer = Vec::with_capacity(FOOTER);
        for number in [self.at, self.index.len() as u64, self.entries] {
            footer.extend(number.to_le_bytes());
        }
        footer.extend(check(&[&self.index, &footer]));
        footer.extend(MAGIC);
        self.out.write_all(&self.index)?;
        self.out.write_all(&footer)?;
        self.out.flush()?;
        Ok(self.at + self.index.len() as u64 + FOOTER as u64)
    }
}

#[derive(Debug)]
struct Block {
    first: Vec<u8>,
    at: u64,
    length: usize,
    check: [u8; 8],
}

/// A table that is open. It goes on working if somebody deletes the file.
#[derive(Debug)]
pub struct Table {
    path: PathBuf,
    file: File,
    blocks: Vec<Block>,
    /// How many entries it has.
    pub entries: u64,
    /// How large the file is.
    pub bytes: u64,
}

impl Table {
    /// Opens one, and reads where each block is.
    pub fn open(path: &Path) -> Result<Self, Problem> {
        let io = |problem| Problem::Io(path.to_owned(), problem);
        let file = File::open(path).map_err(io)?;
        let bytes = file.metadata().map_err(io)?.len();
        let damaged = || Problem::Damaged(path.to_owned());
        let before_footer = bytes.checked_sub(FOOTER as u64).ok_or_else(damaged)?;
        let footer = read(&file, before_footer, FOOTER).map_err(io)?;
        let number =
            |at: usize| u64::from_le_bytes(footer[at..at + 8].try_into().expect("8 bytes of a footer that has 40"));
        let (at, length, entries) = (number(0), number(8), number(16));
        if &footer[32..] != MAGIC || length > LARGEST || at.checked_add(length) != Some(before_footer) {
            return Err(damaged());
        }
        let index = read(&file, at, length as usize).map_err(io)?;
        if check(&[&index, &footer[..24]]) != footer[24..32] {
            return Err(damaged());
        }
        let mut blocks = Vec::new();
        let mut cursor = Cursor(&index);
        while !cursor.done() {
            let block = (|| {
                Some(Block {
                    first: cursor.bytes()?.to_vec(),
                    at: cursor.number()?,
                    length: usize::try_from(cursor.number().filter(|length| *length <= LARGEST)?).ok()?,
                    check: cursor.take(8)?.try_into().ok()?,
                })
            })();
            blocks.push(block.ok_or_else(damaged)?);
        }
        Ok(Self { path: path.to_owned(), file, blocks, entries, bytes })
    }

    /// Where it is, or was.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// That what it says makes no sense, although the checks are right.
    pub fn damaged(&self) -> Problem {
        Problem::Damaged(self.path.clone())
    }

    fn block(&self, block: &Block) -> Result<Vec<u8>, Problem> {
        let bytes = read(&self.file, block.at, block.length).map_err(|problem| match problem.kind() {
            // The file is shorter than it says.
            std::io::ErrorKind::UnexpectedEof => self.damaged(),
            _ => Problem::Io(self.path.clone(), problem),
        })?;
        if check(&[&bytes]) == block.check { Ok(bytes) } else { Err(self.damaged()) }
    }

    /// The value of this key.
    pub fn get(&self, key: &[u8]) -> Result<Option<Vec<u8>>, Problem> {
        let after = self.blocks.partition_point(|block| block.first.as_slice() <= key);
        let Some(block) = after.checked_sub(1).map(|at| &self.blocks[at]) else { return Ok(None) };
        let bytes = self.block(block)?;
        let mut cursor = Cursor(&bytes);
        while !cursor.done() {
            let (found, value) = cursor.bytes().zip(cursor.bytes()).ok_or_else(|| self.damaged())?;
            if found == key {
                return Ok(Some(value.to_vec()));
            }
        }
        Ok(None)
    }

    /// Goes through all the entries whose key begins like this, in order, until `each` says to stop.
    pub fn scan(
        &self,
        prefix: &[u8],
        mut each: impl FnMut(&[u8], &[u8]) -> Result<bool, Problem>,
    ) -> Result<(), Problem> {
        let from = self.blocks.partition_point(|block| block.first.as_slice() <= prefix).saturating_sub(1);
        for block in &self.blocks[from..] {
            if block.first.as_slice() > prefix && !block.first.starts_with(prefix) {
                break;
            }
            let bytes = self.block(block)?;
            let mut cursor = Cursor(&bytes);
            while !cursor.done() {
                let (key, value) = cursor.bytes().zip(cursor.bytes()).ok_or_else(|| self.damaged())?;
                if key.starts_with(prefix) && !each(key, value)? {
                    return Ok(());
                }
            }
        }
        Ok(())
    }

    /// All the entries, one after another.
    pub fn entries(&self) -> Entries<'_> {
        Entries { table: self, next: 0, block: Vec::new(), at: 0 }
    }
}

/// All the entries of a table in order, one block in memory at a time.
pub struct Entries<'a> {
    table: &'a Table,
    next: usize,
    block: Vec<u8>,
    at: usize,
}

impl Iterator for Entries<'_> {
    type Item = Result<(Vec<u8>, Vec<u8>), Problem>;

    fn next(&mut self) -> Option<Self::Item> {
        while self.at >= self.block.len() {
            let block = self.table.blocks.get(self.next)?;
            self.next += 1;
            self.at = 0;
            match self.table.block(block) {
                Ok(bytes) => self.block = bytes,
                Err(problem) => {
                    self.next = self.table.blocks.len();
                    self.block.clear();
                    return Some(Err(problem));
                }
            }
        }
        let mut cursor = Cursor(&self.block[self.at..]);
        let entry = cursor.bytes().zip(cursor.bytes()).map(|(key, value)| (key.to_vec(), value.to_vec()));
        self.at = self.block.len() - cursor.0.len();
        if entry.is_none() {
            self.at = self.block.len();
        }
        Some(entry.ok_or_else(|| self.table.damaged()))
    }
}

fn read(file: &File, at: u64, length: usize) -> std::io::Result<Vec<u8>> {
    // Not more memory than there is file, whatever a damaged length says.
    let there = file.metadata()?.len().saturating_sub(at);
    if length as u64 > there {
        return Err(std::io::ErrorKind::UnexpectedEof.into());
    }
    let mut bytes = vec![0; length];
    file.read_exact_at(&mut bytes, at)?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::collections::BTreeMap;

    fn write(path: &Path, entries: &BTreeMap<Vec<u8>, Vec<u8>>) -> u64 {
        let mut writer = Writer::create(path).unwrap();
        for (key, value) in entries {
            writer.add(key, value).unwrap();
        }
        writer.finish().unwrap()
    }

    fn many() -> BTreeMap<Vec<u8>, Vec<u8>> {
        (0..3000u32).map(|n| (format!("k{n:05}").into_bytes(), vec![n as u8; (n % 40) as usize])).collect()
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(64))]

        #[test]
        fn it_says_what_was_written(
            entries in prop::collection::btree_map(prop::collection::vec(0u8..4, 0..6), prop::collection::vec(any::<u8>(), 0..3000), 0..60),
            asked in prop::collection::vec(0u8..4, 0..6),
        ) {
            let folder = tempfile::tempdir().unwrap();
            let path = folder.path().join("t");
            let size = write(&path, &entries);
            let table = Table::open(&path).unwrap();
            prop_assert_eq!(size, std::fs::metadata(&path).unwrap().len());
            prop_assert_eq!(table.entries, entries.len() as u64);
            prop_assert_eq!(table.get(&asked).unwrap(), entries.get(&asked).cloned());
            let all: BTreeMap<_, _> = table.entries().map(Result::unwrap).collect();
            prop_assert_eq!(&all, &entries);
            let mut some = BTreeMap::new();
            table.scan(&asked, |key, value| { some.insert(key.to_vec(), value.to_vec()); Ok(true) }).unwrap();
            let expected: BTreeMap<_, _> = entries.into_iter().filter(|(key, _)| key.starts_with(&asked)).collect();
            prop_assert_eq!(some, expected);
        }

        #[test]
        fn a_number_comes_back(number: u64) {
            let mut out = Vec::new();
            put(&mut out, number);
            let mut cursor = Cursor(&out);
            prop_assert_eq!(cursor.number(), Some(number));
            prop_assert!(cursor.done());
        }

        #[test]
        fn no_change_goes_unseen(at: prop::sample::Index, bit in 0u8..8) {
            let folder = tempfile::tempdir().unwrap();
            let path = folder.path().join("t");
            let entries = many();
            write(&path, &entries);
            let mut bytes = std::fs::read(&path).unwrap();
            let at = at.index(bytes.len());
            bytes[at] ^= 1 << bit;
            std::fs::write(&path, bytes).unwrap();
            let read: Result<BTreeMap<_, _>, Problem> =
                Table::open(&path).and_then(|table| table.entries().collect());
            match read {
                Err(Problem::Damaged(_)) => {}
                // The magic at the beginning is for people who look at the file, and nobody reads it.
                Ok(all) => prop_assert!(at < MAGIC.len() && all == entries, "byte {} changed", at),
                Err(other) => prop_assert!(false, "{}", other),
            }
        }

        #[test]
        fn a_file_that_was_cut_is_damaged(at: prop::sample::Index) {
            let folder = tempfile::tempdir().unwrap();
            let path = folder.path().join("t");
            write(&path, &many());
            let bytes = std::fs::read(&path).unwrap();
            std::fs::write(&path, &bytes[..at.index(bytes.len())]).unwrap();
            prop_assert!(matches!(Table::open(&path), Err(Problem::Damaged(_))));
        }
    }

    #[test]
    fn keys_come_in_order() {
        let folder = tempfile::tempdir().unwrap();
        let mut writer = Writer::create(&folder.path().join("t")).unwrap();
        writer.add(b"b", b"").unwrap();
        assert!(writer.add(b"a", b"").is_err());
        assert!(writer.add(b"b", b"").is_err());
    }
}
