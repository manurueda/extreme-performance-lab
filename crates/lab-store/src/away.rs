//! Raw results, put away so that only their owners can open them.
//!
//! Each file `NAME` of a run becomes `NAME.age`, in the format of [age](https://age-encryption.org/v1), for everybody in
//! `encrypt_to` of `lab.toml`. Any program that knows the format opens it: `age -d -i key.txt events.jsonl.age`. The
//! record of the run stays as it is, so its numbers can still be asked for.
//!
//! Before the original goes, the encrypted file is opened again and compared with it. We cannot do that with the key of
//! somebody else, so each file is also for a key that lives only until we have looked, and is never written down.

use crate::{Error, RECORD, Store, the_run};
use age::{Identity, Recipient};
use lab_core::RunId;
use lab_core::folder::{DEEPEST, Folder, Kind, Mark};
use lab_core::lab::Lab;
use lab_core::private::hex;
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

/// The end of the name of a file that is put away.
pub const ENDING: &str = ".age";

/// What was put away of a run.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct PutAway {
    /// The encrypted files, from the folder of the run.
    pub files: Vec<PathBuf>,
    /// How large the originals were, all together.
    pub bytes: u64,
}

/// The name that an encrypted file had, if it is one.
pub(crate) fn original(name: &str) -> Option<&str> {
    let name = name.strip_suffix(ENDING)?;
    // The second one with the same name is `NAME.2.age`.
    match name.rsplit_once('.') {
        Some((first, number)) if number.parse::<u32>().is_ok() && !first.is_empty() => Some(first),
        _ => Some(name),
    }
}

/// Those who can open it, as `lab.toml` says.
fn recipients(lab: &Lab) -> Result<Vec<Box<dyn Recipient + Send>>, Error> {
    let said = &lab.config.encrypt_to;
    if said.is_empty() {
        let why = "nobody could open it again: `encrypt_to` in lab.toml says for whom, such as [\"age1…\"]";
        return Err(Error::Encryption(why.to_owned()));
    }
    said.iter()
        .map(|text| -> Result<Box<dyn Recipient + Send>, Error> {
            #[expect(deprecated, reason = "the keys that people have")]
            if let Ok(one) = text.parse::<age::x25519::Recipient>() {
                return Ok(Box::new(one));
            }
            match text.parse::<age::pq::Recipient>() {
                Ok(one) => Ok(Box::new(one)),
                // Somebody can have put the private one there.
                Err(_) => Err(Error::Encryption(format!(
                    "`{}` in `encrypt_to` is not a public key of age",
                    lab_core::private::scrub(text)
                ))),
            }
        })
        .collect()
}

/// A key for the check, of the same kind as the others: age does not mix the old kind with the new one.
fn passing_key(lab: &Lab) -> (Box<dyn Identity>, Box<dyn Recipient + Send>) {
    if lab.config.encrypt_to.iter().any(|text| text.parse::<age::pq::Recipient>().is_ok()) {
        let key = age::pq::Identity::generate();
        let public = key.to_public();
        return (Box::new(key), Box::new(public));
    }
    #[expect(deprecated, reason = "it has to be of the kind of the others")]
    let key = age::x25519::Identity::generate();
    let public = key.to_public();
    (Box::new(key), Box::new(public))
}

impl Store {
    /// Puts away everything of a run that has ended, apart from its record. Its events leave the database too: whoever
    /// asks for them hears where they are. A file that somebody changes meanwhile stays, and that is an error.
    pub fn put_away(&mut self, run: &RunId) -> Result<PutAway, Error> {
        let folder = the_run(&self.lab, run)?;
        if folder.kind(RECORD).map_err(|source| lab_core::Error::file(folder.path(), source))? != Some(Kind::File) {
            let why = format!("the run {run} has not ended: there is no {RECORD}");
            return Err(Error::Encryption(why));
        }
        // Said before anything is touched.
        recipients(&self.lab)?;
        let mut done = PutAway::default();
        let result = down(&self.lab, &folder, Path::new(""), &mut done, DEEPEST);
        // What is encrypted is encrypted, also when a later one failed.
        self.import(run)?;
        result.map(|()| done)
    }
}

/// Whether something could be put away for those in `encrypt_to`. Whoever is going to need it asks before there is
/// anything to encrypt.
pub fn ready(lab: &Lab) -> Result<(), Error> {
    encryptor(lab).map(drop)
}

/// What encrypts for everybody in `encrypt_to`, and the key that opens it again to look.
fn encryptor(lab: &Lab) -> Result<(age::Encryptor, Box<dyn Identity>), Error> {
    let (key, public) = passing_key(lab);
    let everybody = recipients(lab)?;
    let everybody = everybody.iter().map(|one| &**one as &dyn Recipient).chain([&*public as &dyn Recipient]);
    let encryptor = age::Encryptor::with_recipients(everybody)
        .map_err(|why| Error::Encryption(format!("age cannot encrypt for `encrypt_to`: {why}")))?;
    Ok((encryptor, key))
}

/// Encrypts everything in a folder that is not of a run.
pub(crate) fn folder(lab: &Lab, folder: &Folder) -> Result<(), Error> {
    down(lab, folder, Path::new(""), &mut PutAway::default(), DEEPEST)
}

fn down(lab: &Lab, folder: &Folder, at: &Path, done: &mut PutAway, deeper: usize) -> Result<(), Error> {
    let entries = folder.entries().map_err(|source| lab_core::Error::file(folder.path(), source))?;
    for (name, kind) in entries {
        let path = folder.path().join(&name);
        match kind {
            Kind::Folder if deeper > 0 => {
                let inside = folder.enter(&name).map_err(|source| lab_core::Error::file(&path, source))?;
                down(lab, &inside, &at.join(&name), done, deeper - 1)?;
            }
            Kind::File => {
                let known = name.to_string_lossy();
                if (at.as_os_str().is_empty() && known == RECORD) || known.ends_with(ENDING) {
                    continue;
                }
                let (sealed, bytes) = one(lab, folder, &name)?;
                done.files.push(at.join(sealed));
                done.bytes += bytes;
            }
            // A link has nothing of ours, and where it goes is not of the lab.
            Kind::Link | Kind::Other | Kind::Folder => {}
        }
    }
    Ok(())
}

/// Encrypts one file, looks whether it can be opened again, and only then deletes the original.
pub(crate) fn one(lab: &Lab, folder: &Folder, name: &OsString) -> Result<(OsString, u64), Error> {
    let path = folder.path().join(name);
    let failed = |source: std::io::Error| Error::from(lab_core::Error::file(&path, source));
    let fresh = format!(".{}.new", RunId::fresh());

    let seal = || -> Result<(OsString, u64), Error> {
        let mut original = folder.read(name).map_err(failed)?;
        let before = Mark::of(&original).map_err(failed)?;
        let (encryptor, key) = encryptor(lab)?;
        let mut sealed = folder.create(&fresh, 0o600).map_err(failed)?;
        let mut out = encryptor.wrap_output(BufWriter::new(&mut sealed)).map_err(failed)?;
        let hash = copy(&mut original, &mut out).map_err(failed)?;
        out.finish().and_then(|mut out| out.flush()).map_err(failed)?;
        sealed.sync_all().map_err(failed)?;

        let mut found = Hashed { out: &mut std::io::sink(), hash: Sha256::new() };
        open(folder.read(&fresh).map_err(failed)?, &*key, &mut found)?;
        if found.hash.finalize() != hash.finalize() {
            return Err(Error::Encryption(format!("{} did not come back as it was, and stays", path.display())));
        }
        if Mark::of(&original).map_err(failed)? != before
            || Mark::of(&folder.read(name).map_err(failed)?).ok() != Some(before)
        {
            return Err(Error::Encryption(format!("{} changed meanwhile, and stays", path.display())));
        }
        let kept = free_name(folder, &fresh, name).map_err(failed)?;
        folder.sync().map_err(failed)?;
        Ok((kept, before.bytes))
    };
    let sealed = seal();
    let cleaned = folder.remove(&fresh).map_err(failed);
    let sealed = sealed?;
    cleaned?;
    folder.unlink(name).map_err(failed)?;
    folder.sync().map_err(failed)?;
    Ok(sealed)
}

/// Gives the encrypted file its name, and never the one of another that is there.
fn free_name(folder: &Folder, fresh: &str, name: &OsString) -> std::io::Result<OsString> {
    for number in 1..1000 {
        let mut kept = name.clone();
        kept.push(if number == 1 { ENDING.to_owned() } else { format!(".{number}{ENDING}") });
        match folder.also_called(fresh, &kept) {
            Ok(()) => return Ok(kept),
            Err(problem) if problem.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(problem) => return Err(problem),
        }
    }
    Err(std::io::ErrorKind::AlreadyExists.into())
}

/// Copies everything, and says what it was.
fn copy(from: &mut impl Read, to: &mut impl Write) -> std::io::Result<Sha256> {
    let mut hash = Sha256::new();
    let mut piece = vec![0; 1 << 16];
    loop {
        let read = match from.read(&mut piece) {
            Ok(0) => return Ok(hash),
            Ok(read) => read,
            Err(problem) if problem.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(problem) => return Err(problem),
        };
        hash.update(&piece[..read]);
        to.write_all(&piece[..read])?;
    }
}

/// Opens an encrypted file with this key. What comes out is right until the end, or this is an error.
fn open(sealed: File, key: &dyn Identity, out: &mut impl Write) -> Result<u64, Error> {
    let said = |why: &dyn std::fmt::Display| Error::Encryption(format!("it cannot be opened: {why}"));
    let decryptor = age::Decryptor::new_buffered(BufReader::new(sealed)).map_err(|why| said(&why))?;
    let mut plain = decryptor.decrypt(std::iter::once(key)).map_err(|why| said(&why))?;
    std::io::copy(&mut plain, out).map_err(|why| said(&why))
}

/// Writes to `out` what a file of a run had before it was put away, with the private key of one of those it was
/// encrypted for (`AGE-SECRET-KEY-1…`). Says its SHA-256, to compare with the one in the record.
pub fn take_out(lab: &Lab, run: &RunId, file: &Path, key: &str, out: &mut impl Write) -> Result<String, Error> {
    let folder = the_run(lab, run)?;
    let failed = |source| Error::from(lab_core::Error::file(folder.path().join(file), source));
    let (inside, name) = folder.towards(file, None).map_err(failed)?;
    let sealed = inside.read(&name).map_err(failed)?;
    let key: Box<dyn Identity> = match key.trim().parse::<age::x25519::Identity>() {
        Ok(key) => Box::new(key),
        Err(_) => Box::new(key.trim().parse::<age::pq::Identity>().map_err(|_| {
            // Never the key itself.
            Error::Encryption("this is not a private key of age".to_owned())
        })?),
    };
    let mut hashed = Hashed { out, hash: Sha256::new() };
    open(sealed, &*key, &mut hashed)?;
    Ok(hex(&hashed.hash.finalize()))
}

struct Hashed<'a, W> {
    out: &'a mut W,
    hash: Sha256,
}

impl<W: Write> Write for Hashed<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        let written = self.out.write(bytes)?;
        self.hash.update(&bytes[..written]);
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.out.flush()
    }
}
