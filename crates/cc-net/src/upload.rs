//! Sending a request that is as large as those of a long conversation.

use crate::failure::Failure;
use crate::units::Dice;
use bytes::Bytes;
use flate2::Compression;
use flate2::write::GzEncoder;
use serde::Serialize;
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// A conversation as the Messages API takes it. It is made up, and always the same for the same size.
#[derive(Debug, Clone, Serialize)]
pub struct Conversation {
    model: &'static str,
    max_tokens: u32,
    stream: bool,
    messages: Vec<Message>,
}

#[derive(Debug, Clone, Serialize)]
struct Message {
    role: &'static str,
    content: String,
}

/// Words that are common in code and in talk about it.
const WORDS: &str = "the of and to in is that for it as with on be at by this not are from or an have which one all if \
    let mut self pub fn impl struct enum match return result error option string vector value index buffer token parse \
    file line test build cargo check run read write open close path name type size count time first last next change \
    remove add update function module crate server client request response header body stream event message state";

impl Conversation {
    /// One whose JSON has about this many bytes, and never fewer.
    pub fn new(size: usize) -> Self {
        let words: Vec<&str> = WORDS.split_whitespace().collect();
        let mut dice = Dice::new(size as u64);
        let mut messages = Vec::new();
        let mut written = 0;
        while written < size || messages.is_empty() {
            let want = (size - written.min(size)).min(4096);
            let mut content = String::with_capacity(want + 16);
            while content.len() < want {
                content.push_str(words[dice.below(words.len())]);
                content.push(if dice.below(12) == 0 { '\n' } else { ' ' });
            }
            written += content.len();
            messages.push(Message { role: if messages.len() % 2 == 0 { "user" } else { "assistant" }, content });
        }
        Self { model: "none", max_tokens: 1, stream: true, messages }
    }
}

/// What to send each time.
#[derive(Debug, Clone)]
pub struct Load {
    /// About how many bytes of JSON.
    pub size: usize,
    /// Whether to compress them.
    pub gzip: bool,
    conversation: Arc<Conversation>,
}

/// What goes, and what making it took.
#[derive(Debug, Clone)]
pub struct Written {
    /// What goes.
    pub bytes: Bytes,
    /// How large it was before compressing.
    pub plain: usize,
    /// From the conversation to its JSON.
    pub serialising: Duration,
    /// From the JSON to what goes. Nothing if it goes as it is.
    pub compressing: Duration,
}

impl Load {
    /// A conversation of this size.
    pub fn new(size: usize, gzip: bool) -> Self {
        Self { size, gzip, conversation: Arc::new(Conversation::new(size)) }
    }

    /// Writes it, as a client does for each request.
    pub fn write(&self) -> Result<Written, Failure> {
        let failed = |_| Failure::new("the body cannot be written");
        let start = Instant::now();
        let json = serde_json::to_vec(&*self.conversation).map_err(failed)?;
        let serialising = start.elapsed();
        let plain = json.len();
        if !self.gzip {
            return Ok(Written { bytes: json.into(), plain, serialising, compressing: Duration::ZERO });
        }
        let start = Instant::now();
        let mut encoder = GzEncoder::new(Vec::with_capacity(plain / 2), Compression::default());
        let packed = encoder.write_all(&json).and_then(|()| encoder.finish());
        let packed = packed.map_err(|problem| Failure::io(&problem))?;
        Ok(Written { bytes: packed.into(), plain, serialising, compressing: start.elapsed() })
    }
}

/// A server on this computer that takes whatever comes, and says yes when it has all of it.
#[derive(Debug)]
pub struct Sink {
    address: SocketAddr,
    done: Arc<AtomicBool>,
}

impl Sink {
    /// Starts it.
    pub fn start() -> io::Result<Self> {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        listener.set_nonblocking(true)?;
        let address = listener.local_addr()?;
        let done = Arc::new(AtomicBool::new(false));
        let stop = done.clone();
        std::thread::Builder::new().name("sink".to_owned()).spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                if let Ok(stream) = accept(&listener, Duration::from_millis(200)) {
                    // One that breaks is its own problem. The next one is served.
                    let _ = swallow(stream);
                }
            }
        })?;
        Ok(Self { address, done })
    }

    /// Where it listens.
    pub fn address(&self) -> SocketAddr {
        self.address
    }
}

impl Drop for Sink {
    fn drop(&mut self) {
        self.done.store(true, Ordering::Relaxed);
    }
}

/// Waits for somebody to come, and not forever.
pub(crate) fn accept(listener: &TcpListener, limit: Duration) -> io::Result<TcpStream> {
    use rustix::event::{PollFd, PollFlags, poll};
    let limit = rustix::event::Timespec::try_from(limit).map_err(|_| io::ErrorKind::InvalidInput)?;
    match poll(&mut [PollFd::new(listener, PollFlags::IN)], Some(&limit)) {
        Ok(0) => Err(io::ErrorKind::TimedOut.into()),
        Ok(_) => {
            let stream = listener.accept()?.0;
            // On a Mac it takes this from whoever listens.
            stream.set_nonblocking(false)?;
            Ok(stream)
        }
        Err(problem) => Err(problem.into()),
    }
}

/// Reads until the end of the headers. Gives them, and what came of the body with them.
pub(crate) fn read_head(stream: &mut TcpStream) -> io::Result<(String, usize)> {
    let mut head = Vec::new();
    let mut piece = [0; 4096];
    loop {
        let size = stream.read(&mut piece)?;
        if size == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        head.extend_from_slice(&piece[..size]);
        if let Some(end) = head.windows(4).position(|four| four == b"\r\n\r\n") {
            let after = head.len() - end - 4;
            head.truncate(end);
            return Ok((String::from_utf8_lossy(&head).into_owned(), after));
        }
        if head.len() > 64 << 10 {
            return Err(io::ErrorKind::InvalidData.into());
        }
    }
}

fn swallow(mut stream: TcpStream) -> io::Result<()> {
    let patience = Some(Duration::from_secs(5));
    stream.set_nodelay(true)?;
    stream.set_read_timeout(patience)?;
    stream.set_write_timeout(patience)?;
    let (head, mut had) = read_head(&mut stream)?;
    let length = head.lines().find_map(|line| {
        let (name, value) = line.split_once(':')?;
        name.eq_ignore_ascii_case("content-length").then(|| value.trim().parse::<usize>().ok())?
    });
    let length = length.ok_or(io::ErrorKind::InvalidData)?;
    let mut piece = vec![0; 64 << 10];
    while had < length {
        match stream.read(&mut piece)? {
            0 => return Err(io::ErrorKind::UnexpectedEof.into()),
            size => had += size,
        }
    }
    stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\n{}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_conversation_is_as_large_as_somebody_asked_and_always_the_same() {
        for size in [0, 1, 5000, 100_000] {
            let load = Load::new(size, false);
            let written = load.write().unwrap();
            assert!(written.plain >= size, "{size}: {}", written.plain);
            assert!(written.plain < size + size / 20 + 300, "{size}: {}", written.plain);
            assert_eq!(written.bytes, Load::new(size, false).write().unwrap().bytes);
        }
    }

    #[test]
    fn what_is_compressed_is_the_same() {
        let plain = Load::new(50_000, false).write().unwrap();
        let packed = Load::new(50_000, true).write().unwrap();
        assert_eq!(packed.plain, plain.bytes.len());
        let mut back = Vec::new();
        flate2::read::GzDecoder::new(&packed.bytes[..]).read_to_end(&mut back).unwrap();
        assert_eq!(back, plain.bytes);
        // Text packs well, but noise that packs as if it were all the same word would not be like a conversation.
        let ratio = plain.bytes.len() as f64 / packed.bytes.len() as f64;
        assert!((2.0..8.0).contains(&ratio), "{ratio}");
    }
}
