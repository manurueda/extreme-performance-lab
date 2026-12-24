//! What somebody can ask for.

use crate::arm::{Arm, Place, Site, Step};
use crate::dns::{self, Family, Resolver};
use crate::failure::{Failure, within};
use crate::http::Version;
use crate::path::{Way, With};
use crate::plan::{self, Outcome, Plan};
use crate::reach::{self, Interface};
use crate::route::{self, Seen};
use crate::stream::{self, Script};
use crate::target::{self, Target};
use crate::tls::{Client, Trust};
use crate::tunnel::Tunnel;
use crate::units::{Dice, duration, median, size};
use crate::upload::{Load, Sink};
use crate::watch;
use anyhow::Context as _;
use clap::{Args, Parser, Subcommand, ValueEnum};
use lab_core::Observed;
use lab_core::lab::Lab;
use lab_core::measure::Measure;
use lab_core::private::Sealer;
use std::io::IsTerminal;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::process::ExitCode;
use std::time::Duration;

/// Measures what is between this computer and a server. It never sends a credential.
#[derive(Debug, Parser)]
#[command(name = "cc-net", version, propagate_version = true)]
pub struct Cli {
    /// Answer in JSON. What measures always does.
    #[arg(long, global = true)]
    json: bool,
    /// The folder of the lab.
    #[arg(long, global = true, value_name = "FOLDER")]
    lab: Option<PathBuf>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Say how this computer reaches the network: which interface, what it is, and the default route
    How,
    /// Measure one thing, and print a line of JSON for each server, resolver or interface
    #[command(subcommand)]
    Probe(Probe),
    /// Measure servers, resolvers or interfaces against each other, taking turns in a drawn order
    Compare(Compare),
    /// Measure the way to a server for a long time, a line for each interval, and mark when the network changes
    Watch(Watch),
    /// Run a program that goes out through the interface that you say, by means of `HTTPS_PROXY`
    Tunnel(TunnelArgs),
}

#[derive(Debug, Subcommand)]
enum Probe {
    /// Turning a name into addresses, with the system and with the servers that you give
    Dns(Network),
    /// Opening a connection
    Tcp(Network),
    /// The handshake of TLS, whole and with a ticket
    Tls(Network),
    /// Asking for a page, over a new connection and over one that was used, with HTTP/1.1 and HTTP/2
    Http(Network),
    /// Many small round trips over time: distance, jitter, loss and stability
    Path(PathArgs),
    /// Every hop to a server: how long each one takes, where they stop answering, and a fingerprint of the way
    #[command(mut_arg("rounds", |arg| arg.default_value("3")))]
    Route(RouteArgs),
    /// Events like those of an answer, from a server on this computer: writing, reading, gathering and gaps
    Stream(StreamArgs),
    /// Sending requests of several sizes, compressed and not, to a server on this computer or to yours
    Upload(UploadArgs),
}

/// Which kind of address to use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum FamilyChoice {
    /// The one that the system prefers.
    Auto,
    Ipv4,
    Ipv6,
    /// Both, taking turns.
    Both,
}

/// How to get to a server.
#[derive(Debug, Args)]
struct Route {
    /// Who turns names into addresses: `system`, or the address of a server. Several take turns
    #[arg(long = "resolver", value_name = "ADDRESS", default_value = "system")]
    resolvers: Vec<Resolver>,
    /// Go out through this interface. Several take turns
    #[arg(long = "interface", value_name = "NAME")]
    interfaces: Vec<String>,
    /// Which kind of address
    #[arg(long, value_enum, default_value = "auto")]
    family: FamilyChoice,
    /// How long to wait for each step
    #[arg(long, value_parser = duration, default_value = "5s")]
    timeout: Duration,
    /// Trust the certificates of this file too (PEM)
    #[arg(long, value_name = "FILE")]
    ca: Option<PathBuf>,
    /// What to call the place where this computer is. Without it, what lab.toml says
    #[arg(long)]
    site: Option<String>,
}

#[derive(Debug, Args)]
struct Network {
    /// The servers: example.com, example.com:443 or `https://example.com/page`
    #[arg(required = true)]
    targets: Vec<Target>,
    /// How many tries of each
    #[arg(long, default_value_t = 20, value_parser = clap::value_parser!(u32).range(1..=100_000))]
    rounds: u32,
    /// The time between a round and the next
    #[arg(long, value_parser = duration, default_value = "200ms")]
    every: Duration,
    /// What the order of each round is drawn from, to draw the same again
    #[arg(long)]
    seed: Option<u64>,
    #[command(flatten)]
    way: Route,
}

#[derive(Debug, Args)]
struct TunnelArgs {
    /// The servers that it may go to, and no others
    #[arg(required = true)]
    servers: Vec<Target>,
    /// Go out through this interface. Without it, through whichever the system takes
    #[arg(long, value_name = "NAME")]
    interface: Option<String>,
    /// Where to listen on this computer. Without it, any that is free
    #[arg(long, default_value_t = 0)]
    port: u16,
    /// How long to wait for a server
    #[arg(long, value_parser = duration, default_value = "10s")]
    timeout: Duration,
    /// The program, and its arguments. It ends as the program does. Without one, it says its address and goes on until
    /// somebody stops it
    #[arg(last = true, value_name = "PROGRAM")]
    program: Vec<String>,
}

#[derive(Debug, Args)]
struct PathArgs {
    /// Echoes, connections, or whichever works
    #[arg(long, value_enum, default_value = "auto")]
    with: With,
    #[command(flatten)]
    network: Network,
}

#[derive(Debug, Args)]
struct RouteArgs {
    /// Show the addresses of the hops on the screen. They say where this computer is, and no record has them
    #[arg(long)]
    addresses: bool,
    #[command(flatten)]
    network: Network,
}

#[derive(Debug, Args)]
struct StreamArgs {
    /// How many pieces of text in each answer
    #[arg(long, default_value_t = 200, value_parser = clap::value_parser!(u32).range(1..=1_000_000))]
    events: u32,
    /// How many bytes of text in each piece. Several are used in turn
    #[arg(long, value_parser = size, value_delimiter = ',', default_value = "4,16,40")]
    bytes: Vec<usize>,
    /// How long to wait before each piece. Several are used in turn
    #[arg(long, value_parser = duration, value_delimiter = ',', default_value = "10ms")]
    gap: Vec<Duration>,
    /// How long the server gathers events, in the answers that gather them. 0 leaves those out
    #[arg(long, value_parser = duration, default_value = "50ms")]
    gather: Duration,
    /// How many answers of each
    #[arg(long, default_value_t = 3, value_parser = clap::value_parser!(u32).range(1..=10_000))]
    rounds: u32,
    /// What the order of each round is drawn from
    #[arg(long)]
    seed: Option<u64>,
    /// What to call the place where this computer is
    #[arg(long)]
    site: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Gzip {
    No,
    Yes,
    Both,
}

#[derive(Debug, Args)]
struct UploadArgs {
    /// Where to send them. Without it, to a server on this computer that takes everything
    target: Option<Target>,
    /// About how many bytes of JSON in each request
    #[arg(long, value_parser = size, value_delimiter = ',', default_value = "10k,100k,1m")]
    sizes: Vec<usize>,
    /// Whether to compress them
    #[arg(long, value_enum, default_value = "both")]
    gzip: Gzip,
    /// How many tries of each
    #[arg(long, default_value_t = 10, value_parser = clap::value_parser!(u32).range(1..=100_000))]
    rounds: u32,
    /// The time between a round and the next
    #[arg(long, value_parser = duration, default_value = "200ms")]
    every: Duration,
    /// What the order of each round is drawn from
    #[arg(long)]
    seed: Option<u64>,
    #[command(flatten)]
    way: Route,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
enum What {
    Dns,
    Tcp,
    Tls,
    Http,
    Path,
    Route,
}

#[derive(Debug, Args)]
struct Compare {
    /// What to compare them by
    #[arg(long, value_enum, default_value = "tcp")]
    what: What,
    #[command(flatten)]
    network: Network,
}

#[derive(Debug, Args)]
struct Watch {
    /// The servers
    #[arg(required = true)]
    targets: Vec<Target>,
    /// The time between a line and the next
    #[arg(long, value_parser = duration, default_value = "10s")]
    every: Duration,
    /// For how long. Without it, until Ctrl-C
    #[arg(long = "for", value_parser = duration, value_name = "TIME")]
    time: Option<Duration>,
    /// How many round trips for each line
    #[arg(long, default_value_t = 10, value_parser = clap::value_parser!(u32).range(1..=10_000))]
    tries: u32,
    /// Echoes, connections, or whichever works
    #[arg(long, value_enum, default_value = "auto")]
    with: With,
    /// Add the lines to this file too
    #[arg(long, value_name = "FILE")]
    out: Option<PathBuf>,
    #[command(flatten)]
    way: Route,
}

/// What is done with what was measured.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Then {
    Show,
    /// With the addresses of the hops, on the screen alone.
    ShowAddresses,
    Compare,
}

type Stop = Pin<Box<dyn Future<Output = ()>>>;

/// Does what was asked, and says how the program ends.
pub fn run(cli: Cli) -> anyhow::Result<ExitCode> {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
    let result = runtime.block_on(async {
        let mut stop: Stop = Box::pin(async {
            // If the system does not tell us, Ctrl-C ends the program as it always does.
            if tokio::signal::ctrl_c().await.is_err() {
                std::future::pending::<()>().await;
            }
        });
        // The first look at it is what makes the system tell us.
        std::future::poll_fn(|context| {
            let _ = stop.as_mut().poll(context);
            std::task::Poll::Ready(())
        })
        .await;
        command(cli, &mut stop).await
    });
    // The system may still be looking for a name that we gave up on, and nobody waits for it.
    runtime.shutdown_background();
    result
}

async fn command(cli: Cli, stop: &mut Stop) -> anyhow::Result<ExitCode> {
    let lab = cli.lab.as_deref();
    let site = |said: Option<String>| watch::site(said, lab);
    match cli.command {
        Command::How => how(cli.json),
        Command::Probe(Probe::Dns(network)) => probe(What::Dns, With::Auto, network, Then::Show, lab, stop).await,
        Command::Probe(Probe::Tcp(network)) => probe(What::Tcp, With::Auto, network, Then::Show, lab, stop).await,
        Command::Probe(Probe::Tls(network)) => probe(What::Tls, With::Auto, network, Then::Show, lab, stop).await,
        Command::Probe(Probe::Http(network)) => probe(What::Http, With::Auto, network, Then::Show, lab, stop).await,
        Command::Probe(Probe::Path(path)) => probe(What::Path, path.with, path.network, Then::Show, lab, stop).await,
        Command::Probe(Probe::Route(args)) => {
            // Whatever is not a screen may be a file that somebody keeps.
            let screen = std::io::stderr().is_terminal();
            if args.addresses && !screen {
                eprintln!(
                    "The addresses of the hops are only for a screen, and this is none: here are their fingerprints."
                );
            }
            let then = if args.addresses && screen { Then::ShowAddresses } else { Then::Show };
            probe(What::Route, With::Auto, args.network, then, lab, stop).await
        }
        Command::Compare(compare) => probe(compare.what, With::Auto, compare.network, Then::Compare, lab, stop).await,
        Command::Probe(Probe::Stream(args)) => {
            anyhow::ensure!(args.bytes.iter().all(|size| *size <= 1 << 20), "an event of more than 1 MiB is too much");
            let script = |gather| Script {
                events: args.events as usize,
                sizes: args.bytes.clone(),
                gaps: args.gap.clone(),
                gather,
            };
            let mut scripts = vec![script(None)];
            if !args.gather.is_zero() {
                scripts.push(script(Some(args.gather)));
            }
            let seed = args.seed.unwrap_or_else(Dice::any_seed);
            let (measures, stopped) = stream::run(&scripts, args.rounds, seed, &site(args.site)?, stop).await;
            show(&measures, "event_gap_ms")?;
            Ok(ending(&measures, stopped))
        }
        Command::Probe(Probe::Upload(args)) => {
            let site = site(args.way.site.clone())?;
            upload(args, &site, stop).await
        }
        Command::Watch(args) => {
            let site = site(args.way.site.clone())?;
            watch_all(args, &site, stop).await
        }
        Command::Tunnel(args) => tunnel(args, stop).await,
    }
}

async fn tunnel(args: TunnelArgs, stop: &mut Stop) -> anyhow::Result<ExitCode> {
    let via = args.interface.as_deref().map(Interface::named).transpose().map_err(anyhow::Error::msg)?;
    let listener = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, args.port)).await?;
    let address = format!("http://{}", listener.local_addr()?);
    let serve = Tunnel { servers: args.servers, via, limit: args.timeout }.serve(listener);
    let Some((program, arguments)) = args.program.split_first() else {
        println!("{address}");
        tokio::select! {
            () = serve => {}
            () = stop => {}
        }
        return Ok(ExitCode::SUCCESS);
    };
    let mut child = tokio::process::Command::new(program)
        .args(arguments)
        .envs([("HTTPS_PROXY", &address), ("https_proxy", &address)])
        // One that was there for some servers would take them out of here.
        .env_remove("NO_PROXY")
        .env_remove("no_proxy")
        .spawn()
        .with_context(|| format!("{program} does not start"))?;
    // Ctrl-C goes to the program too, and it is the program that says how this ends.
    let ended = tokio::select! {
        ended = child.wait() => ended?,
        () = serve => anyhow::bail!("nobody listens any more"),
    };
    let signal = std::os::unix::process::ExitStatusExt::signal(&ended).map(|signal| 128 + signal);
    let code = ended.code().or(signal).and_then(|code| u8::try_from(code).ok());
    Ok(ExitCode::from(code.unwrap_or(1)))
}

fn how(json: bool) -> anyhow::Result<ExitCode> {
    let reach = reach::now();
    if json {
        println!("{}", serde_json::to_string(&reach)?);
        return Ok(ExitCode::SUCCESS);
    }
    for (family, route) in [("ipv4", &reach.ipv4), ("ipv6", &reach.ipv6)] {
        match route {
            Observed::Known(route) | Observed::Estimated { value: route, .. } => {
                let to = route.gateway.as_ref().map_or(String::new(), |gateway| format!(", to {gateway}"));
                println!("{family}: {} ({}){to}", route.interface.kind.as_str(), route.interface.name);
                if route.interface.kind == reach::Kind::Vpn {
                    println!("      a tunnel: what carries it is behind, and is not seen from here");
                }
            }
            Observed::Unknown(why) => println!("{family}: unknown: {why}"),
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// Every way to get to every server, and what is said of those that cannot be found.
async fn places(
    targets: &[Target],
    way: &Route,
    probe: &str,
    site: &Site,
) -> anyhow::Result<(Vec<(Place, Resolver)>, Vec<Measure>)> {
    let interfaces = interfaces(way)?;
    let (mut places, mut lost) = (Vec::new(), Vec::new());
    for target in targets {
        for resolver in &way.resolvers {
            for via in &interfaces {
                for family in families(way.family) {
                    match address(target, *resolver, *family, via.as_ref(), way.timeout).await {
                        Ok(ip) => {
                            let address = SocketAddr::new(ip, target.port);
                            let place = Place { target: target.clone(), address, via: via.clone(), limit: way.timeout };
                            places.push((place, *resolver));
                        }
                        Err(failure) => {
                            let family = family.map_or("unknown", Family::as_str);
                            let mut measure = site.measure(probe, &target.host, None, family, via.as_ref());
                            measure.notes.clear();
                            measure = measure.label("port", target.port.to_string());
                            measure = measure.label("resolver", resolver.to_string());
                            measure.failed(failure.0);
                            lost.push(measure);
                        }
                    }
                }
            }
        }
    }
    Ok((places, lost))
}

fn interfaces(way: &Route) -> anyhow::Result<Vec<Option<Interface>>> {
    if way.interfaces.is_empty() {
        return Ok(vec![None]);
    }
    way.interfaces.iter().map(|name| Interface::named(name).map(Some).map_err(anyhow::Error::msg)).collect()
}

fn families(choice: FamilyChoice) -> &'static [Option<Family>] {
    match choice {
        FamilyChoice::Auto => &[None],
        FamilyChoice::Ipv4 => &[Some(Family::V4)],
        FamilyChoice::Ipv6 => &[Some(Family::V6)],
        FamilyChoice::Both => &[Some(Family::V4), Some(Family::V6)],
    }
}

/// Where a server is: at the first address that we are given.
async fn address(
    target: &Target,
    resolver: Resolver,
    family: Option<Family>,
    via: Option<&Interface>,
    limit: Duration,
) -> Result<IpAddr, Failure> {
    if let Some(ip) = target.literal() {
        return match family {
            Some(family) if family != Family::of(ip) => Err(Failure::new("this address is not of that family")),
            _ => Ok(ip),
        };
    }
    let first = async |family| {
        dns::resolve(resolver, &target.host, family, via, limit).await.map(|(answer, _)| answer.addresses[0])
    };
    match (family, resolver) {
        (Some(family), _) => first(family).await,
        // The system gives them in the order in which it would use them.
        (None, Resolver::System) => within(limit, dns::preferred(&target.host)).await,
        (None, Resolver::Server(_)) => match first(Family::V4).await {
            Ok(ip) => Ok(ip),
            Err(_) => first(Family::V6).await,
        },
    }
}

fn clients(
    target: &Target,
    trust: Option<&Trust>,
    versions: &[Version],
    tickets: bool,
) -> Result<Option<Client>, Failure> {
    match trust.filter(|_| target.secure) {
        Some(trust) => Client::new(trust, versions, tickets).map(Some),
        None => Ok(None),
    }
}

async fn probe(
    what: What,
    with: With,
    network: Network,
    then: Then,
    lab: Option<&Path>,
    stop: &mut Stop,
) -> anyhow::Result<ExitCode> {
    let site = watch::site(network.way.site.clone(), lab)?;
    let compares = then == Then::Compare;
    let sealer = if what == What::Route { Some(Lab::find(lab)?.sealer()?) } else { None };
    let targets = network.targets.clone();
    let work = async {
        match what {
            What::Dns => names(&targets, &network.way, &site),
            _ => arms(what, with, &targets, &network.way, compares, &site, sealer).await,
        }
    };
    let (mut arms, lost) = tokio::select! {
        made = work => made?,
        () = &mut *stop => return Ok(ExitCode::from(130)),
    };
    if compares && arms.len() < 2 {
        for measure in &lost {
            measure.print()?;
        }
        anyhow::bail!(
            "there are not two things to compare: give more servers, --resolver, --interface or --family both"
        );
    }
    let seed = network.seed.unwrap_or_else(Dice::any_seed);
    eprintln!("seed {seed}");
    let outcome = plan::run(&mut arms, Plan { rounds: network.rounds, every: network.every, seed }, stop).await;
    Ok(finish(&arms, lost, &outcome, then)?)
}

/// Prints everything, and says how the program ends.
fn finish(arms: &[Arm], lost: Vec<Measure>, outcome: &Outcome, then: Then) -> std::io::Result<ExitCode> {
    let main = arms.first().map_or("", |arm| arm.step.main_metric());
    let mut measures: Vec<_> = arms.iter().map(|arm| arm.measure.clone()).collect();
    measures.extend(lost);
    show(&measures, main)?;
    if then == Then::Compare {
        show(&plan::differences(arms, outcome), "difference_ms")?;
        eprintln!("Differences are with the first line, round by round. Whether one is real is for cc-report to say.");
    } else {
        for arm in arms {
            let Step::Route { seen, sealer, .. } = &arm.step else { continue };
            let hops = route::hops(&arm.measure, seen, sealer);
            for line in &hops {
                line.print()?;
            }
            // With several, each one says whose it is.
            eprintln!("The hops to {}, {}:", arm.measure.labels["host"], arm.measure.labels["family"]);
            for line in route::drawing(&hops, seen, then == Then::ShowAddresses) {
                eprintln!("    {line}");
            }
        }
    }
    Ok(ending(&measures, outcome.stopped))
}

fn names(targets: &[Target], way: &Route, site: &Site) -> anyhow::Result<(Vec<Arm>, Vec<Measure>)> {
    let mut arms = Vec::new();
    let interfaces = interfaces(way)?;
    for target in targets {
        let host = target::name(&target.host).map_err(anyhow::Error::msg)?;
        anyhow::ensure!(target.literal().is_none(), "{host} is an address already, and there is nothing to find out");
        for resolver in &way.resolvers {
            for via in &interfaces {
                for family in families(way.family) {
                    let step = Step::Dns {
                        resolver: *resolver,
                        host: host.clone(),
                        family: family.unwrap_or(Family::V4),
                        via: via.clone(),
                        limit: way.timeout,
                    };
                    arms.push(Arm::new(step, site));
                }
            }
        }
    }
    Ok((arms, Vec::new()))
}

async fn arms(
    what: What,
    with: With,
    targets: &[Target],
    way: &Route,
    compares: bool,
    site: &Site,
    sealer: Option<Sealer>,
) -> anyhow::Result<(Vec<Arm>, Vec<Measure>)> {
    let name = match what {
        What::Dns => "net.dns",
        What::Tcp => "net.tcp",
        What::Tls => "net.tls",
        What::Http => "net.http",
        What::Path => "net.path",
        What::Route => "net.route",
    };
    let secure = targets.iter().any(|target| target.secure);
    let trust = match what {
        What::Tls => Some(Trust::load(way.ca.as_deref())?),
        What::Http if secure => Some(Trust::load(way.ca.as_deref())?),
        _ => None,
    };
    let (places, mut lost) = places(targets, way, name, site).await?;
    let mut arms = Vec::new();
    for (place, resolver) in places {
        let before = arms.len();
        match what {
            What::Dns | What::Tcp => arms.push(Arm::new(Step::Tcp(place), site)),
            What::Tls => {
                let trust = trust.as_ref().expect("it is read above for this");
                let offers = [Version::Two, Version::One];
                // When servers are compared, one kind of handshake is enough: the one that everybody can make.
                for resume in if compares { &[false][..] } else { &[false, true] } {
                    let client = Client::new(trust, &offers, *resume)?;
                    arms.push(Arm::new(Step::Tls { place: place.clone(), client, resume: *resume }, site));
                }
            }
            What::Http => {
                // Without TLS nobody can say that they speak HTTP/2, so it is not tried.
                let versions = if place.target.secure { &[Version::One, Version::Two][..] } else { &[Version::One] };
                let offers: Vec<(Version, Vec<Version>)> = if compares {
                    vec![(if place.target.secure { Version::Two } else { Version::One }, versions.to_vec())]
                } else {
                    versions.iter().map(|version| (*version, vec![*version])).collect()
                };
                for (version, offers) in offers {
                    for reuse in [false, true] {
                        let client = clients(&place.target, trust.as_ref(), &offers, false)?;
                        let place = place.clone();
                        arms.push(Arm::new(Step::Http { place, client, version, reuse, open: None }, site));
                    }
                }
            }
            What::Route => {
                let sealer = sealer.clone().expect("it is opened for this");
                arms.push(Arm::new(Step::Route { place, seen: Seen::default(), sealer }, site));
            }
            What::Path => match Way::choose(with, &place).await {
                Ok((way, why)) => {
                    let mut arm = Arm::new(Step::Path { place, way }, site);
                    arm.measure.notes.extend(why);
                    arms.push(arm);
                }
                Err(failure) => {
                    let mut arm = Arm::new(Step::Path { place, way: Way::Tcp }, site);
                    arm.measure.labels.insert("with".to_owned(), "icmp".to_owned());
                    arm.measure.failed(failure.0);
                    lost.push(arm.measure);
                }
            },
        }
        if way.resolvers.len() > 1 {
            for arm in &mut arms[before..] {
                arm.measure.labels.insert("resolver".to_owned(), resolver.to_string());
            }
        }
    }
    Ok((arms, lost))
}

async fn upload(args: UploadArgs, site: &Site, stop: &mut Stop) -> anyhow::Result<ExitCode> {
    anyhow::ensure!(args.sizes.iter().all(|size| *size <= 64 << 20), "a request of more than 64 MiB is too much");
    let sink = if args.target.is_none() { Some(Sink::start()?) } else { None };
    let target = match (&args.target, &sink) {
        (Some(target), _) => target.clone(),
        (None, Some(sink)) => format!("http://{}/", sink.address()).parse().map_err(anyhow::Error::msg)?,
        (None, None) => unreachable!("without a target there is a sink"),
    };
    let trust = if target.secure { Some(Trust::load(args.way.ca.as_deref())?) } else { None };
    let (places, lost) = tokio::select! {
        made = places(std::slice::from_ref(&target), &args.way, "net.upload", site) => made?,
        () = &mut *stop => return Ok(ExitCode::from(130)),
    };
    let packs = match args.gzip {
        Gzip::No => &[false][..],
        Gzip::Yes => &[true],
        Gzip::Both => &[false, true],
    };
    let mut arms = Vec::new();
    for (place, _) in places {
        for size in &args.sizes {
            for gzip in packs {
                let client = clients(&target, trust.as_ref(), &[Version::Two, Version::One], false)?;
                let step = Step::Upload { place: place.clone(), client, load: Load::new(*size, *gzip) };
                arms.push(Arm::new(step, site));
            }
        }
    }
    let seed = args.seed.unwrap_or_else(Dice::any_seed);
    eprintln!("seed {seed}");
    let outcome = plan::run(&mut arms, Plan { rounds: args.rounds, every: args.every, seed }, stop).await;
    Ok(finish(&arms, lost, &outcome, Then::Show)?)
}

async fn watch_all(args: Watch, site: &Site, stop: &mut Stop) -> anyhow::Result<ExitCode> {
    anyhow::ensure!(args.every >= Duration::from_millis(100), "a line each {:?} is too often", args.every);
    let (places, lost) = tokio::select! {
        made = places(&args.targets, &args.way, "net.watch", site) => made?,
        () = &mut *stop => return Ok(ExitCode::from(130)),
    };
    for measure in &lost {
        measure.print()?;
    }
    anyhow::ensure!(!places.is_empty(), "none of the servers can be found");
    let mut file = args.out.map(lab_core::jsonl::Writer::open).transpose()?;
    let options = watch::Options {
        interval: args.every,
        intervals: args.time.map(|time| (time.as_nanos() / args.every.as_nanos()).max(1) as u64),
        tries: args.tries,
        with: args.with,
    };
    let mut came = false;
    let mut tell = |line: &Measure| {
        came |= line.metrics.contains_key(watch::METRIC);
        eprintln!("{}", watch::brief(line));
        if let Some(file) = &mut file {
            file.write(line).map_err(std::io::Error::other)?;
        }
        line.print()
    };
    let places = places.into_iter().map(|(place, _)| place).collect();
    let stopped = watch::run(places, options, site, stop, &mut tell).await?;
    Ok(if stopped { ExitCode::from(130) } else { ExitCode::from(u8::from(!came)) })
}

/// Each measure as a line on standard output, and in a few words on standard error.
fn show(measures: &[Measure], main: &str) -> std::io::Result<()> {
    for measure in measures {
        measure.print()?;
        let skip = ["site", "port", "interface", "page", "metric"];
        let labels = measure.labels.iter().filter(|(name, _)| !skip.contains(&name.as_str()));
        let labels: Vec<_> = labels.map(|(name, value)| format!("{name}={value}")).collect();
        let samples = measure.metrics.get(main).map(|series| series.samples.as_slice()).unwrap_or_default();
        let numbers = match median(samples) {
            Some(middle) => {
                let least = samples.iter().copied().fold(f64::INFINITY, f64::min);
                let most = samples.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                format!("{main} median {middle:.3}, from {least:.3} to {most:.3}, of {}", samples.len())
            }
            None => "no numbers".to_owned(),
        };
        eprintln!("{} {}\n    {numbers}", measure.probe, labels.join(" "));
        for (what, times) in &measure.failures {
            eprintln!("    failed {times}: {what}");
        }
        for note in &measure.notes {
            eprintln!("    {note}");
        }
    }
    Ok(())
}

/// 130 if somebody stopped it, 1 if nothing could be measured, and 0 if something could.
fn ending(measures: &[Measure], stopped: bool) -> ExitCode {
    if stopped {
        return ExitCode::from(130);
    }
    ExitCode::from(u8::from(measures.iter().all(|measure| measure.metrics.is_empty())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn the_arguments_are_well_made() {
        Cli::command().debug_assert();
        for wrong in [
            &["cc-net", "probe", "tcp"][..],
            &["cc-net", "probe", "http", "https://me:word@example.com"],
            &["cc-net", "probe", "dns", "example.com", "--resolver", "somebody"],
            &["cc-net", "probe", "tcp", "example.com", "--rounds", "0"],
        ] {
            assert!(Cli::try_parse_from(wrong).is_err(), "{wrong:?}");
        }
    }
}
