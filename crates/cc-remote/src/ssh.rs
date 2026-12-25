//! A conversation with a shell on another machine, through the `ssh` of the system.
//!
//! ssh has the keys, checks who is at the other side and encrypts. We only say what never may happen: an unknown host is
//! not taken, nobody there can use our agent, and nothing is forwarded.
//!
//! The words of a command go through two shells before they run: the one of the user there, whatever it is, and ours. So
//! the only thing that goes as an argument is always the same text, without anything in it that some shell could take in
//! another way. All the rest goes through standard input.

use crate::hosts::Host;
use anyhow::{Context, Result, bail};
use cc_cache::process::Guard;
use rustix::event::{PollFd, PollFlags, Timespec, poll};
use std::ffi::OsString;
use std::io::{ErrorKind, Read, Write};
use std::os::fd::AsFd;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// What the other side runs: it reads a script, as long as the first line says, and becomes it. On a Mac `head` takes
/// all that has arrived, also what is not for it, and that is lost. So nobody sends anything else until the script has
/// said something, and it is the same with each `head` of the scripts.
const BEGIN: &str = r#"exec /bin/sh -c 'IFS= read -r n && s=$(head -c $n) && eval "$s"'"#;

/// How long the other side may say nothing while we are not waiting for a command.
pub(crate) const PATIENCE: Duration = Duration::from_secs(300);

/// The program that takes us to the other machines.
#[derive(Debug, Clone)]
pub struct Ssh {
    /// Usually `ssh`.
    pub program: PathBuf,
    /// Whoever sets this ends what runs on another machine, and it goes away there.
    pub stop: Option<Arc<AtomicBool>>,
}

impl Default for Ssh {
    fn default() -> Self {
        Self { program: PathBuf::from("ssh"), stop: None }
    }
}

impl Ssh {
    /// Everything that ssh gets.
    fn arguments(host: &Host) -> Result<Vec<OsString>> {
        let mut all: Vec<OsString> = ["-T", "-a", "-x"].map(OsString::from).into();
        let mut option = |text: &str| all.extend(["-o".into(), OsString::from(text)]);
        for text in [
            // Nobody is there to answer a question.
            "BatchMode=yes",
            "StrictHostKeyChecking=yes",
            "ForwardAgent=no",
            "ForwardX11=no",
            "ClearAllForwardings=yes",
            "PermitLocalCommand=no",
            "RemoteCommand=none",
            "RequestTTY=no",
            "ControlMaster=no",
            "ForkAfterAuthentication=no",
            "StdinNull=no",
            "ConnectTimeout=15",
            // If the other side goes away, we hear it in 20 seconds.
            "ServerAliveInterval=5",
            "ServerAliveCountMax=4",
            "LogLevel=ERROR",
        ] {
            option(text);
        }
        if let Some(file) = &host.known_hosts {
            let file = file.to_str().filter(|file| !file.contains(['"', '%', '$']));
            let file = file.context("`known_hosts` has a name that ssh cannot take")?;
            option(&format!("UserKnownHostsFile=\"{file}\""));
            option("GlobalKnownHostsFile=/dev/null");
        }
        if let Some(file) = &host.identity {
            option("IdentitiesOnly=yes");
            all.extend(["-i".into(), file.into()]);
        }
        if let Some(port) = host.port {
            all.extend(["-p".into(), port.to_string().into()]);
        }
        if let Some(user) = &host.user {
            all.extend(["-l".into(), user.into()]);
        }
        all.extend(["--".into(), OsString::from(&host.address), BEGIN.into()]);
        Ok(all)
    }

    /// Begins to talk with the shell there, which runs this script.
    pub(crate) fn talk(&self, host: &Host, script: &str, live: bool) -> Result<Talk> {
        let mut command = Command::new(&self.program);
        command.args(Self::arguments(host)?);
        let there = format!("{} does not answer", host.address);
        let mut talk = Talk::begin(command, script, live, there)
            .with_context(|| format!("`{}` does not start", self.program.display()))?;
        talk.stop = self.stop.clone();
        Ok(talk)
    }
}

/// The same conversation with a shell of this machine, to compare.
pub(crate) fn talk_here(script: &str) -> Result<Talk> {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", BEGIN]);
    Talk::begin(command, script, false, "the shell of this machine does not answer".to_owned())
}

/// A conversation that goes on.
pub(crate) struct Talk {
    child: Child,
    _guard: Guard,
    /// While this is open, the other side knows that we are here.
    stdin: Option<ChildStdin>,
    stdout: ChildStdout,
    /// What has arrived and nobody has read yet.
    waiting: Vec<u8>,
    ended: bool,
    errors: Option<std::thread::JoinHandle<Vec<u8>>>,
    word: String,
    stop: Option<Arc<AtomicBool>>,
    silence: Duration,
    /// How much has come, all together.
    pub received: u64,
    there: String,
}

/// A word that nobody can guess, for the beginning of the lines that are ours.
fn secret_word() -> Result<String> {
    let mut bytes = [0; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
    Ok(lab_core::private::hex(&bytes))
}

impl Talk {
    fn begin(mut command: Command, script: &str, live: bool, there: String) -> Result<Self> {
        let word = secret_word()?;
        // A group of its own: a Ctrl-C is for us, and our guard ends it when we go.
        command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).process_group(0);
        let mut child = command.spawn()?;
        let guard = match Guard::over(child.id()) {
            Ok(guard) => guard,
            Err(problem) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(problem.into());
            }
        };
        let (Some(stdin), Some(stdout), Some(mut stderr)) =
            (child.stdin.take(), child.stdout.take(), child.stderr.take())
        else {
            bail!("a child has no pipes")
        };
        // If the other side reads nothing, we do not wait in the system, where nobody could tell us to stop.
        rustix::io::ioctl_fionbio(&stdin, true)?;
        let errors = std::thread::spawn(move || {
            let (mut last, mut piece) = (Vec::new(), [0; 1 << 13]);
            while let Ok(read @ 1..) = stderr.read(&mut piece) {
                if live {
                    let _ = std::io::stderr().write_all(&piece[..read]);
                }
                last.extend_from_slice(&piece[..read]);
                // Only the end, for a message.
                let extra = last.len().saturating_sub(4096);
                last.drain(..extra);
            }
            last
        });
        let mut talk = Self {
            child,
            _guard: guard,
            stdin: Some(stdin),
            stdout,
            waiting: Vec::new(),
            ended: false,
            errors: Some(errors),
            word,
            stop: None,
            silence: PATIENCE,
            received: 0,
            there,
        };
        let script = format!("N={}\n{script}", talk.word);
        // If this fails, the reason is what the other side says, and whoever reads will find it.
        let _ = talk.send(format!("{}\n{script}", script.len()).as_bytes());
        Ok(talk)
    }

    /// Sends this.
    pub fn send(&mut self, bytes: &[u8]) -> Result<()> {
        self.send_all(&mut &*bytes)
    }

    /// Sends all of it.
    pub fn send_all(&mut self, from: &mut impl Read) -> Result<()> {
        let mut piece = vec![0; 1 << 16];
        loop {
            let mut left = match from.read(&mut piece) {
                Ok(0) => return Ok(()),
                Ok(read) => &piece[..read],
                Err(problem) if problem.kind() == ErrorKind::Interrupted => continue,
                Err(problem) => return Err(problem.into()),
            };
            while !left.is_empty() {
                self.go_on()?;
                let stdin = self.stdin.as_mut().context("we have already said goodbye")?;
                match stdin.write(left) {
                    Ok(written) => left = &left[written..],
                    Err(problem) if problem.kind() == ErrorKind::Interrupted => {}
                    Err(problem) if problem.kind() == ErrorKind::WouldBlock => self.wait(PollFlags::OUT)?,
                    Err(problem) => return Err(problem).with_context(|| self.there.clone()),
                }
            }
        }
    }

    /// Waits until the other side has said something (`IN`), or listens again (`OUT`).
    fn wait(&self, what: PollFlags) -> Result<()> {
        let until = Instant::now() + self.silence;
        loop {
            self.go_on()?;
            let mut left = until.saturating_duration_since(Instant::now());
            if left.is_zero() {
                let has = if what == PollFlags::OUT { "taken" } else { "said" };
                bail!("{}: it has {has} nothing for {} seconds", self.there, self.silence.as_secs());
            }
            if self.stop.is_some() {
                // Whoever stops us does not wake us up.
                left = left.min(Duration::from_millis(100));
            }
            let left = Timespec { tv_sec: left.as_secs() as i64, tv_nsec: left.subsec_nanos().into() };
            let pipe = match &self.stdin {
                Some(stdin) if what == PollFlags::OUT => stdin.as_fd(),
                _ => self.stdout.as_fd(),
            };
            match poll(&mut [PollFd::from_borrowed_fd(pipe, what)], Some(&left)) {
                Ok(0) | Err(rustix::io::Errno::INTR) => {}
                Ok(_) => return Ok(()),
                Err(problem) => return Err(problem.into()),
            }
        }
    }

    /// Whether somebody still needs this.
    fn go_on(&self) -> Result<()> {
        if self.stop.as_ref().is_some_and(|stop| stop.load(Ordering::Relaxed)) {
            bail!("nobody needs it any more");
        }
        Ok(())
    }

    /// How long the other side may say nothing from now on.
    pub fn wait_at_most(&mut self, silence: Duration) {
        self.silence = silence;
    }

    /// Brings more of what the other side says. Says whether there was anything.
    fn more(&mut self) -> Result<bool> {
        if self.ended {
            return Ok(false);
        }
        loop {
            self.wait(PollFlags::IN)?;
            let mut piece = [0; 1 << 16];
            match self.stdout.read(&mut piece) {
                Ok(0) => {
                    self.ended = true;
                    return Ok(false);
                }
                Ok(read) => {
                    self.waiting.extend_from_slice(&piece[..read]);
                    self.received += read as u64;
                    return Ok(true);
                }
                Err(problem) if problem.kind() == ErrorKind::Interrupted => {}
                Err(problem) => return Err(problem.into()),
            }
        }
    }

    /// The other side has stopped talking before its time: says why, as far as it told us.
    fn cut(&mut self) -> anyhow::Error {
        self.stdin = None;
        let _ = self.child.wait();
        let said = self.errors.take().and_then(|thread| thread.join().ok()).unwrap_or_default();
        let said = lab_core::private::scrub(String::from_utf8_lossy(&said).trim());
        if said.is_empty() { anyhow::anyhow!("{}", self.there) } else { anyhow::anyhow!("{}: {said}", self.there) }
    }

    /// Gives all that comes before the next line of ours to `out`, and says that line without its first word. What the
    /// configuration of a shell prints when it starts comes before the first one, and goes to nobody.
    pub fn hear(&mut self, out: &mut dyn Write) -> Result<String> {
        let mark = format!("{} ", self.word);
        loop {
            let found = self.waiting.windows(mark.len()).position(|part| part == mark.as_bytes());
            // What could be the beginning of our word waits for the rest.
            let free = found.unwrap_or_else(|| self.waiting.len().saturating_sub(mark.len() - 1));
            if free > 0 {
                // Whoever does not listen any more changes nothing.
                let _ = out.write_all(&self.waiting[..free]).and_then(|()| out.flush());
                self.waiting.drain(..free);
            }
            if found.is_some() {
                let line = self.line()?;
                let line = line[mark.len()..].to_owned();
                if let Some(why) = line.strip_prefix("fail ") {
                    bail!("{}: {}", self.there.trim_end_matches(" does not answer"), lab_core::private::scrub(why));
                }
                return Ok(line);
            }
            if !self.more()? {
                return Err(self.cut());
            }
        }
    }

    /// One line, as it is.
    pub fn line(&mut self) -> Result<String> {
        loop {
            if let Some(end) = self.waiting.iter().position(|byte| *byte == b'\n') {
                let line: Vec<u8> = self.waiting.drain(..=end).collect();
                return Ok(String::from_utf8_lossy(&line[..end]).into_owned());
            }
            if self.waiting.len() > 1 << 16 {
                bail!("{}: it does not say what it should", self.there);
            }
            if !self.more()? {
                return Err(self.cut());
            }
        }
    }

    /// Waits until the other side has cleaned up and gone. Says whether it says that all went well.
    pub fn goodbye(mut self) -> Result<bool> {
        std::io::copy(&mut self, &mut std::io::sink())?;
        self.stdin = None;
        Ok(self.child.wait()?.success())
    }
}

/// What comes after the last line of ours.
impl Read for Talk {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        if self.waiting.is_empty() && !self.more().map_err(std::io::Error::other)? {
            return Ok(0);
        }
        let many = buffer.len().min(self.waiting.len());
        buffer[..many].copy_from_slice(&self.waiting[..many]);
        self.waiting.drain(..many);
        Ok(many)
    }
}

impl Drop for Talk {
    fn drop(&mut self) {
        // The other side hears that nobody is here, and cleans up. It gets a moment to say goodbye.
        (self.stdin, self.stop) = (None, None);
        let until = Instant::now() + Duration::from_secs(5);
        while matches!(self.child.try_wait(), Ok(None)) {
            if Instant::now() > until {
                if let Some(group) = i32::try_from(self.child.id()).ok().and_then(rustix::process::Pid::from_raw) {
                    let _ = rustix::process::kill_process_group(group, rustix::process::Signal::KILL);
                }
                let _ = self.child.wait();
                break;
            }
            // It may be stuck because nobody reads what it says.
            self.silence = Duration::from_millis(20);
            self.waiting.clear();
            if self.ended {
                std::thread::sleep(Duration::from_millis(5));
            } else {
                let _ = self.more();
            }
        }
    }
}

/// A word for a shell, that nothing in it can be taken for anything else.
pub(crate) fn quote(word: &str) -> String {
    format!("'{}'", word.replace('\'', r"'\''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_never_may_happen_is_always_said() {
        let host = Host {
            address: "mini".into(),
            user: Some("ada".into()),
            port: Some(2222),
            identity: Some("/keys/a b".into()),
            known_hosts: Some("/keys/known hosts".into()),
            ..Default::default()
        };
        let all: Vec<_> = Ssh::arguments(&host).unwrap().into_iter().map(|one| one.into_string().unwrap()).collect();
        for option in ["StrictHostKeyChecking=yes", "ForwardAgent=no", "BatchMode=yes", "IdentitiesOnly=yes"] {
            let at = all.iter().position(|one| one == option).unwrap();
            assert_eq!(all[at - 1], "-o");
        }
        assert!(all.contains(&"UserKnownHostsFile=\"/keys/known hosts\"".to_owned()));
        assert_eq!(all[all.len() - 3..], ["--".to_owned(), "mini".to_owned(), BEGIN.to_owned()]);
        // csh, fish and the others read these in their own way, also between quotes.
        assert!(!BEGIN.contains(['\\', '!', '\n', '`']));
        assert_eq!(BEGIN.matches('\'').count(), 2);
    }

    proptest::proptest! {
        #![proptest_config(proptest::prelude::ProptestConfig::with_cases(48))]
        #[test]
        fn a_shell_gives_back_the_same_words(words in proptest::collection::vec("[^\0]{0,12}", 1..5)) {
            let script = format!("printf '%s\\0' {}", words.iter().map(|one| quote(one)).collect::<Vec<_>>().join(" "));
            let output = Command::new("/bin/sh").args(["-c", &script]).output().unwrap();
            let expected: String = words.iter().map(|word| format!("{word}\0")).collect();
            proptest::prop_assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
        }
    }

    #[test]
    fn our_lines_are_found_wherever_they_are() {
        let mut talk =
            talk_here("echo noise; printf 'no end of line'; echo \"$N one\"; printf x; echo \"$N two\"; echo rest")
                .unwrap();
        let mut out = Vec::new();
        assert_eq!(talk.hear(&mut out).unwrap(), "one");
        assert_eq!(out, b"noise\nno end of line");
        out.clear();
        assert_eq!(talk.hear(&mut out).unwrap(), "two");
        assert_eq!(out, b"x");
        let mut rest = String::new();
        talk.read_to_string(&mut rest).unwrap();
        assert_eq!(rest, "rest\n");
        assert!(talk.goodbye().unwrap());
        let mut cut = talk_here("echo 'it went wrong' >&2; exit 3").unwrap();
        assert!(cut.hear(&mut Vec::new()).unwrap_err().to_string().contains("it went wrong"));
        let mut silent = talk_here("sleep 60").unwrap();
        silent.wait_at_most(Duration::from_millis(100));
        assert!(silent.hear(&mut Vec::new()).unwrap_err().to_string().contains("said nothing"));
    }

    #[test]
    fn nobody_waits_for_what_nobody_needs() {
        let mut talk = talk_here("sleep 60").unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        talk.stop = Some(stop.clone());
        let start = Instant::now();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(50));
                stop.store(true, Ordering::Relaxed);
            });
            assert!(talk.hear(&mut Vec::new()).unwrap_err().to_string().contains("nobody needs it"));
        });
        assert!(talk.send(b"more").is_err());
        drop(talk);
        assert!(start.elapsed() < Duration::from_secs(30));
    }

    #[test]
    fn whoever_does_not_listen_does_not_hold_us() {
        let start = Instant::now();
        let mut deaf = talk_here("sleep 60").unwrap();
        deaf.wait_at_most(Duration::from_millis(100));
        let said = deaf.send_all(&mut std::io::repeat(b'x')).unwrap_err().to_string();
        assert!(said.contains("taken nothing"), "{said}");
        // Or somebody needs it no more, while there is still time.
        deaf.wait_at_most(PATIENCE);
        deaf.stop = Some(Arc::new(AtomicBool::new(false)));
        let stop = deaf.stop.clone().unwrap();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                std::thread::sleep(Duration::from_millis(50));
                stop.store(true, Ordering::Relaxed);
            });
            assert!(deaf.send(b"more").unwrap_err().to_string().contains("nobody needs it"));
        });
        drop(deaf);
        assert!(start.elapsed() < Duration::from_secs(30));
        // All of it arrives, however slowly somebody reads.
        let script = "echo \"$N ready\"; sleep 0.2; echo \"$N $(($(head -c 1000000 | wc -c)))\"";
        let mut slow = talk_here(script).unwrap();
        assert_eq!(slow.hear(&mut Vec::new()).unwrap(), "ready");
        slow.send(&vec![b'x'; 1_000_000]).unwrap();
        assert_eq!(slow.hear(&mut Vec::new()).unwrap(), "1000000");
    }
}
