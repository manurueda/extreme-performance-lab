//! What may be written down.
//!
//! A prompt, what a tool was asked and what it answered belong to whoever is working. The lab keeps how large they were
//! and a fingerprint, which is enough to see that two were the same. The fingerprint needs a key that stays on this
//! computer: without one, anybody could try short secrets until one of them has the same.

use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::io::{Read, Write};
use std::path::Path;
use std::sync::LazyLock;

/// Something private, as we keep it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sealed {
    /// How large it was.
    pub bytes: u64,
    /// Its fingerprint with the key of this lab. Nothing if the source only gave the size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    /// The text itself, only if somebody asked for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

impl Sealed {
    /// The source only says how large it was.
    pub fn size_only(bytes: u64) -> Self {
        Self { bytes, fingerprint: None, text: None }
    }
}

/// Seals private things with the key of this lab.
#[derive(Clone)]
pub struct Sealer {
    key: [u8; 32],
    keep_text: bool,
}

impl std::fmt::Debug for Sealer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // The key is not for a log.
        f.debug_struct("Sealer").field("keep_text", &self.keep_text).finish_non_exhaustive()
    }
}

impl Sealer {
    /// With this key.
    pub fn new(key: [u8; 32]) -> Self {
        Self { key, keep_text: false }
    }

    /// With the key in this file, which only its owner can read. Makes one the first time.
    pub fn open(path: &Path) -> Result<Self, crate::Error> {
        let failed = |source| crate::Error::file(path, source);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(failed)?;
        }
        let mut key = [0; 32];
        std::fs::File::open("/dev/urandom").and_then(|mut random| random.read_exact(&mut key)).map_err(failed)?;
        // Whole or not at all: whoever loses the race reads the key of whoever won it.
        let fresh = path.with_extension(format!("{}.new", crate::RunId::fresh()));
        let written = private_file(&fresh).and_then(|mut file| file.write_all(&key)).map_err(failed);
        let linked = written.map(|()| std::fs::hard_link(&fresh, path));
        let _ = std::fs::remove_file(&fresh);
        match linked? {
            Ok(()) => return Ok(Self::new(key)),
            Err(problem) if problem.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(problem) => return Err(failed(problem)),
        }
        let kept = std::fs::read(path).map_err(failed)?;
        let key = kept.try_into().map_err(|_| crate::Error::content(path, "a key has 32 bytes, and this has not"))?;
        Ok(Self::new(key))
    }

    /// Keeps the text too. Only for whoever asks for it by name, and never in what is published.
    pub fn keeping_text(mut self) -> Self {
        self.keep_text = true;
        self
    }

    /// Seals one thing.
    pub fn seal(&self, text: &str) -> Sealed {
        Sealed {
            bytes: text.len() as u64,
            fingerprint: Some(self.fingerprint(text.as_bytes())),
            text: self.keep_text.then(|| scrub(text)),
        }
    }

    /// The first half of an HMAC-SHA256, in hexadecimal. 128 bits are plenty to tell things apart.
    pub fn fingerprint(&self, bytes: &[u8]) -> String {
        hex(&hmac(&self.key, bytes)[..16])
    }
}

/// A file that only its owner can read, and that was not there before.
pub fn private_file(path: &Path) -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)
}

/// SHA-256 in hexadecimal, for what is not private: a file of a fixture, a program.
pub fn sha256(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

/// The same for something that may be too large to have it whole in memory, such as a program.
pub fn sha256_of(from: &mut impl Read) -> std::io::Result<String> {
    let (mut hash, mut some) = (Sha256::new(), vec![0; 1 << 16]);
    loop {
        match from.read(&mut some) {
            Ok(0) => return Ok(hex(&hash.finalize())),
            Ok(length) => hash.update(&some[..length]),
            Err(problem) if problem.kind() == std::io::ErrorKind::Interrupted => {}
            Err(problem) => return Err(problem),
        }
    }
}

/// Bytes in hexadecimal.
pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// HMAC-SHA256 (RFC 2104).
fn hmac(key: &[u8; 32], message: &[u8]) -> [u8; 32] {
    let mut inner = [0x36; 64];
    let mut outer = [0x5c; 64];
    for (at, byte) in key.iter().enumerate() {
        inner[at] ^= byte;
        outer[at] ^= byte;
    }
    let inner = Sha256::new().chain_update(inner).chain_update(message).finalize();
    Sha256::new().chain_update(outer).chain_update(inner).finalize().into()
}

/// What looks like a secret, and what we write in its place.
static SECRETS: LazyLock<Vec<(Regex, &str)>> = LazyLock::new(|| {
    [
        // A private key, whole.
        (r"(?s)-----BEGIN [A-Z ]*PRIVATE KEY-----.*?(?:-----END [A-Z ]*PRIVATE KEY-----|\z)", "<private key>"),
        // A login inside of an address, before anything looks for a token in it.
        (r"(?i)\b(https?|postgres(?:ql)?|mysql|redis|mongodb(?:\+srv)?|amqps?)://[^\s/:@]+:[^\s/@]+@", "$1://<login>@"),
        // Tokens that say what they are.
        (r"\bsk-(?:ant-|proj-|live-|test-)?[A-Za-z0-9_\-]{16,}", "<key>"),
        (r"\b(?:gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,})", "<github token>"),
        (r"\bxox[abeoprs]-[A-Za-z0-9\-]{10,}", "<slack token>"),
        (r"\b(?:AKIA|ASIA)[A-Z0-9]{16}\b", "<aws key>"),
        (r"\bAIza[A-Za-z0-9_\-]{30,}", "<google key>"),
        (r"\b(?:sk|rk|pk)_(?:live|test)_[A-Za-z0-9]{16,}", "<stripe key>"),
        (r"\beyJ[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]{8,}\.[A-Za-z0-9_\-]*", "<jwt>"),
        (r"\bAGE-SECRET-KEY-(?:PQ-)?1[A-Z0-9]+", "<age key>"),
        // Who comes before says it.
        (r"(?i)\b(bearer|basic)\s+[A-Za-z0-9_\-.=+/~]{8,}", "$1 <token>"),
        (
            r#"(?i)\b([A-Z0-9_\-]*(?:api[_\-]?key|secret|token|passw(?:or)?d|credential|private[_\-]?key)[A-Z0-9_\-]*["']?\s*[=:]\s*["']?)[^\s"',;}<]{6,}"#,
            "$1<secret>",
        ),
        // Whose it is.
        (r"\b[A-Za-z0-9._%+\-]+@[A-Za-z0-9\-]+(?:\.[A-Za-z0-9\-]+)*\.[A-Za-z]{2,}\b", "<email>"),
        (r"(/Users|/home)/[^/\s:\x22']+", "~"),
    ]
    .into_iter()
    .map(|(pattern, instead)| (Regex::new(pattern).expect("our patterns are right"), instead))
    .collect()
});

/// The same text without what looks like a secret, an address or somebody's folder.
///
/// It is a net, and nets have holes. What has to stay private is not written at all: this is for the names, errors and
/// commands that we do write.
pub fn scrub(text: &str) -> String {
    SECRETS.iter().fold(text.to_owned(), |text, (pattern, instead)| pattern.replace_all(&text, *instead).into_owned())
}

/// Whether the name of a variable or of a field says that its value is a secret.
pub fn names_a_secret(name: &str) -> bool {
    static NAMES: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(
            r"(?i)(key|secret|token|passw|credential|auth|cookie|session_?id|private|signature|dsn|bearer|certificate)",
        )
        .expect("our pattern is right")
    });
    NAMES.is_match(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_is_the_one_of_everybody() {
        // RFC 4231, test case 2 has the key "Jefe". A key shorter than ours is one with zeros behind.
        let mut key = [0; 32];
        key[..4].copy_from_slice(b"Jefe");
        assert_eq!(
            hex(&hmac(&key, b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn a_stream_has_the_print_of_its_bytes() {
        let bytes: Vec<u8> = (0..200_000_u32).map(|n| (n % 251) as u8).collect();
        assert_eq!(sha256_of(&mut bytes.as_slice()).unwrap(), sha256(&bytes));
        assert_eq!(sha256_of(&mut std::io::empty()).unwrap(), sha256(b""));
    }

    #[test]
    fn the_same_text_has_the_same_fingerprint_only_with_the_same_key() {
        let ours = Sealer::new([1; 32]);
        assert_eq!(ours.seal("hello"), ours.seal("hello"));
        assert_ne!(ours.seal("hello").fingerprint, Sealer::new([2; 32]).seal("hello").fingerprint);
        assert_eq!(ours.seal("hello").text, None);
        assert_eq!(ours.seal("hello").bytes, 5);
        assert!(!format!("{ours:?}").contains("1, 1"));
    }

    #[test]
    fn the_key_is_made_once_and_only_its_owner_reads_it() {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("private/seal.key");
        let print = |sealer: Sealer| sealer.fingerprint(b"x");
        let all: Vec<_> = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..8).map(|_| scope.spawn(|| print(Sealer::open(&path).unwrap()))).collect();
            threads.into_iter().map(|thread| thread.join().unwrap()).collect()
        });
        assert!(all.iter().all(|one| *one == all[0]), "{all:?}");
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(std::fs::read_dir(path.parent().unwrap()).unwrap().count(), 1);
        std::fs::write(&path, b"short").unwrap();
        assert!(Sealer::open(&path).is_err());
    }

    #[test]
    fn secrets_do_not_get_through() {
        // Put together here, so that nobody who looks for secrets in this repository finds one.
        let key = format!("sk-ant-{}", "a1B2".repeat(8));
        let token = format!("ghp_{}", "x9".repeat(18));
        let cases = [
            (format!("key is {key}."), "key is <key>."),
            (format!("git clone https://me:{token}@github.com/a/b"), "git clone https://<login>@github.com/a/b"),
            ("Authorization: Bearer abcdefgh.12345678".to_owned(), "Authorization: Bearer <token>"),
            ("DATABASE_PASSWORD=hunter2hunter2 run".to_owned(), "DATABASE_PASSWORD=<secret> run"),
            (r#"{"apiKey": "0123456789"}"#.to_owned(), r#"{"apiKey": "<secret>"}"#),
            ("mail ada@example.com now".to_owned(), "mail <email> now"),
            ("/Users/ada/project/src/main.rs:3".to_owned(), "~/project/src/main.rs:3"),
            ("-----BEGIN RSA PRIVATE KEY-----\nabc".to_owned(), "<private key>"),
            (format!("AGE-SECRET-KEY-PQ-1{}", "Q2".repeat(20)), "<age key>"),
        ];
        for (before, after) in cases {
            assert_eq!(scrub(&before), after);
        }
        let plain = "cargo test -p lab-core --test it: 3 passed; tokens: 1200";
        assert_eq!(scrub(plain), plain);
    }

    #[test]
    fn names_that_hold_secrets_are_known() {
        for name in ["ANTHROPIC_API_KEY", "apiKeyHelper", "Authorization", "client_secret", "accessToken"] {
            assert!(names_a_secret(name), "{name}");
        }
        for name in ["model", "PATH", "effort", "command"] {
            assert!(!names_a_secret(name), "{name}");
        }
    }
}
