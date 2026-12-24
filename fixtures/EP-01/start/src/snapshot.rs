//! Snapshots: all the keys at one moment, so that the log can begin again.

use crate::Error;
use crate::bytes::{Reader, crc32, put_text};
use crate::store::{Change, Store};
use std::fs::File;
use std::io::Write;
use std::path::Path;

const MAGIC: &[u8; 8] = b"KVSNAP01";

/// Reads the snapshot and its generation. Nothing if there is none.
pub fn read(path: &Path) -> Result<Option<(u64, Store)>, Error> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(Error::io(path, error)),
    };
    let damaged = |what| Error::Damaged { path: path.to_owned(), offset: 0, what };
    let (content, crc) = bytes.split_last_chunk::<4>().ok_or_else(|| damaged("it is too short"))?;
    if crc32(content) != u32::from_le_bytes(*crc) {
        return Err(damaged("it is not what was written"));
    }
    let parsed = (|| {
        let mut reader = Reader { rest: content };
        if reader.take(MAGIC.len())? != MAGIC {
            return None;
        }
        let generation = reader.u64()?;
        let mut store = Store::default();
        for _ in 0..reader.u64()? {
            store.apply(Change::Set { key: reader.text()?, value: reader.text()? });
        }
        reader.rest.is_empty().then_some((generation, store))
    })();
    parsed.map(Some).ok_or_else(|| damaged("it is not a snapshot of ours"))
}

/// Writes a snapshot. The one before is there until the new one is whole.
pub fn write(path: &Path, generation: u64, store: &Store) -> Result<(), Error> {
    let mut bytes = MAGIC.to_vec();
    bytes.extend_from_slice(&generation.to_le_bytes());
    bytes.extend_from_slice(&(store.len() as u64).to_le_bytes());
    for (key, value) in store.with_prefix("") {
        put_text(&mut bytes, key);
        put_text(&mut bytes, value);
    }
    let crc = crc32(&bytes);
    bytes.extend_from_slice(&crc.to_le_bytes());

    let temporary = path.with_extension("new-snapshot");
    let io = |error| Error::io(&temporary, error);
    let mut file = File::create(&temporary).map_err(io)?;
    file.write_all(&bytes).map_err(io)?;
    file.sync_all().map_err(io)?;
    replace(&temporary, path)
}

/// Gives a file the name of another one, and comes back when the folder knows it too.
pub fn replace(from: &Path, to: &Path) -> Result<(), Error> {
    let io = |error| Error::io(to, error);
    std::fs::rename(from, to).map_err(io)?;
    let folder = to.parent().unwrap_or(Path::new("."));
    File::open(folder).and_then(|folder| folder.sync_all()).map_err(io)
}
