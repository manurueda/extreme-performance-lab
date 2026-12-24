//! With the `traceroute` of the system. On a Mac only root hears what the hops say, and that program may.

use super::{Walk, Walker, output};
use crate::arm::Place;
use crate::failure::Failure;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::Command;

/// What the packets are.
pub const WITH: &str = "icmp";

/// How they are made.
pub const HOW: &str = "with the traceroute of the system, which sends echoes and waits two seconds for each hop";

/// The longest that a walk may take: two seconds for each hop, and some to begin and to end.
const LIMIT: Duration = Duration::from_secs(70);

/// The most that is read of its answer.
const LARGEST: u64 = 64 << 10;

/// Asks every hop once.
pub async fn walk(place: &Place) -> Result<Walk, Failure> {
    let server = place.address.ip();
    if server.is_ipv6() && place.via.is_some() {
        return Err(Failure::new("the traceroute6 of the system cannot be told through which interface"));
    }
    let program = if server.is_ipv6() { "/usr/sbin/traceroute6" } else { "/usr/sbin/traceroute" };
    let mut command = Command::new(program);
    command.args(output::arguments(place.via.as_ref().map(|via| via.name.as_str()))).arg(server.to_string());
    command.env_clear().stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).kill_on_drop(true);
    let mut child = command.spawn().map_err(|problem| Failure::new(format!("{program} does not start: {problem}")))?;
    let Some(out) = child.stdout.take() else { return Err(Failure::new("traceroute has no output")) };
    let reading = async move {
        let mut lines = BufReader::new(out.take(LARGEST)).lines();
        let mut walker = Walker::default();
        while let Some(text) = lines.next_line().await.map_err(|problem| Failure::io(&problem))? {
            let Some((number, hop, end)) = output::line(&text, server) else { continue };
            if number != walker.next() {
                return Err(Failure::new("what traceroute says has holes"));
            }
            if let Some(walk) = walker.add(hop, end) {
                return Ok(walk);
            }
        }
        Err(Failure::new("traceroute ended before it said where the way ends"))
    };
    let found = tokio::time::timeout(LIMIT, reading).await.unwrap_or_else(|_| Err(Failure::timed_out()));
    // Nobody reads any more, so it ends at its next word even if the system does not let us end it.
    let _ = child.start_kill();
    let _ = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
    found
}
