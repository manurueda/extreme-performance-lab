//! Which server somebody means.

use std::fmt;
use std::net::{IpAddr, SocketAddr};
use std::str::FromStr;

/// A server, and what to ask it for if somebody asks over HTTP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// Its name or its address, without brackets.
    pub host: String,
    /// Which port.
    pub port: u16,
    /// Whether it speaks TLS.
    pub secure: bool,
    /// The path and the query.
    pub path: String,
}

impl Target {
    /// Its address, if it was given one and not a name.
    pub fn literal(&self) -> Option<IpAddr> {
        self.host.parse().ok()
    }

    /// Its host as the header of HTTP wants it.
    pub fn authority(&self) -> String {
        let host = if self.host.contains(':') { format!("[{}]", self.host) } else { self.host.clone() };
        if self.port == if self.secure { 443 } else { 80 } { host } else { format!("{host}:{}", self.port) }
    }

    /// What to call the page that is asked for, without what comes after the question mark.
    pub fn page(&self) -> String {
        lab_core::private::scrub(self.path.split('?').next().unwrap_or("/"))
    }
}

impl fmt::Display for Target {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.host.contains(':') {
            write!(f, "[{}]:{}", self.host, self.port)
        } else {
            write!(f, "{}:{}", self.host, self.port)
        }
    }
}

impl FromStr for Target {
    type Err = String;

    /// `example.com`, `example.com:443`, `192.0.2.1`, `[2001:db8::1]:443` or `https://example.com/page`.
    fn from_str(text: &str) -> Result<Self, String> {
        if text.contains("://") {
            return from_address(text);
        }
        let plain = |host: String, port: u16| Self { host, port, secure: port != 80, path: "/".to_owned() };
        if let Ok(address) = text.trim_matches(['[', ']']).parse::<IpAddr>() {
            return Ok(plain(address.to_string(), 443));
        }
        if let Ok(address) = text.parse::<SocketAddr>() {
            return Ok(plain(address.ip().to_string(), address.port()));
        }
        let (host, port) = match text.rsplit_once(':') {
            Some((host, port)) => (host, port.parse().map_err(|_| format!("{port:?} is not a port"))?),
            None => (text, 443),
        };
        if port == 0 {
            return Err("nobody listens on port 0".to_owned());
        }
        Ok(plain(name(host)?, port))
    }
}

fn from_address(text: &str) -> Result<Target, String> {
    // The text itself is not in the errors: it may have a login in it.
    let uri: hyper::Uri = text.parse().map_err(|_| "this is not an address of the web".to_owned())?;
    let secure = match uri.scheme_str() {
        Some("https") => true,
        Some("http") => false,
        other => return Err(format!("{:?} is neither http nor https", other.unwrap_or_default())),
    };
    if uri.authority().is_some_and(|authority| authority.as_str().contains('@')) {
        return Err("there is a login in the address, and this program never sends a credential".to_owned());
    }
    let secret = |pair: &str| lab_core::private::names_a_secret(pair.split('=').next().unwrap_or_default());
    if uri.query().is_some_and(|query| query.split('&').any(secret)) {
        return Err(
            "there is something that looks like a secret in the address, and this program never sends one".into()
        );
    }
    let host = uri.host().unwrap_or_default().trim_matches(['[', ']']);
    let host = if host.parse::<IpAddr>().is_ok() { host.to_owned() } else { name(host)? };
    let port = uri.port_u16().unwrap_or(if secure { 443 } else { 80 });
    let path = uri.path_and_query().map_or("/", |path| path.as_str()).to_owned();
    Ok(Target { host, port, secure, path })
}

/// The name of a computer, in small letters and without the point at the end.
pub fn name(text: &str) -> Result<String, String> {
    let text = text.strip_suffix('.').unwrap_or(text).to_ascii_lowercase();
    let good = |label: &str| {
        (1..=63).contains(&label.len()) && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    };
    if text.len() > 253 || !text.split('.').all(good) {
        return Err(format!("{text:?} is not the name of a computer (one with other letters is written with xn--)"));
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(text: &str) -> Target {
        text.parse().unwrap_or_else(|problem| panic!("{text}: {problem}"))
    }

    #[test]
    fn every_way_to_write_a_server() {
        assert_eq!(target("Example.com.").to_string(), "example.com:443");
        assert_eq!(target("example.com:80").authority(), "example.com");
        assert_eq!(target("[::1]:8443").to_string(), "[::1]:8443");
        assert_eq!(target("::1").to_string(), "[::1]:443");
        assert_eq!(target("127.0.0.1:9").literal(), Some(IpAddr::from([127, 0, 0, 1])));
        let page = target("http://localhost:8080/v1/x?beta=true");
        assert_eq!((page.secure, page.port, page.path.as_str()), (false, 8080, "/v1/x?beta=true"));
        assert_eq!((page.authority().as_str(), page.page().as_str()), ("localhost:8080", "/v1/x"));
        assert_eq!(target("https://[::1]/").authority(), "[::1]");
    }

    #[test]
    fn a_credential_does_not_even_get_in() {
        for wrong in ["https://me:word@example.com/", "https://example.com/?a=1&api_key=x", "https://x.org/?TOKEN=1"] {
            let problem = wrong.parse::<Target>().unwrap_err();
            assert!(problem.contains("never sends"), "{problem}");
            assert!(!problem.contains("word"), "{problem}");
        }
    }

    #[test]
    fn what_is_not_a_server_is_refused() {
        for wrong in ["", "a b", "example.com:http", "example.com:0", "ftp://example.com", "a..b", "ñ.es", "x:99999"] {
            assert!(wrong.parse::<Target>().is_err(), "{wrong}");
        }
        assert!(name(&"a".repeat(64)).is_err());
        assert!(name(&["abcdefgh"; 40].join(".")).is_err());
    }
}
