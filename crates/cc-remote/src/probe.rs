//! How far away another machine is: how long until it answers, a round trip, and how fast content gets there.

use crate::hosts::Host;
use crate::run::ms;
use crate::ssh::Ssh;
use anyhow::{Context, Result};
use lab_core::measure::{Measure, Unit};
use std::io::Read;
use std::time::{Duration, Instant};

/// How many round trips in each connection.
const TRIPS: u32 = 10;

/// Measures this many times. `name` is how the reports call the machine.
pub fn probe(ssh: &Ssh, name: &str, host: &Host, samples: u32, bytes: u64) -> Result<Vec<Measure>> {
    let new = |what: &str| Measure::new(format!("remote.{what}")).label("host", name);
    let (mut connect, mut trip) = (new("connect"), new("round_trip"));
    let mut send = new("send").label("bytes", bytes.to_string());
    // What cannot be made smaller on the way.
    let mut content = Vec::new();
    std::fs::File::open("/dev/urandom")?.take(bytes).read_to_end(&mut content).context("/dev/urandom")?;
    let script = format!(
        "say() {{ printf '%s %s\\n' \"$N\" \"$1\"; }}\nsay ready\ni=0\n\
         while [ $i -lt {TRIPS} ]; do IFS= read -r x; say \"$x\"; i=$((i + 1)); done\n\
         head -c {bytes} >/dev/null; say got\n"
    );
    for _ in 0..samples {
        let mut nobody = std::io::sink();
        let start = Instant::now();
        let mut once = || -> Result<()> {
            let mut talk = ssh.talk(host, &script, false)?;
            talk.wait_at_most(Duration::from_secs(60));
            talk.hear(&mut nobody)?;
            connect.sample("wall_ms", Unit::Ms, ms(start));
            for at in 0..TRIPS {
                let start = Instant::now();
                talk.send(format!("{at}\n").as_bytes())?;
                talk.hear(&mut nobody)?;
                trip.sample("wall_ms", Unit::Ms, ms(start));
            }
            let start = Instant::now();
            talk.send(&content)?;
            talk.hear(&mut nobody)?;
            let took = start.elapsed().as_secs_f64();
            send.sample("sent_bytes_per_s", Unit::BytesPerSecond, bytes as f64 / took);
            talk.goodbye().map(|_| ())
        };
        if let Err(why) = once() {
            // The reports travel, and call the machine by its name.
            connect.failed(format!("{why:#}").replace(&host.address, name));
        }
    }
    send.notes
        .push("from the first byte until the other side says that it has the last one: with a round trip".to_owned());
    Ok(vec![connect, trip, send])
}
