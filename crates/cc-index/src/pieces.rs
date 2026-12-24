//! What the index knows about files, by their content and not by their place.
//!
//! A piece is all that there is to know about one content in one language: which groups of three bytes it has, and where
//! each name is. Pieces live in packs, which are [tables](crate::table) that never change:
//!
//! | Key | Value |
//! |---|---|
//! | `b` + [`PieceId`] | the number of the piece in this pack |
//! | `d` + name | the definitions of that name |
//! | `r` + name | the uses of that name |
//! | `t` + three bytes | the numbers of the pieces that have them |

use crate::symbols::{self, Kind, Language, Names, Occurrence};
use crate::table::{Cursor, Problem, Table, Writer, put, put_bytes};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// The SHA-256 of a content, and the language that it is read in.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PieceId([u8; 33]);

impl PieceId {
    /// Of this content.
    pub fn of(content: &[u8], language: Option<Language>) -> Self {
        let mut id = [0; 33];
        id[..32].copy_from_slice(&Sha256::digest(content));
        id[32] = language.map_or(0, |language| language as u8 + 1);
        Self(id)
    }

    /// From what [`PieceId::bytes`] gave.
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        Some(Self(bytes.try_into().ok()?))
    }

    /// As bytes.
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }

    /// The language that it is read in.
    pub fn language(&self) -> Option<Language> {
        Language::ALL.get(usize::from(self.0[32]).checked_sub(1)?).copied()
    }
}

impl std::fmt::Debug for PieceId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&lab_core::private::hex(&self.0))
    }
}

/// Three bytes in a row.
pub type Trigram = [u8; 3];

/// Everything that there is to know about one content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    /// Of which content.
    pub id: PieceId,
    /// Its groups of three bytes, in order and each one once. Those with the end of a line in them are not here,
    /// because what we look for is always inside of a line.
    pub trigrams: Vec<Trigram>,
    /// Its names. None if we do not know the language or if it is too large.
    pub names: Names,
}

/// Makes pieces. Each thread has its own, because it needs 2 MiB to write down what it has already seen.
pub struct Maker {
    seen: Vec<u64>,
}

impl Default for Maker {
    fn default() -> Self {
        Self { seen: vec![0; (1 << 24) / 64] }
    }
}

impl Maker {
    /// The piece of this content.
    pub fn make(&mut self, id: PieceId, content: &[u8]) -> Piece {
        let names = id.language().and_then(|language| symbols::names(language, content)).unwrap_or_default();
        Piece { id, trigrams: self.trigrams(content), names }
    }

    fn trigrams(&mut self, content: &[u8]) -> Vec<Trigram> {
        let mut found: Vec<Trigram> = Vec::new();
        for three in content.windows(3) {
            let three = [three[0], three[1], three[2]];
            if three.contains(&b'\n') {
                continue;
            }
            let (word, bit) = place(three);
            if self.seen[word] & bit == 0 {
                self.seen[word] |= bit;
                found.push(three);
            }
        }
        for three in &found {
            self.seen[place(*three).0] = 0;
        }
        found.sort_unstable();
        found
    }
}

fn place(three: Trigram) -> (usize, u64) {
    let number = usize::from(three[0]) << 16 | usize::from(three[1]) << 8 | usize::from(three[2]);
    (number / 64, 1 << (number % 64))
}

/// Writes these pieces as a pack in this file. How large it is comes back.
pub fn write(path: &Path, mut pieces: Vec<Piece>) -> std::io::Result<u64> {
    pieces.sort_unstable_by_key(|piece| piece.id);
    pieces.dedup_by_key(|piece| piece.id);
    let mut writer = Writer::create(path)?;
    let mut value = Vec::new();
    for (number, piece) in pieces.iter().enumerate() {
        value.clear();
        put(&mut value, number as u64);
        writer.add(&key(b'b', piece.id.bytes()), &value)?;
    }
    for (letter, definitions) in [(b'd', true), (b'r', false)] {
        let mut names: BTreeMap<&str, Vec<u8>> = BTreeMap::new();
        for (number, piece) in pieces.iter().enumerate() {
            for (name, all) in &piece.names {
                let some: Vec<_> = all.iter().filter(|one| one.definition == definitions).collect();
                if !some.is_empty() {
                    put_group(names.entry(name).or_default(), number as u32, &some);
                }
            }
        }
        for (name, value) in names {
            writer.add(&key(letter, name.as_bytes()), &value)?;
        }
    }
    let mut trigrams: BTreeMap<Trigram, Numbers> = BTreeMap::new();
    for (number, piece) in pieces.iter().enumerate() {
        for three in &piece.trigrams {
            trigrams.entry(*three).or_default().add(number as u32);
        }
    }
    for (three, numbers) in trigrams {
        writer.add(&key(b't', &three), &numbers.bytes)?;
    }
    writer.finish()
}

fn key(letter: u8, rest: &[u8]) -> Vec<u8> {
    let mut key = Vec::with_capacity(rest.len() + 1);
    key.push(letter);
    key.extend_from_slice(rest);
    key
}

/// Numbers that go up, each written as how much it goes up.
#[derive(Default)]
struct Numbers {
    bytes: Vec<u8>,
    next: u32,
}

impl Numbers {
    fn add(&mut self, number: u32) {
        put(&mut self.bytes, u64::from(number - self.next));
        self.next = number + 1;
    }
}

fn numbers(bytes: &[u8], limit: u32) -> Option<Vec<u32>> {
    let mut cursor = Cursor(bytes);
    let mut next = 0u32;
    let mut all = Vec::new();
    while !cursor.done() {
        let number = next.checked_add(cursor.small()?).filter(|number| *number < limit)?;
        all.push(number);
        next = number + 1;
    }
    Some(all)
}

/// The times that a name is in one piece: its number, how many there are, and each of them.
fn put_group(out: &mut Vec<u8>, number: u32, all: &[&Occurrence]) {
    put(out, u64::from(number));
    put(out, all.len() as u64);
    let mut line = 0;
    for one in all {
        put(out, u64::from(one.line - line));
        line = one.line;
        put(out, u64::from(one.column));
        put(out, u64::from(one.end_line - one.line));
        put(out, one.kind as u64);
        put_bytes(out, one.inside.as_bytes());
    }
}

/// The times that a name is in each piece.
type Groups = Vec<(u32, Vec<Occurrence>)>;

fn groups(bytes: &[u8], definition: bool, limit: u32) -> Option<Groups> {
    let mut cursor = Cursor(bytes);
    let mut groups = Vec::new();
    while !cursor.done() {
        let number = cursor.small().filter(|number| *number < limit)?;
        let mut all = Vec::new();
        let mut line = 0u32;
        for _ in 0..cursor.number()? {
            line = line.checked_add(cursor.small()?)?;
            let column = cursor.small()?;
            let end_line = line.checked_add(cursor.small()?)?;
            let kind = Kind::from_number(cursor.number()?)?;
            all.push(Occurrence { line, column, end_line, definition, kind, inside: cursor.text()?.to_owned() });
        }
        groups.push((number, all));
    }
    Some(groups)
}

/// A pack that is open.
#[derive(Debug)]
pub struct Pack {
    table: Table,
    numbers: HashMap<PieceId, u32>,
}

impl Pack {
    /// Opens the pack in this file.
    pub fn open(path: &Path) -> Result<Self, Problem> {
        let table = Table::open(path)?;
        let mut numbers = HashMap::new();
        table.scan(b"b", |key, value| {
            let id = PieceId::from_bytes(&key[1..]);
            let number = Cursor(value).small().filter(|number| *number as usize == numbers.len());
            let (id, number) = id.zip(number).ok_or_else(|| table.damaged())?;
            numbers.insert(id, number);
            Ok(true)
        })?;
        Ok(Self { table, numbers })
    }

    /// The number of a piece here.
    pub fn number(&self, id: &PieceId) -> Option<u32> {
        self.numbers.get(id).copied()
    }

    /// The pieces that it has, in no order.
    pub fn ids(&self) -> impl Iterator<Item = &PieceId> {
        self.numbers.keys()
    }

    /// How many pieces it has.
    pub fn len(&self) -> usize {
        self.numbers.len()
    }

    /// Whether it has none.
    pub fn is_empty(&self) -> bool {
        self.numbers.is_empty()
    }

    /// How large the file is.
    pub fn bytes(&self) -> u64 {
        self.table.bytes
    }

    /// Where it is.
    pub fn path(&self) -> &Path {
        self.table.path()
    }

    /// The pieces that have these three bytes, in order.
    pub fn with(&self, three: Trigram) -> Result<Vec<u32>, Problem> {
        let Some(value) = self.table.get(&key(b't', &three))? else { return Ok(Vec::new()) };
        numbers(&value, self.len() as u32).ok_or_else(|| self.table.damaged())
    }

    /// Every definition of a name, or every use.
    pub fn named(&self, name: &str, definitions: bool) -> Result<Groups, Problem> {
        let letter = if definitions { b'd' } else { b'r' };
        let Some(value) = self.table.get(&key(letter, name.as_bytes()))? else { return Ok(Vec::new()) };
        groups(&value, definitions, self.len() as u32).ok_or_else(|| self.table.damaged())
    }

    /// Goes through the names that are defined here and begin like this, until `each` says to stop.
    pub fn defined(
        &self,
        prefix: &str,
        mut each: impl FnMut(&str, &dyn Fn() -> Result<Groups, Problem>) -> Result<bool, Problem>,
    ) -> Result<(), Problem> {
        self.table.scan(&key(b'd', prefix.as_bytes()), |key, value| {
            let name = std::str::from_utf8(&key[1..]).map_err(|_| self.table.damaged())?;
            each(name, &|| groups(value, true, self.len() as u32).ok_or_else(|| self.table.damaged()))
        })
    }

    /// The whole piece with this number, put together again. It reads the whole pack: it is for checking.
    pub fn all(&self) -> Result<HashMap<PieceId, Piece>, Problem> {
        let mut ids = vec![None; self.len()];
        for (id, number) in &self.numbers {
            ids[*number as usize] = Some(*id);
        }
        let ids: Option<Vec<PieceId>> = ids.into_iter().collect();
        let ids = ids.ok_or_else(|| self.table.damaged())?;
        let mut pieces: Vec<Piece> =
            ids.into_iter().map(|id| Piece { id, trigrams: Vec::new(), names: Names::new() }).collect();
        let limit = self.len() as u32;
        for entry in self.table.entries() {
            let (key, value) = entry?;
            let damaged = || self.table.damaged();
            let (letter, rest) = key.split_first().ok_or_else(damaged)?;
            match letter {
                b't' => {
                    let three = rest.try_into().map_err(|_| damaged())?;
                    for number in numbers(&value, limit).ok_or_else(damaged)? {
                        pieces[number as usize].trigrams.push(three);
                    }
                }
                b'd' | b'r' => {
                    let name = std::str::from_utf8(rest).map_err(|_| damaged())?;
                    for (number, some) in groups(&value, *letter == b'd', limit).ok_or_else(damaged)? {
                        let all = pieces[number as usize].names.entry(name.to_owned()).or_default();
                        all.extend(some);
                        all.sort_by_key(|one| (one.line, one.column));
                    }
                }
                _ => {}
            }
        }
        Ok(pieces.into_iter().map(|piece| (piece.id, piece)).collect())
    }
}

/// Puts packs together in one, with the pieces that `keep` wants and each of them once. It says how many there are and
/// how large the pack is. Only one block of each pack is in memory at a time.
pub fn merge(packs: &[&Pack], path: &Path, keep: impl Fn(&PieceId) -> bool) -> Result<(usize, u64), Problem> {
    let io = |problem| Problem::Io(PathBuf::from(path), problem);
    let mut ids: BTreeMap<PieceId, (usize, u32)> = BTreeMap::new();
    for (at, pack) in packs.iter().enumerate() {
        for (id, number) in pack.numbers.iter().filter(|(id, _)| keep(id)) {
            ids.entry(*id).or_insert((at, *number));
        }
    }
    // What the number of each piece will be. Nothing for those that go, or that another pack has.
    let mut after: Vec<Vec<Option<u32>>> = packs.iter().map(|pack| vec![None; pack.len()]).collect();
    let mut writer = Writer::create(path).map_err(io)?;
    let mut value = Vec::new();
    for (number, (id, (at, before))) in ids.iter().enumerate() {
        after[*at][*before as usize] = Some(number as u32);
        value.clear();
        put(&mut value, number as u64);
        writer.add(&key(b'b', id.bytes()), &value).map_err(io)?;
    }
    let mut entries: Vec<_> = packs.iter().map(|pack| pack.table.entries().peekable()).collect();
    loop {
        // The next key of all, which several packs can have.
        let mut next: Option<Vec<u8>> = None;
        for one in &mut entries {
            if let Some(Err(_)) = one.peek() {
                return Err(one.next().and_then(Result::err).expect("it was there a moment ago"));
            }
            if let Some(Ok((key, _))) = one.peek()
                && next.as_ref().is_none_or(|next| key < next)
            {
                next = Some(key.clone());
            }
        }
        let Some(next) = next else { break };
        let mut trigram: Vec<u32> = Vec::new();
        let mut names: Vec<(u32, Vec<Occurrence>)> = Vec::new();
        for (at, one) in entries.iter_mut().enumerate() {
            let Some(entry) = one.next_if(|entry| entry.as_ref().is_ok_and(|(key, _)| *key == next)) else { continue };
            let (_, value) = entry?;
            let pack = packs[at];
            let limit = pack.len() as u32;
            match next.first() {
                Some(b't') => {
                    let all = numbers(&value, limit).ok_or_else(|| pack.table.damaged())?;
                    trigram.extend(all.iter().filter_map(|number| after[at][*number as usize]));
                }
                Some(letter @ (b'd' | b'r')) => {
                    let all = groups(&value, *letter == b'd', limit).ok_or_else(|| pack.table.damaged())?;
                    names.extend(all.into_iter().filter_map(|(number, all)| Some((after[at][number as usize]?, all))));
                }
                _ => {}
            }
        }
        value.clear();
        if !trigram.is_empty() {
            trigram.sort_unstable();
            let mut numbers = Numbers::default();
            trigram.into_iter().for_each(|number| numbers.add(number));
            value = numbers.bytes;
        } else if !names.is_empty() {
            names.sort_unstable_by_key(|(number, _)| *number);
            for (number, all) in names {
                put_group(&mut value, number, &all.iter().collect::<Vec<_>>());
            }
        } else {
            continue;
        }
        writer.add(&next, &value).map_err(io)?;
    }
    Ok((ids.len(), writer.finish().map_err(io)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(content: &str, language: Option<Language>) -> Piece {
        Maker::default().make(PieceId::of(content.as_bytes(), language), content.as_bytes())
    }

    fn some() -> Vec<Piece> {
        vec![
            piece("fn one() { two() }\nfn two() {}\n", Some(Language::Rust)),
            piece("def one():\n    return one()\n", Some(Language::Python)),
            piece("fn one() { two() }\nfn two() {}\n", None),
            piece("", None),
        ]
    }

    #[test]
    fn a_pack_has_what_was_put_in_it() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("p");
        write(&path, some()).unwrap();
        let pack = Pack::open(&path).unwrap();
        assert_eq!(pack.len(), 4);
        let all = pack.all().unwrap();
        for piece in some() {
            assert_eq!(all[&piece.id], piece);
        }
        assert_eq!(pack.with(*b"two").unwrap().len(), 2);
        assert_eq!(pack.with(*b"zzz").unwrap(), [0u32; 0]);
        assert_eq!(pack.named("one", true).unwrap().len(), 2);
        assert_eq!(pack.named("two", false).unwrap().len(), 1);
        let mut names = Vec::new();
        pack.defined("", |name, _| {
            names.push(name.to_owned());
            Ok(true)
        })
        .unwrap();
        assert_eq!(names, ["one", "two"]);
    }

    #[test]
    fn packs_put_together_say_the_same() {
        let folder = tempfile::tempdir().unwrap();
        let path = |name: &str| folder.path().join(name);
        write(&path("a"), some()[..2].to_vec()).unwrap();
        write(&path("b"), some()[1..].to_vec()).unwrap();
        let (a, b) = (Pack::open(&path("a")).unwrap(), Pack::open(&path("b")).unwrap());
        assert_eq!(merge(&[&a, &b], &path("c"), |_| true).unwrap().0, 4);
        let together = Pack::open(&path("c")).unwrap().all().unwrap();
        assert_eq!(together, some().into_iter().map(|piece| (piece.id, piece)).collect());
        // The same bytes as if they had been written at once: nothing depends on how a piece came here.
        write(&path("d"), some()).unwrap();
        assert_eq!(std::fs::read(path("c")).unwrap(), std::fs::read(path("d")).unwrap());

        let gone = some()[0].id;
        assert_eq!(merge(&[&a, &b], &path("e"), |id| *id != gone).unwrap().0, 3);
        let fewer = Pack::open(&path("e")).unwrap();
        assert_eq!(fewer.number(&gone), None);
        assert_eq!(fewer.named("two", true).unwrap(), []);
        assert_eq!(fewer.with(*b"two").unwrap().len(), 1);
    }

    #[test]
    fn the_same_content_in_two_languages_is_two_pieces() {
        let id = PieceId::of(b"x", Some(Language::Go));
        assert_eq!(id.language(), Some(Language::Go));
        assert_ne!(id, PieceId::of(b"x", None));
        assert_eq!(PieceId::of(b"x", None).language(), None);
    }

    #[test]
    fn three_bytes_never_cross_the_end_of_a_line() {
        assert_eq!(piece("abcd\nabc", None).trigrams, [*b"abc", *b"bcd"]);
        // Nothing is left from the content before.
        let mut maker = Maker::default();
        let id = PieceId::of(b"", None);
        assert_eq!(maker.make(id, b"xyz").trigrams, maker.make(id, b"xyz").trigrams);
    }
}
