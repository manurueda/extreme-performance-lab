//! One thing that is measured many times: which step, with whom, and through where.

use crate::dns::{self, Family, Resolver};
use crate::failure::{Failure, within};
use crate::http::{self, Ask, Reply, Session, Version};
use crate::path::{self, Way};
use crate::reach::{self, Interface};
use crate::route::{self, Seen};
use crate::target::Target;
use crate::units::ms;
use crate::upload::Load;
use crate::{tcp, tls};
use lab_core::Observed;
use lab_core::lab::Isp;
use lab_core::measure::{Measure, Unit};
use lab_core::private::Sealer;
use std::net::{IpAddr, SocketAddr};
use std::time::Duration;

/// A server at one of its addresses, and how to get there.
#[derive(Debug, Clone)]
pub struct Place {
    /// Who it is.
    pub target: Target,
    /// Where it is.
    pub address: SocketAddr,
    /// Through which interface, if it is not for the system to choose.
    pub via: Option<Interface>,
    /// How long to wait for each step.
    pub limit: Duration,
}

/// What one try does.
pub enum Step {
    /// Finds the addresses of a name.
    Dns {
        /// Who is asked.
        resolver: Resolver,
        /// Which name.
        host: String,
        /// Which kind of address.
        family: Family,
        /// Through which interface.
        via: Option<Interface>,
        /// How long to wait.
        limit: Duration,
    },
    /// Opens a connection.
    Tcp(Place),
    /// Opens a connection and makes the handshake of TLS.
    Tls {
        /// With whom.
        place: Place,
        /// Who makes the handshake. It has tickets if the handshake is to be resumed.
        client: tls::Client,
        /// Whether it is to be resumed.
        resume: bool,
    },
    /// Asks for a page.
    Http {
        /// Whom.
        place: Place,
        /// Who makes the handshake. Without it, it goes in the clear.
        client: Option<tls::Client>,
        /// Which version of HTTP.
        version: Version,
        /// Whether to use a connection that has already served.
        reuse: bool,
        /// That connection.
        open: Option<Session>,
    },
    /// Sends something large.
    Upload {
        /// To whom.
        place: Place,
        /// Who makes the handshake. Without it, it goes in the clear.
        client: Option<tls::Client>,
        /// What.
        load: Load,
    },
    /// Goes there and back.
    Path {
        /// Where.
        place: Place,
        /// How.
        way: Way,
    },
    /// Asks every hop in between.
    Route {
        /// Until where.
        place: Place,
        /// What came back each time.
        seen: Seen,
        /// Who turns the addresses of the hops into fingerprints.
        sealer: Sealer,
    },
}

/// One thing that is measured many times, with what has been seen of it.
pub struct Arm {
    /// What has been seen.
    pub measure: Measure,
    /// What each try does.
    pub step: Step,
}

/// Where the lab is, and what is said of it in every measure.
#[derive(Debug, Clone, Default)]
pub struct Site {
    /// What its owner calls the place.
    pub name: Option<String>,
    /// Who gives the connection of each interface, as its owner calls them.
    pub isp: Isp,
}

impl Site {
    /// A measure with what all of them say: with whom, from where, through what, and which kind of address.
    pub fn measure(
        &self,
        probe: &str,
        host: &str,
        to: Option<IpAddr>,
        family: &str,
        via: Option<&Interface>,
    ) -> Measure {
        let mut measure = Measure::new(probe)
            .label("host", host)
            .label("site", self.name.as_deref().unwrap_or("unknown"))
            .label("family", family);
        let way = match (via, to) {
            (Some(interface), _) => Observed::Known(interface.clone()),
            (None, Some(to)) => reach::toward(to),
            (None, None) => Observed::unknown("the system chooses whom to ask, and does not say through where"),
        };
        match way {
            Observed::Known(way) | Observed::Estimated { value: way, .. } => {
                if !self.isp.is_empty() {
                    let isp = self.isp.of(&way.name, way.kind.as_str()).unwrap_or("unknown");
                    measure = measure.label("isp", isp);
                }
                measure = measure.label("network", way.kind.as_str()).label("interface", way.name);
            }
            Observed::Unknown(why) => {
                measure = measure.label("network", "unknown");
                measure.notes.push(format!("network: {why}"));
            }
        }
        if to.is_some_and(|to| !to.is_loopback()) {
            measure.notes.push(crate::DOOR.to_owned());
            let proxies = ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy"];
            if proxies.iter().any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty())) {
                measure.notes.push("there is a proxy in the environment, and this goes without it".to_owned());
            }
        }
        measure
    }
}

impl Step {
    /// The name of its probe.
    pub fn probe(&self) -> &'static str {
        match self {
            Self::Dns { .. } => "net.dns",
            Self::Tcp(_) => "net.tcp",
            Self::Tls { .. } => "net.tls",
            Self::Http { .. } => "net.http",
            Self::Upload { .. } => "net.upload",
            Self::Path { .. } => "net.path",
            Self::Route { .. } => "net.route",
        }
    }

    /// The number that says how good it is, when only one is looked at.
    pub fn main_metric(&self) -> &'static str {
        match self {
            Self::Dns { .. } => "resolve_ms",
            Self::Tcp(_) => "connect_ms",
            Self::Tls { .. } => "handshake_ms",
            Self::Http { .. } | Self::Upload { .. } => "total_ms",
            Self::Path { .. } | Self::Route { .. } => "rtt_ms",
        }
    }
}

impl Arm {
    /// With the labels that every measure has, and those that its step gives it.
    pub fn new(step: Step, site: &Site) -> Self {
        let measure = match &step {
            Step::Dns { resolver, host, family, via, .. } => {
                let to = match resolver {
                    Resolver::System => None,
                    Resolver::Server(server) => Some(server.ip()),
                };
                let mut measure = site.measure(step.probe(), host, to, family.as_str(), via.as_ref());
                measure.notes.retain(|note| note != crate::DOOR);
                if *resolver == Resolver::System {
                    let note = "the system may answer from what it remembers, and does not say when";
                    measure.notes.push(note.to_owned());
                }
                measure.label("resolver", resolver.to_string())
            }
            Step::Tcp(place) => site.place(step.probe(), place),
            Step::Tls { place, resume, .. } => {
                site.place(step.probe(), place).label("handshake", if *resume { "resumed" } else { "full" })
            }
            Step::Http { place, version, reuse, .. } => site
                .place(step.probe(), place)
                .label("http", version.as_str())
                .label("connection", if *reuse { "reused" } else { "new" })
                .label("page", place.target.page()),
            Step::Upload { place, load, .. } => site
                .place(step.probe(), place)
                .label("size", load.size.to_string())
                .label("encoding", if load.gzip { "gzip" } else { "identity" }),
            Step::Path { place, way } => site.place(step.probe(), place).label("with", way.as_str()),
            Step::Route { place, .. } => {
                let mut measure = site.place(step.probe(), place).label("with", route::WITH);
                // No packet goes to that port.
                measure.labels.remove("port");
                measure.notes.push(route::HOW.to_owned());
                measure
            }
        };
        Self { measure, step }
    }

    /// Tries once. What it finds goes in the measure, and its main number comes back if there is one.
    pub async fn once(&mut self) -> Option<f64> {
        match self.attempt().await {
            Ok(value) => Some(value),
            Err(failure) => {
                self.measure.failed(failure.0);
                None
            }
        }
    }

    /// Works out what only all the tries together say.
    pub fn finish(&mut self) {
        match &self.step {
            Step::Path { .. } => path::finish(&mut self.measure),
            Step::Route { seen, sealer, .. } => route::finish(&mut self.measure, seen, sealer),
            _ => {}
        }
    }

    async fn attempt(&mut self) -> Result<f64, Failure> {
        let measure = &mut self.measure;
        let main = self.step.main_metric();
        let value = match &mut self.step {
            Step::Dns { resolver, host, family, via, limit } => {
                let (answer, took) = dns::resolve(*resolver, host, *family, via.as_ref(), *limit).await?;
                measure.sample("addresses", Unit::Count, answer.addresses.len() as f64);
                if answer.over_tcp {
                    note(measure, "the answer did not fit in a packet, and came again over TCP");
                }
                if answer.strays > 0 {
                    note(measure, "packets came that did not answer the question; they were not used");
                }
                ms(took)
            }
            Step::Tcp(place) => ms(within(place.limit, tcp::connect(place.address, place.via.as_ref())).await?.1),
            Step::Tls { place, client, resume } => {
                if *resume {
                    client.prepare(place).await?;
                }
                let (stream, _) = within(place.limit, tcp::connect(place.address, place.via.as_ref())).await?;
                let (_stream, facts) = within(place.limit, client.handshake(stream, &place.target.host)).await?;
                if *resume && !facts.resumed {
                    return Err(Failure::new("the server did not take its own ticket"));
                }
                describe(measure, &facts);
                ms(facts.took)
            }
            Step::Http { place, client, version, reuse: false, .. } => {
                let (mut session, opened) = connect(place, client.as_ref(), Some(*version), measure).await?;
                let reply = within(place.limit, session.ask(&Ask::get(&place.target))).await?;
                opened.record(measure);
                answered(measure, &reply);
                ms(opened.took() + reply.whole)
            }
            Step::Http { place, client, version, open, .. } => {
                // Taken out, so that one that fails is not used again.
                let mut session = match open.take() {
                    Some(session) => session,
                    None => {
                        let (mut session, _) = connect(place, client.as_ref(), Some(*version), measure).await?;
                        within(place.limit, session.ask(&Ask::get(&place.target))).await?;
                        within(place.limit, session.ready()).await?;
                        session
                    }
                };
                let reply = within(place.limit, session.ask(&Ask::get(&place.target))).await?;
                if within(place.limit, session.ready()).await.is_ok() {
                    *open = Some(session);
                }
                answered(measure, &reply);
                ms(reply.whole)
            }
            Step::Upload { place, client, load } => {
                let body = load.write()?;
                let (mut session, opened) = connect(place, client.as_ref(), None, measure).await?;
                let ask = Ask::post(&place.target, body.bytes.clone(), load.gzip);
                let reply = within(place.limit, session.ask(&ask)).await?;
                opened.record(measure);
                measure.sample("serialise_ms", Unit::Ms, ms(body.serialising));
                measure.sample("body_bytes", Unit::Bytes, body.plain as f64);
                measure.sample("wire_bytes", Unit::Bytes, body.bytes.len() as f64);
                if load.gzip {
                    measure.sample("gzip_ms", Unit::Ms, ms(body.compressing));
                }
                measure.sample("upload_ms", Unit::Ms, ms(reply.first_byte));
                status(measure, &reply);
                ms(body.serialising + body.compressing + reply.first_byte)
            }
            Step::Path { place, way } => ms(way.once(place).await?),
            Step::Route { place, seen, .. } => {
                let walk = route::walk(place).await?;
                let took = walk.record(measure);
                seen.walks.push(walk);
                ms(took?)
            }
        };
        measure.sample(main, Unit::Ms, value);
        Ok(value)
    }
}

impl Site {
    fn place(&self, probe: &str, place: &Place) -> Measure {
        let ip = place.address.ip();
        self.measure(probe, &place.target.host, Some(ip), Family::of(ip).as_str(), place.via.as_ref())
            .label("port", place.address.port().to_string())
    }
}

/// How long it took to open a connection.
struct Opened {
    connecting: Duration,
    handshake: Option<Duration>,
}

impl Opened {
    fn took(&self) -> Duration {
        self.connecting + self.handshake.unwrap_or_default()
    }

    fn record(&self, measure: &mut Measure) {
        measure.sample("connect_ms", Unit::Ms, ms(self.connecting));
        if let Some(handshake) = self.handshake {
            measure.sample("handshake_ms", Unit::Ms, ms(handshake));
        }
    }
}

/// Opens a connection that speaks this version of HTTP, or whichever the server prefers.
async fn connect(
    place: &Place,
    client: Option<&tls::Client>,
    version: Option<Version>,
    measure: &mut Measure,
) -> Result<(Session, Opened), Failure> {
    let (stream, connecting) = within(place.limit, tcp::connect(place.address, place.via.as_ref())).await?;
    let Some(client) = client else {
        let session = within(place.limit, http::open(stream, version.unwrap_or(Version::One))).await?;
        return Ok((session, Opened { connecting, handshake: None }));
    };
    let (stream, facts) = within(place.limit, client.handshake(stream, &place.target.host)).await?;
    // A server that says nothing speaks the version that was there before anybody could say it.
    let speaks = facts.speaks.unwrap_or(Version::One);
    if version.is_some_and(|version| version != speaks) {
        return Err(Failure::new("it does not speak that version of HTTP"));
    }
    describe(measure, &facts);
    let session = within(place.limit, http::open(stream, speaks)).await?;
    Ok((session, Opened { connecting, handshake: Some(facts.took) }))
}

/// Writes down what a handshake agreed on, and says so if it is not always the same.
fn describe(measure: &mut Measure, facts: &tls::Facts) {
    let alpn = facts.speaks.map_or("none", Version::as_str);
    for (name, value) in [("tls", facts.version), ("group", facts.group.as_str()), ("alpn", alpn)] {
        match measure.labels.get(name) {
            Some(before) if before != value => {
                note(measure, &format!("{name} is not always the same: {value} was seen too"));
            }
            Some(_) => {}
            None => {
                measure.labels.insert(name.to_owned(), value.to_owned());
            }
        }
    }
}

fn answered(measure: &mut Measure, reply: &Reply) {
    measure.sample("ttfb_ms", Unit::Ms, ms(reply.first_byte));
    measure.sample("answer_bytes", Unit::Bytes, reply.bytes as f64);
    status(measure, reply);
}

/// Without a credential many servers say no, and they are as far as if they said yes.
fn status(measure: &mut Measure, reply: &Reply) {
    if !reply.status.is_success() {
        note(measure, &format!("the server answered with status {}", reply.status.as_u16()));
    }
}

/// Says something once.
fn note(measure: &mut Measure, text: &str) {
    if !measure.notes.iter().any(|note| note == text) {
        measure.notes.push(text.to_owned());
    }
}
