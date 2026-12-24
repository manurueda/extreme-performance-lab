//! How far a server is at this moment, from a few connections: for whoever measures something else, and wants to know how
//! the network was just before and just after it.
//!
//! ```
//! # tokio::runtime::Runtime::new().unwrap().block_on(async {
//! let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
//! let target = format!("http://{}", listener.local_addr().unwrap()).parse().unwrap();
//! let limit = std::time::Duration::from_secs(2);
//! let place = cc_net::near::find(&target, limit).await.unwrap();
//! assert_eq!(cc_net::near::look(&place, 3, limit).await.trips.len(), 3);
//! # });
//! ```

use crate::arm::Place;
use crate::dns;
use crate::failure::{Failure, within};
use crate::path::{BEFORE_RETRY, Way};
use crate::target::Target;
use crate::units::ms;
use std::net::SocketAddr;
use std::time::Duration;
use tokio::time::Instant;

/// What a few connections said.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Near {
    /// What each round trip took, in milliseconds and in their order. The jitter is [`crate::path::jitter`] of these.
    pub trips: Vec<f64>,
    /// How many tries got no answer.
    pub lost: u32,
    /// What went wrong with the last one of those.
    pub why: Option<Failure>,
}

/// Where the server is, in no more than this time: the address that the system would use first.
pub async fn find(target: &Target, limit: Duration) -> Result<Place, Failure> {
    let ip = match target.literal() {
        Some(ip) => ip,
        None => within(limit, dns::preferred(&target.host)).await?,
    };
    Ok(Place { target: target.clone(), address: SocketAddr::new(ip, target.port), via: None, limit: BEFORE_RETRY })
}

/// Opens so many connections, one after another, and closes them: no TLS, no HTTP, and nothing is sent. It ends when the
/// time is over, however many there were.
pub async fn look(place: &Place, tries: u32, limit: Duration) -> Near {
    let until = Instant::now() + limit;
    let mut near = Near::default();
    for _ in 0..tries {
        let left = until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        match Way::Tcp.once(&Place { limit: left.min(place.limit), ..place.clone() }).await {
            Ok(took) => near.trips.push(ms(took)),
            Err(failure) => {
                near.lost += 1;
                near.why = Some(failure);
            }
        }
    }
    near
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMIT: Duration = Duration::from_secs(20);

    async fn at(address: &str) -> Place {
        find(&address.parse().unwrap(), LIMIT).await.unwrap()
    }

    #[tokio::test]
    async fn whoever_answers_has_a_distance_and_whoever_says_no_too() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let open = look(&at(&address).await, 4, LIMIT).await;
        assert_eq!((open.trips.len(), open.lost, open.why), (4, 0, None));
        assert!(open.trips.iter().all(|trip| *trip > 0.0));
        drop(listener);
        assert_eq!(look(&at(&address).await, 4, LIMIT).await.trips.len(), 4);
    }

    #[tokio::test]
    async fn nobody_there_has_a_reason_and_no_number() {
        // No system lets anybody connect to all computers at once, so nothing leaves this one.
        let place = at("255.255.255.255:443").await;
        let nobody = look(&place, 3, LIMIT).await;
        assert_eq!((nobody.trips.len(), nobody.lost), (0, 3));
        assert!(nobody.why.is_some());
        assert_eq!(look(&place, 3, Duration::ZERO).await, Near::default());
    }
}
