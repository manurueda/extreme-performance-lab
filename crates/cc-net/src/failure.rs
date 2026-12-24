//! What went wrong with one try, in few enough words that the same thing always has the same name.

use std::fmt;
use std::io;
use std::time::Duration;

/// Why one try gave no number. It is counted by its text, so it has no addresses or times in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure(pub String);

impl Failure {
    /// This went wrong.
    pub fn new(what: impl Into<String>) -> Self {
        Self(what.into())
    }

    /// It took longer than allowed.
    pub fn timed_out() -> Self {
        Self::new("timed out")
    }

    /// What the system said.
    pub fn io(problem: &io::Error) -> Self {
        use io::ErrorKind as Kind;
        // What TLS or HTTP found wrong travels inside of an error of the system.
        if let Some(tls) = problem.get_ref().and_then(|inner| inner.downcast_ref::<tokio_rustls::rustls::Error>()) {
            return Self::tls(tls);
        }
        Self::new(match problem.kind() {
            Kind::TimedOut => "timed out",
            Kind::ConnectionRefused => "refused",
            Kind::ConnectionReset | Kind::ConnectionAborted | Kind::BrokenPipe => "cut by the other side",
            Kind::UnexpectedEof => "closed before it ended",
            Kind::HostUnreachable | Kind::NetworkUnreachable => "no way to get there",
            Kind::NetworkDown => "the network is down",
            Kind::PermissionDenied => "the system does not allow it",
            Kind::AddrNotAvailable => "this interface has no address for it",
            other => return Self::new(other.to_string()),
        })
    }

    /// What TLS found wrong.
    pub fn tls(problem: &tokio_rustls::rustls::Error) -> Self {
        use tokio_rustls::rustls::{AlertDescription, Error};
        match problem {
            Error::InvalidCertificate(_) => Self::new("its certificate is not one to trust"),
            Error::NoApplicationProtocol | Error::AlertReceived(AlertDescription::NoApplicationProtocol) => {
                Self::new("it does not speak that version of HTTP")
            }
            Error::AlertReceived(alert) => Self::new(format!("it refused the handshake: {alert:?}")),
            Error::InvalidMessage(_) | Error::InappropriateMessage { .. } | Error::PeerMisbehaved(_) => {
                Self::new("what it answers is not TLS")
            }
            Error::PeerIncompatible(_) => Self::new("it has no version of TLS that we have"),
            _ => Self::new("the handshake failed"),
        }
    }

    /// What HTTP found wrong.
    pub fn http(problem: &hyper::Error) -> Self {
        let mut source = std::error::Error::source(problem);
        while let Some(inner) = source {
            if let Some(io) = inner.downcast_ref::<io::Error>() {
                return Self::io(io);
            }
            source = inner.source();
        }
        if problem.is_parse() {
            Self::new("what it answers is not HTTP")
        } else if problem.is_incomplete_message() || problem.is_closed() || problem.is_canceled() {
            Self::new("closed before it ended")
        } else {
            Self::new("the request failed")
        }
    }
}

impl fmt::Display for Failure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Failure {}

/// Waits for this, and no longer than that.
pub async fn within<T>(limit: Duration, work: impl Future<Output = Result<T, Failure>>) -> Result<T, Failure> {
    tokio::time::timeout(limit, work).await.unwrap_or_else(|_| Err(Failure::timed_out()))
}
