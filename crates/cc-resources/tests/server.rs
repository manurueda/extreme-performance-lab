//! A server in this process, and those who ask it, over a real socket.

use cc_resources::client::{self, Ask, Start, lease};
use cc_resources::protocol::{self, Reply, Request};
use cc_resources::server::Stopper;
use cc_resources::services::{Health, Spec};
use cc_resources::{Lease, Server, Settings};
use lab_core::event::{Body, Event, HostSample, Pressure, Thermal};
use lab_core::lab::Lab;
use std::collections::BTreeMap;
use std::io::{BufReader, Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const GIB: u64 = 1 << 30;

struct Running {
    lab: Lab,
    machine: Arc<Mutex<HostSample>>,
    stopper: Stopper,
    thread: Option<std::thread::JoinHandle<anyhow::Result<()>>>,
    _folder: tempfile::TempDir,
}

impl Running {
    /// A server with this many processors, on a machine that is as we say.
    fn new(cpus: u32) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let lab = Lab::open(folder.path()).unwrap();
        let good = HostSample {
            memory_available_bytes: Some(16 * GIB),
            memory_pressure: Some(Pressure::Normal),
            thermal: Some(Thermal::Nominal),
            disk_free_bytes: Some(100 * GIB),
            ..Default::default()
        };
        let machine = Arc::new(Mutex::new(good));
        let theirs = Arc::clone(&machine);
        let settings = Settings {
            cpus,
            memory_reserve: GIB,
            disk_reserve: GIB,
            machine: Box::new(move || theirs.lock().unwrap().clone()),
            ..Settings::of(&lab)
        };
        let server = Server::bind(settings).unwrap().unwrap();
        let stopper = server.stopper();
        let thread = Some(std::thread::spawn(move || server.run()));
        Self { lab, machine, stopper, thread, _folder: folder }
    }

    fn lease(&self, ask: Ask) -> anyhow::Result<Lease> {
        lease(&self.lab, &ask, &Start::Never, |_, _| ())
    }

    fn status(&self) -> cc_resources::status::Status {
        client::status(&self.lab).unwrap().unwrap()
    }

    fn until(&self, what: &str, good: impl Fn(&cc_resources::status::Status) -> bool) {
        until(what, || good(&self.status()));
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.stopper.stop();
        let ended = self.thread.take().unwrap().join();
        let _ = std::fs::remove_dir_all(self.lab.sockets());
        if !std::thread::panicking() {
            ended.unwrap().unwrap();
        }
    }
}

fn until(what: &str, good: impl Fn() -> bool) {
    let limit = Instant::now() + Duration::from_secs(30);
    while !good() {
        assert!(Instant::now() < limit, "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn ask(label: &str, cpus: u32) -> Ask {
    Ask { cpus, memory_bytes: GIB, label: label.into(), patience: Some(Duration::from_secs(60)), ..Ask::default() }
}

fn impatient(label: &str, cpus: u32) -> Ask {
    Ask { patience: Some(Duration::from_millis(300)), ..ask(label, cpus) }
}

#[test]
fn turns_and_their_end() {
    let server = Running::new(4);
    let first = server.lease(ask("first", 3)).unwrap();
    assert!(server.lease(impatient("too much", 2)).is_err());
    let second = server.lease(ask("second", 1)).unwrap();
    let status = server.status();
    assert_eq!((status.cpus_reserved, status.active.len(), status.totals.gave_up), (4, 2, 1), "{status:?}");

    // It waits until somebody ends.
    std::thread::scope(|scope| {
        let third = scope.spawn(|| server.lease(ask("third", 2)).unwrap());
        server.until("the third one waits", |status| status.waiting.len() == 1);
        assert!(server.status().waiting[0].why.as_deref().unwrap().contains("processors"));
        first.finish(Some(0));
        let third = third.join().unwrap();
        assert!(third.waited > Duration::ZERO);
    });
    // To let it go without a word, as whoever dies does.
    drop(second);
    server.until("everybody has gone", |status| status.active.is_empty() && status.totals.failed == 2);

    let (events, broken) = lab_core::jsonl::read_all::<Event>(&server.lab.data().join("resources.jsonl")).unwrap();
    assert_eq!(broken, 0);
    let of = |name: &str| -> Vec<&str> {
        events
            .iter()
            .filter_map(|event| match &event.body {
                Body::BuildQueued { label, .. } if label == name => Some("queued"),
                Body::BuildStarted { label, .. } if label == name => Some("started"),
                Body::BuildFinished { label, exit_code: Some(0), .. } if label == name => Some("good"),
                Body::BuildFinished { label, .. } if label == name => Some("bad"),
                _ => None,
            })
            .collect()
    };
    assert_eq!(of("first"), ["queued", "started", "good"]);
    assert_eq!(of("third"), ["queued", "started", "bad"]);
    assert_eq!(of("too much"), ["queued"]);
}

#[test]
fn many_at_once_never_more_than_there_is() {
    let server = Running::new(3);
    let now = Mutex::new((0_u32, 0_u32));
    std::thread::scope(|scope| {
        for number in 0..24 {
            let (server, now) = (&server, &now);
            scope.spawn(move || {
                let cpus = number % 3 + 1;
                let turn = server.lease(ask("one", cpus)).unwrap();
                {
                    let mut now = now.lock().unwrap();
                    now.0 += cpus;
                    now.1 = now.1.max(now.0);
                }
                std::thread::sleep(Duration::from_millis(5));
                now.lock().unwrap().0 -= cpus;
                turn.finish(Some(0));
            });
        }
    });
    assert_eq!(now.lock().unwrap().1, 3);
    assert_eq!(server.status().totals.granted, 24);
}

/// The path of the jobserver, as a command would get it.
fn jobserver(turn: &Lease) -> String {
    let mut command = std::process::Command::new("cargo");
    turn.prepare(&mut command);
    let flags = command.get_envs().find(|(name, _)| *name == "CARGO_MAKEFLAGS").unwrap().1.unwrap();
    flags.to_str().unwrap().split_once("fifo:").unwrap().1.to_owned()
}

#[test]
fn one_jobserver_for_all() {
    let server = Running::new(4);
    let one = server.lease(ask("one", 1)).unwrap();
    let two = server.lease(ask("two", 1)).unwrap();
    assert_eq!(jobserver(&one), jobserver(&two));
    // Four processors, and two of them are the ones of the turns.
    server.until("two are left", |status| (status.tokens, status.tokens_free) == (2, 2));
    let open = || std::fs::OpenOptions::new().read(true).write(true).open(jobserver(&one)).unwrap();
    let mut cargo = open();
    let mut held = [0; 2];
    cargo.read_exact(&mut held).unwrap();
    server.until("none is free", |status| status.tokens_free == 0);
    // Somebody comes, and one of those has to come back.
    let three = server.lease(ask("three", 1)).unwrap();
    cargo.write_all(&held[..1]).unwrap();
    server.until("it is taken", |status| (status.tokens, status.tokens_free) == (1, 0));
    // The other one is never given back, because whoever had it dies.
    drop(cargo);
    drop((one, two, three));
    server.until("it is whole again", |status| (status.tokens, status.tokens_free) == (4, 4));
}

#[test]
fn the_machine_decides_too() {
    let server = Running::new(4);
    let first = server.lease(ask("first", 1)).unwrap();
    server.machine.lock().unwrap().memory_pressure = Some(Pressure::Critical);
    // It looks now and then, and until it has looked it knows nothing.
    server.until("it has looked", |status| status.machine.memory_pressure == Some(Pressure::Critical));
    let why = Mutex::new(String::new());
    let refused = lease(
        &server.lab,
        &Ask { patience: Some(Duration::from_secs(3)), ..ask("second", 1) },
        &Start::Never,
        |_, reason| *why.lock().unwrap() = reason.to_owned(),
    );
    assert!(refused.is_err());
    assert!(why.lock().unwrap().contains("memory"), "{why:?}");
    // Each turn has its own processor, and there is nothing else to take.
    server.until("nothing is left over", |status| status.tokens == 0);
    server.machine.lock().unwrap().memory_pressure = Some(Pressure::Normal);
    let third = server.lease(ask("third", 1)).unwrap();

    server.machine.lock().unwrap().disk_waiting = Some(0.95);
    server.until("it has looked", |status| status.machine.disk_waiting == Some(0.95));
    std::thread::scope(|scope| {
        let fourth = scope.spawn(|| server.lease(ask("fourth", 1)).unwrap());
        server.until("the status says why", |status| {
            status.waiting.iter().any(|one| one.why.as_deref().is_some_and(|why| why.contains("the disk is too busy")))
        });
        // The disk is as busy as before. Without a turn of ours it is because of others, and nobody waits for them.
        drop((first, third));
        fourth.join().unwrap();
    });
}

#[test]
fn whoever_speaks_badly_is_told_and_bothers_nobody() {
    let server = Running::new(2);
    let socket = server.lab.sockets().join("resources.sock");
    let talk = |text: &str| {
        let mut stream = UnixStream::connect(&socket).unwrap();
        stream.write_all(text.as_bytes()).unwrap();
        let mut answer = String::new();
        BufReader::new(stream).read_to_string(&mut answer).unwrap();
        answer
    };
    assert!(talk("hello\n").contains("refused"));
    assert!(talk("{\"v\":7,\"op\":\"status\"}\n").contains("version 7"));
    let twice = "{\"v\":1,\"op\":\"acquire\",\"cpus\":1,\"memory_bytes\":1,\"label\":\"x\"}\n".repeat(2);
    assert!(talk(&twice).contains("one thing"));
    // What is asked for is one line, and a part of it is nothing.
    drop(UnixStream::connect(&socket).unwrap().write_all(b"{\"v\":1"));
    server.until("they have all gone", |status| status.active.is_empty() && status.waiting.is_empty());
    server.lease(ask("good", 2)).unwrap();
}

/// As one does that is about to end. A Mac does not even say who it was.
#[test]
fn a_server_that_lets_in_and_goes_is_not_the_last_one() {
    let folder = tempfile::tempdir().unwrap();
    let lab = Lab::open(folder.path()).unwrap();
    cc_resources::folder::prepare(&lab.sockets()).unwrap();
    let listener = UnixListener::bind(cc_resources::folder::socket(&lab.sockets())).unwrap();
    let servers = std::thread::spawn(move || {
        for _ in 0..2 {
            drop(listener.accept().unwrap());
        }
        let (stream, _) = listener.accept().unwrap();
        protocol::read::<Request>(&mut BufReader::new(&stream)).unwrap().unwrap();
        // It goes at once too, and what it said counts.
        protocol::write(&stream, &Reply::Refused { problem: "the third one".into() }).unwrap();
    });
    let said = lease(&lab, &ask("a build", 1), &Start::Never, |_, _| ()).unwrap_err();
    std::fs::remove_dir_all(lab.sockets()).unwrap();
    assert_eq!(said.to_string(), "the third one");
    servers.join().unwrap();
}

#[test]
fn it_only_ends_when_nobody_needs_it() {
    let server = Running::new(2);
    let turn = server.lease(ask("one", 1)).unwrap();
    assert!(client::stop(&server.lab).unwrap_err().to_string().contains("turn"));
    turn.finish(Some(0));
    server.until("nobody is there", |status| status.active.is_empty());
    assert!(client::stop(&server.lab).unwrap());
    assert!(!client::stop(&server.lab).unwrap());
    assert!(client::status(&server.lab).unwrap().is_none());
    assert!(server.lease(ask("late", 1)).is_err());
}

fn service(script: &str, health: Option<Health>) -> Spec {
    Spec {
        command: vec!["sh".into(), "-c".into(), script.into()],
        env: BTreeMap::new(),
        folder: None,
        health,
        start_ms: 10_000,
        every_ms: 50,
        restarts: 2,
        linger_ms: 0,
    }
}

fn there(path: &Path) -> Health {
    Health::Command(vec!["test".into(), "-e".into(), path.display().to_string()])
}

fn alive(pid: u32) -> bool {
    // SAFETY: with 0 nothing is sent, and it only says whether somebody is there.
    unsafe { libc::kill(pid as i32, 0) == 0 }
}

#[test]
fn a_service_is_one_for_all_and_ends_with_the_last() {
    let server = Running::new(2);
    let ready = server.lab.root().join("ready");
    // What it leaves running ends too.
    let spec = service(&format!("sleep 100 & sleep 0.2; touch '{}'; wait", ready.display()), Some(there(&ready)));
    let hold = |spec: &Spec| client::hold(&server.lab, "one", spec, &Start::Never);
    let held: Vec<_> = std::thread::scope(|scope| {
        let all: Vec<_> = (0..5).map(|_| scope.spawn(|| hold(&spec).unwrap())).collect();
        all.into_iter().map(|one| one.join().unwrap()).collect()
    });
    assert!(ready.exists());
    let pid = held[0].pid;
    assert!(held.iter().all(|one| one.pid == pid) && alive(pid));
    let status = server.status().services;
    assert_eq!((status.len(), status[0].users, status[0].state.as_str()), (1, 5, "ready"));
    let other = hold(&service("sleep 1", None)).unwrap_err();
    assert!(other.to_string().contains("another way"), "{other}");
    assert!(client::stop(&server.lab).is_err());

    let mut held = held.into_iter();
    let last = held.next();
    drop(held);
    server.until("one is left", |status| status.services[0].users == 1);
    assert!(alive(pid));
    drop(last);
    server.until("it has gone", |status| status.services.is_empty());
    assert!(!alive(pid));
}

#[test]
fn a_service_that_dies_is_started_again() {
    let server = Running::new(2);
    let held = client::hold(&server.lab, "one", &service("sleep 100", None), &Start::Never).unwrap();
    // SAFETY: it takes two numbers, and it is the first process of our service.
    unsafe { libc::kill(held.pid as i32, libc::SIGKILL) };
    server.until("there is another one", |status| {
        status.services[0].restarts == 1
            && status.services[0].state == "ready"
            && status.services[0].pid != Some(held.pid)
    });
}

#[test]
fn a_service_that_never_works_is_said() {
    let server = Running::new(2);
    let tries = server.lab.root().join("tries");
    let script = format!("echo x >> '{}'; echo reason; exit 7", tries.display());
    let problem = client::hold(&server.lab, "bad", &service(&script, None), &Start::Never).unwrap_err().to_string();
    assert!(problem.contains("ended with 7"), "{problem}");
    // Once, and two times more.
    assert_eq!(std::fs::read_to_string(&tries).unwrap().lines().count(), 3);
    let log = std::fs::read_to_string(server.lab.data().join("services/bad.log")).unwrap();
    assert_eq!(log.lines().count(), 3);
    server.until("it is forgotten", |status| status.services.is_empty());
    for name in ["", "../x", "a/b", ".x"] {
        assert!(client::hold(&server.lab, name, &service("sleep 1", None), &Start::Never).is_err(), "{name}");
    }
}

#[test]
fn a_reply_comes_as_it_was_sent() {
    let server = Running::new(1);
    let stream = UnixStream::connect(server.lab.sockets().join("resources.sock")).unwrap();
    let ask = Request::Acquire { cpus: 9, memory_bytes: 0, label: "x".into(), run: Some("r-1".into()) };
    protocol::write(&stream, &ask).unwrap();
    let reply: Reply = protocol::read(&mut BufReader::new(&stream)).unwrap().unwrap();
    // It asked for more than there is.
    assert!(matches!(reply, Reply::Granted { cpus: 1, .. }), "{reply:?}");
}
