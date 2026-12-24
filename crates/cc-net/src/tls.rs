//! The handshake of TLS, whole and with the ticket of an earlier one.
//!
//! The certificate of the server is always checked. Nothing that travels is looked at.

use crate::arm::Place;
use crate::failure::{Failure, within};
use crate::http::{self, Version};
use crate::tcp;
use anyhow::Context as _;
use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use tokio::io::AsyncReadExt;
use tokio::net::TcpStream;
use tokio::sync::Notify;
use tokio::time::Instant;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use tokio_rustls::rustls::client::{ClientSessionStore, Resumption, Tls12ClientSessionValue, Tls13ClientSessionValue};
use tokio_rustls::rustls::crypto::aws_lc_rs::{self, kx_group};
use tokio_rustls::rustls::pki_types::pem::PemObject;
use tokio_rustls::rustls::pki_types::{CertificateDer, ServerName};
use tokio_rustls::rustls::{ClientConfig, HandshakeKind, NamedGroup, ProtocolVersion, RootCertStore};

/// Whose certificates we take: those that this computer trusts, and one more if somebody says so.
#[derive(Debug, Clone)]
pub struct Trust(Arc<RootCertStore>);

impl Trust {
    /// Reads them once. `more` is a file in PEM.
    pub fn load(more: Option<&Path>) -> anyhow::Result<Self> {
        let mut roots = RootCertStore::empty();
        roots.add_parsable_certificates(rustls_native_certs::load_native_certs().certs);
        if let Some(path) = more {
            let certificates = CertificateDer::pem_file_iter(path)
                .and_then(Iterator::collect::<Result<Vec<_>, _>>)
                .with_context(|| format!("{} is not a file with certificates in PEM", path.display()))?;
            anyhow::ensure!(!certificates.is_empty(), "{} has no certificate", path.display());
            for certificate in certificates {
                roots.add(certificate).with_context(|| format!("a certificate of {}", path.display()))?;
            }
        }
        anyhow::ensure!(!roots.is_empty(), "this computer trusts no certificate that we can find; use --ca");
        Ok(Self(Arc::new(roots)))
    }
}

/// What a server gave us to come back sooner. It is for one server.
#[derive(Debug, Default)]
struct Tickets {
    new: Mutex<VecDeque<Tls13ClientSessionValue>>,
    old: Mutex<Option<Tls12ClientSessionValue>>,
    came: Notify,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Tickets {
    fn any(&self) -> bool {
        !lock(&self.new).is_empty() || lock(&self.old).is_some()
    }
}

impl ClientSessionStore for Tickets {
    fn set_kx_hint(&self, _: ServerName<'static>, _: NamedGroup) {}

    fn kx_hint(&self, _: &ServerName<'_>) -> Option<NamedGroup> {
        None
    }

    fn set_tls12_session(&self, _: ServerName<'static>, value: Tls12ClientSessionValue) {
        *lock(&self.old) = Some(value);
        self.came.notify_one();
    }

    fn tls12_session(&self, _: &ServerName<'_>) -> Option<Tls12ClientSessionValue> {
        lock(&self.old).clone()
    }

    fn remove_tls12_session(&self, _: &ServerName<'static>) {
        *lock(&self.old) = None;
    }

    fn insert_tls13_ticket(&self, _: ServerName<'static>, value: Tls13ClientSessionValue) {
        let mut tickets = lock(&self.new);
        tickets.push_back(value);
        // The server says how many it sends, and we say how many we keep.
        if tickets.len() > 8 {
            tickets.pop_front();
        }
        self.came.notify_one();
    }

    fn take_tls13_ticket(&self, _: &ServerName<'static>) -> Option<Tls13ClientSessionValue> {
        lock(&self.new).pop_back()
    }
}

/// Makes handshakes with one server.
#[derive(Debug, Clone)]
pub struct Client {
    config: Arc<ClientConfig>,
    tickets: Option<Arc<Tickets>>,
}

/// How a handshake went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    /// From our first byte until we may send.
    pub took: Duration,
    /// Whether the server took a ticket.
    pub resumed: bool,
    /// `1.2` or `1.3`.
    pub version: &'static str,
    /// How they agreed on a key, such as `X25519MLKEM768`.
    pub group: String,
    /// Which HTTP they agreed on, if they did.
    pub speaks: Option<Version>,
}

impl Client {
    /// One that offers these versions of HTTP, and that keeps tickets or not.
    pub fn new(trust: &Trust, offers: &[Version], keeps_tickets: bool) -> Result<Self, Failure> {
        let mut provider = aws_lc_rs::default_provider();
        // Said here, so that it does not depend on what other programs of the lab ask of the same library. The first one
        // resists a quantum computer and makes the first packet more than 1 KiB larger, as those of browsers are.
        provider.kx_groups = vec![kx_group::X25519MLKEM768, kx_group::X25519, kx_group::SECP256R1, kx_group::SECP384R1];
        let mut config = ClientConfig::builder_with_provider(Arc::new(provider))
            .with_safe_default_protocol_versions()
            .map_err(|problem| Failure::tls(&problem))?
            .with_root_certificates(trust.0.clone())
            .with_no_client_auth();
        config.alpn_protocols = offers.iter().map(|version| version.alpn().to_vec()).collect();
        let tickets = keeps_tickets.then(Arc::<Tickets>::default);
        config.resumption = match &tickets {
            Some(tickets) => Resumption::store(tickets.clone()),
            None => Resumption::disabled(),
        };
        Ok(Self { config: Arc::new(config), tickets })
    }

    /// One handshake over this connection.
    pub async fn handshake(&self, stream: TcpStream, host: &str) -> Result<(TlsStream<TcpStream>, Facts), Failure> {
        let name = ServerName::try_from(host.to_owned()).map_err(|_| Failure::new("a name that TLS does not take"))?;
        let connector = TlsConnector::from(self.config.clone());
        let start = Instant::now();
        let stream = connector.connect(name, stream).await.map_err(|problem| Failure::io(&problem))?;
        let took = start.elapsed();
        let session = stream.get_ref().1;
        let version = match session.protocol_version() {
            Some(ProtocolVersion::TLSv1_3) => "1.3",
            Some(ProtocolVersion::TLSv1_2) => "1.2",
            _ => "unknown",
        };
        let speaks = session.alpn_protocol().and_then(Version::from_alpn);
        let resumed = session.handshake_kind() == Some(HandshakeKind::Resumed);
        let group = session.negotiated_key_exchange_group().map(|group| format!("{:?}", group.name()));
        let group = group.unwrap_or_else(|| "none".to_owned());
        Ok((stream, Facts { took, resumed, version, group, speaks }))
    }

    /// Makes sure that there is a ticket for the next handshake. None of this is in the numbers.
    pub async fn prepare(&self, place: &Place) -> Result<(), Failure> {
        let Some(tickets) = &self.tickets else { return Ok(()) };
        if tickets.any() {
            return Ok(());
        }
        within(place.limit, async {
            let (stream, _) = tcp::connect(place.address, place.via.as_ref()).await?;
            let (mut stream, facts) = self.handshake(stream, &place.target.host).await?;
            // Tickets of TLS 1.3 come after the handshake, and many servers send them only with their first answer.
            let came = async {
                while !tickets.any() {
                    tickets.came.notified().await;
                }
            };
            let talk = async {
                match facts.speaks {
                    Some(version) => {
                        let mut session = http::open(stream, version).await?;
                        session.ask(&http::Ask::head(&place.target)).await?;
                        // Whatever else is on its way comes while the connection is open.
                        tokio::time::sleep(Duration::from_millis(500)).await;
                    }
                    None => {
                        let mut rest = [0; 1024];
                        while stream.read(&mut rest).await.map_err(|problem| Failure::io(&problem))? > 0 {}
                    }
                }
                Err(Failure::new("the server gives no ticket to come back with"))
            };
            tokio::select! {
                () = came => Ok(()),
                result = talk => if tickets.any() { Ok(()) } else { result },
            }
        })
        .await
        .map_err(|failure| match failure.0.as_str() {
            "timed out" => Failure::new("the server gives no ticket to come back with"),
            _ => failure,
        })
    }
}
