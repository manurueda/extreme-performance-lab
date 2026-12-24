//! One request over a connection, new or used before.

use crate::failure::Failure;
use crate::target::Target;
use bytes::Bytes;
use http_body_util::{BodyExt, Full};
use hyper::client::conn::{http1, http2};
use hyper::header::{CONTENT_ENCODING, CONTENT_TYPE, HOST, HeaderValue, USER_AGENT};
use hyper::{Method, Request, StatusCode};
use hyper_util::rt::{TokioExecutor, TokioIo};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::task::JoinHandle;
use tokio::time::Instant;

/// How much of an answer we read before we give up on it.
const LARGEST_ANSWER: usize = 64 << 20;

/// A version of HTTP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Version {
    /// HTTP/1.1.
    One,
    /// HTTP/2.
    Two,
}

impl Version {
    /// As it is written in a label.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::One => "1.1",
            Self::Two => "2",
        }
    }

    /// As TLS calls it.
    pub fn alpn(self) -> &'static [u8] {
        match self {
            Self::One => b"http/1.1",
            Self::Two => b"h2",
        }
    }

    /// The one that TLS calls like this.
    pub fn from_alpn(name: &[u8]) -> Option<Self> {
        [Self::One, Self::Two].into_iter().find(|version| version.alpn() == name)
    }
}

/// What to ask for. There is no place for a header of anybody else, and so none for a credential.
#[derive(Debug, Clone)]
pub struct Ask {
    method: Method,
    authority: String,
    secure: bool,
    path: String,
    body: Bytes,
    gzip: bool,
}

impl Ask {
    fn new(method: Method, target: &Target) -> Self {
        let (authority, path) = (target.authority(), target.path.clone());
        Self { method, authority, secure: target.secure, path, body: Bytes::new(), gzip: false }
    }

    /// The page.
    pub fn get(target: &Target) -> Self {
        Self::new(Method::GET, target)
    }

    /// Only what comes before the page.
    pub fn head(target: &Target) -> Self {
        Self::new(Method::HEAD, target)
    }

    /// Sends JSON there.
    pub fn post(target: &Target, body: Bytes, gzip: bool) -> Self {
        Self { body, gzip, ..Self::new(Method::POST, target) }
    }

    fn request(&self, version: Version) -> Result<Request<Full<Bytes>>, Failure> {
        // HTTP/2 wants the whole address, and HTTP/1.1 only the path with the host apart.
        let uri = match version {
            Version::One => self.path.clone(),
            Version::Two => {
                format!("{}://{}{}", if self.secure { "https" } else { "http" }, self.authority, self.path)
            }
        };
        let mut request = Request::builder().method(self.method.clone()).uri(uri);
        if version == Version::One {
            request = request.header(HOST, &self.authority);
        }
        request = request.header(USER_AGENT, HeaderValue::from_static("cc-net"));
        if self.method == Method::POST {
            request = request.header(CONTENT_TYPE, "application/json");
        }
        if self.gzip {
            request = request.header(CONTENT_ENCODING, "gzip");
        }
        request.body(Full::new(self.body.clone())).map_err(|_| Failure::new("an address that HTTP does not take"))
    }
}

/// How an answer came.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reply {
    /// What the server said.
    pub status: StatusCode,
    /// From sending the request to the beginning of the answer.
    pub first_byte: Duration,
    /// From sending the request to the end of the answer.
    pub whole: Duration,
    /// How large its body was.
    pub bytes: usize,
}

enum Sender {
    One(http1::SendRequest<Full<Bytes>>),
    Two(http2::SendRequest<Full<Bytes>>),
}

/// An open connection. What moves its bytes ends with it.
pub struct Session {
    sender: Sender,
    mover: JoinHandle<()>,
}

impl Drop for Session {
    fn drop(&mut self) {
        self.mover.abort();
    }
}

/// Begins to speak HTTP over something that is open.
pub async fn open<S>(stream: S, version: Version) -> Result<Session, Failure>
where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    let stream = TokioIo::new(stream);
    let failed = |problem: hyper::Error| Failure::http(&problem);
    Ok(match version {
        Version::One => {
            let (sender, connection) = http1::handshake(stream).await.map_err(failed)?;
            Session { sender: Sender::One(sender), mover: tokio::spawn(async { drop(connection.await) }) }
        }
        Version::Two => {
            let (sender, connection) = http2::handshake(TokioExecutor::new(), stream).await.map_err(failed)?;
            Session { sender: Sender::Two(sender), mover: tokio::spawn(async { drop(connection.await) }) }
        }
    })
}

impl Session {
    /// Asks, and reads the whole answer.
    pub async fn ask(&mut self, ask: &Ask) -> Result<Reply, Failure> {
        let failed = |problem: hyper::Error| Failure::http(&problem);
        let version = match self.sender {
            Sender::One(_) => Version::One,
            Sender::Two(_) => Version::Two,
        };
        let request = ask.request(version)?;
        let start = Instant::now();
        let answer = match &mut self.sender {
            Sender::One(sender) => sender.send_request(request).await,
            Sender::Two(sender) => sender.send_request(request).await,
        }
        .map_err(failed)?;
        let first_byte = start.elapsed();
        let status = answer.status();
        let mut body = answer.into_body();
        let mut bytes = 0;
        while let Some(frame) = body.frame().await {
            bytes += frame.map_err(failed)?.data_ref().map_or(0, Bytes::len);
            if bytes > LARGEST_ANSWER {
                return Err(Failure::new("the answer is larger than 64 MiB"));
            }
        }
        Ok(Reply { status, first_byte, whole: start.elapsed(), bytes })
    }

    /// Asks, and gives back the answer to be read as it comes.
    pub async fn stream(&mut self, ask: &Ask) -> Result<hyper::Response<hyper::body::Incoming>, Failure> {
        let answer = match &mut self.sender {
            Sender::One(sender) => sender.send_request(ask.request(Version::One)?).await,
            Sender::Two(sender) => sender.send_request(ask.request(Version::Two)?).await,
        };
        answer.map_err(|problem| Failure::http(&problem))
    }

    /// Waits until another request can go, or says that none can.
    pub async fn ready(&mut self) -> Result<(), Failure> {
        let ready = match &mut self.sender {
            Sender::One(sender) => sender.ready().await,
            Sender::Two(sender) => sender.ready().await,
        };
        ready.map_err(|_| Failure::new("the server closes the connection after its answer"))
    }
}
