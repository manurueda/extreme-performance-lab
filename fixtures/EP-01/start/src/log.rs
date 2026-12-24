//! The log: every change since the last snapshot, in order.

use crate::Error;
use crate::bytes::{Reader, crc32, put_text, to_text};
use crate::store::Change;
use std::fs::{File, OpenOptions};
use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"KVLOG001";
/// The magic and the generation.
const HEADER: usize = 16;
/// The length and the CRC, in front of each body.
const FRAME: usize = 8;
/// A longer body is not one of ours: its length is damaged.
pub const MAX_BODY: usize = 1 << 20;

const SET: u8 = 1;
const DELETE: u8 = 2;

pub struct Log {
    path: PathBuf,
    file: File,
    /// Where the next record goes.
    end: u64,
}

/// What was in a log.
pub struct Read {
    pub generation: u64,
    pub changes: Vec<Change>,
    /// Up to where it is good. After that there is a record that is not whole.
    end: u64,
}

/// Reads the log. Nothing if there is none, or if it was cut before its first record.
pub fn read(path: &Path) -> Result<Option<Read>, Error> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(Error::io(path, error)),
    };
    if bytes.len() < HEADER {
        return Ok(None);
    }
    let damaged = |offset: usize, what| Error::Damaged { path: path.to_owned(), offset: offset as u64, what };
    let mut reader = Reader { rest: &bytes };
    if reader.take(MAGIC.len()) != Some(MAGIC) {
        return Err(damaged(0, "it is not a log of ours"));
    }
    let generation = reader.u64().ok_or_else(|| damaged(MAGIC.len(), "it has no generation"))?;
    let mut changes = Vec::new();
    loop {
        let offset = bytes.len() - reader.rest.len();
        let whole = (|| Some((reader.u32()? as usize, reader.u32()?)))();
        let Some((length, crc)) = whole else { return Ok(Some(Read { generation, changes, end: offset as u64 })) };
        if length > MAX_BODY {
            return Err(damaged(offset, "a record is too long"));
        }
        let Some(body) = reader.take(length) else {
            return Ok(Some(Read { generation, changes, end: offset as u64 }));
        };
        if crc32(body) != crc {
            if reader.rest.is_empty() {
                return Ok(Some(Read { generation, changes, end: offset as u64 }));
            }
            return Err(damaged(offset, "a record is not what was written"));
        }
        changes.push(decode(body).ok_or_else(|| damaged(offset, "nobody knows what this record is"))?);
    }
}

impl Log {
    /// Goes on with a log that was read, without the part that is not whole.
    pub fn resume(path: &Path, read: &Read) -> Result<Self, Error> {
        let file = OpenOptions::new().write(true).open(path).map_err(|error| Error::io(path, error))?;
        let mut log = Self { path: path.to_owned(), file, end: read.end };
        log.cut().map_err(|error| Error::io(path, error))?;
        Ok(log)
    }

    /// Begins an empty log. If there was another one, it is replaced at once.
    pub fn create(path: &Path, generation: u64) -> Result<Self, Error> {
        let temporary = path.with_extension("new");
        let io = |error| Error::io(&temporary, error);
        let mut file = File::create(&temporary).map_err(io)?;
        file.write_all(MAGIC).map_err(io)?;
        file.write_all(&generation.to_le_bytes()).map_err(io)?;
        file.sync_all().map_err(io)?;
        crate::snapshot::replace(&temporary, path)?;
        Ok(Self { path: path.to_owned(), file, end: HEADER as u64 })
    }

    /// Writes a change, and comes back when it is on the disk.
    pub fn append(&mut self, change: &Change) -> Result<(), Error> {
        let body = encode(change);
        if body.len() > MAX_BODY {
            return Err(Error::TooLargeRecord { bytes: body.len() });
        }
        let mut record = Vec::with_capacity(FRAME + body.len());
        record.extend_from_slice(&(body.len() as u32).to_le_bytes());
        record.extend_from_slice(&crc32(&body).to_le_bytes());
        record.extend_from_slice(&body);
        let written = self.file.write_all(&record).and_then(|()| self.file.sync_data());
        if let Err(error) = written {
            // What was answered with an error must not be there tomorrow. If this fails too, there is nothing left to try.
            let _ = self.cut();
            return Err(Error::io(&self.path, error));
        }
        self.end += record.len() as u64;
        Ok(())
    }

    /// Takes away whatever is after the last good record.
    fn cut(&mut self) -> std::io::Result<()> {
        self.file.set_len(self.end)?;
        self.file.seek(SeekFrom::Start(self.end))?;
        self.file.sync_data()
    }
}

fn encode(change: &Change) -> Vec<u8> {
    let mut body = Vec::new();
    match change {
        Change::Set { key, value } => {
            body.push(SET);
            put_text(&mut body, key);
            body.extend_from_slice(value.as_bytes());
        }
        Change::Delete { key } => {
            body.push(DELETE);
            body.extend_from_slice(key.as_bytes());
        }
    }
    body
}

fn decode(body: &[u8]) -> Option<Change> {
    let (kind, rest) = body.split_first()?;
    let mut reader = Reader { rest };
    match *kind {
        SET => Some(Change::Set { key: reader.text()?, value: to_text(reader.rest)? }),
        DELETE => Some(Change::Delete { key: to_text(rest)? }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_is_what_is_read() {
        for change in [
            Change::Set { key: "a".into(), value: String::new() },
            Change::Set { key: String::new(), value: "ñ\n".into() },
            Change::Delete { key: "a b".into() },
        ] {
            assert_eq!(decode(&encode(&change)), Some(change));
        }
        assert_eq!(decode(&[9, 1]), None);
        assert_eq!(decode(&[]), None);
    }
}
