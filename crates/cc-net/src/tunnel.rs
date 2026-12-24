//! A way out for a program that cannot choose one.
//!
//! A computer sends everything through one interface, so whole requests of Claude Code cannot take turns between two of
//! them. But like most programs it takes a proxy from `HTTPS_PROXY`: it asks it for a server by its name, with `CONNECT`,
//! and from then on it speaks TLS with that server and nobody else. This is such a proxy. Its door is on this computer
//! only, it goes only to the servers that were said, and it neither opens nor keeps what goes through.

use crate::dns::{self, Family, Resolver};
use crate::failure::{Failure, within};
use crate::reach::Interface;
use crate::target::Target;
use crate::tcp;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _, copy_bidirectional};
use tokio::net::{TcpListener, TcpStream};

/// The question has only to say a server. More than this is something else.
const LONGEST: usize = 16 << 10;

/// Where it goes, and through what.
#[derive(Debug)]
pub struct Tunnel {
    /// The only servers that it goes to.
    pub servers: Vec<Target>,
    /// The interface to go out through, or whichever the system takes.
    pub via: Option<Interface>,
    /// How long to wait for the question, and for the server.
    pub limit: Duration,
}

impl Tunnel {
    /// Takes whoever comes, for as long as somebody waits for this.
    pub async fn serve(self, listener: TcpListener) {
        let tunnel = Arc::new(self);
        loop {
            match listener.accept().await {
                Ok((client, _)) => {
                    let tunnel = tunnel.clone();
                    // One that breaks is a matter of the two that were talking.
                    tokio::spawn(async move { _ = tunnel.carry(client).await });
                }
                // Too many open files, most of the time. Some will be closed soon.
                Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
            }
        }
    }

    async fn carry(&self, mut client: TcpStream) -> std::io::Result<()> {
        client.set_nodelay(true)?;
        let Ok((head, early)) = within(self.limit, question(&mut client)).await else { return Ok(()) };
        let mut server = match self.reach(&head).await {
            Ok(server) => server,
            Err((code, why)) => {
                return client
                    .write_all(format!("HTTP/1.1 {code}\r\nContent-Length: 0\r\nX-Why: {why}\r\n\r\n").as_bytes())
                    .await;
            }
        };
        client.write_all(b"HTTP/1.1 200 Connection established\r\n\r\n").await?;
        server.write_all(&early).await?;
        copy_bidirectional(&mut client, &mut server).await.map(|_| ())
    }

    /// A connection to the server that these headers ask for, or how to say no.
    async fn reach(&self, head: &str) -> Result<TcpStream, (&'static str, String)> {
        let mut words = head.lines().next().unwrap_or_default().split(' ');
        let (Some("CONNECT"), Some(to)) = (words.next(), words.next()) else {
            return Err((
                "405 Method Not Allowed",
                "this only carries TLS, and somebody has to ask for it with CONNECT".into(),
            ));
        };
        let to = to.parse::<Target>().map_err(|why| ("400 Bad Request", why))?;
        if !self.servers.iter().any(|one| (&one.host, one.port) == (&to.host, to.port)) {
            return Err(("403 Forbidden", format!("nobody said that it could go to {to}")));
        }
        self.connect(&to).await.map_err(|failure| ("502 Bad Gateway", failure.0))
    }

    async fn connect(&self, to: &Target) -> Result<TcpStream, Failure> {
        let open = async |ip: IpAddr| {
            let to = SocketAddr::new(ip, to.port);
            within(self.limit, tcp::connect(to, self.via.as_ref())).await.map(|(stream, _)| stream)
        };
        if let Some(ip) = to.literal() {
            return open(ip).await;
        }
        match open(within(self.limit, dns::preferred(&to.host)).await?).await {
            Ok(stream) => Ok(stream),
            // The system prefers an address for its own way out, and this one may have no IPv6.
            Err(failure) => {
                let (old, _) = dns::resolve(Resolver::System, &to.host, Family::V4, None, self.limit)
                    .await
                    .map_err(|_| failure)?;
                open(old.addresses[0]).await
            }
        }
    }
}

/// The headers, and what came right after them.
async fn question(client: &mut TcpStream) -> Result<(String, Vec<u8>), Failure> {
    let mut head = Vec::new();
    loop {
        if client.read_buf(&mut head).await.map_err(|problem| Failure::io(&problem))? == 0 {
            return Err(Failure::new("it hung up"));
        }
        if let Some(end) = head.windows(4).position(|four| four == b"\r\n\r\n") {
            let early = head.split_off(end + 4);
            return Ok((String::from_utf8_lossy(&head).into_owned(), early));
        }
        if head.len() > LONGEST {
            return Err(Failure::new("a question without an end"));
        }
    }
}
