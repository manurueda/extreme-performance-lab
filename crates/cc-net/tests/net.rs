//! The program against servers on this computer: good ones, slow ones, and ones that lie or hang up.

use lab_core::measure::Measure;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, mpsc};
use std::time::{Duration, Instant};
use tokio_rustls::rustls;

/// A lab in a place of its own, so that nothing of whoever runs the tests takes part.
fn lab() -> &'static PathBuf {
    static LAB: OnceLock<PathBuf> = OnceLock::new();
    LAB.get_or_init(|| {
        let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("cc-net-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("lab.toml"), "site = \"Testville\"\nisp = { loopback = \"nobody\" }\n").unwrap();
        folder
    })
}

fn command(arguments: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cc-net"));
    command.args(arguments).env("CC_LAB_HOME", lab()).stdin(Stdio::null());
    for name in ["HTTPS_PROXY", "https_proxy", "ALL_PROXY", "all_proxy", "SSL_CERT_FILE", "SSL_CERT_DIR"] {
        command.env_remove(name);
    }
    command
}

fn lines(output: &Output) -> Vec<Measure> {
    let text = String::from_utf8(output.stdout.clone()).unwrap();
    text.lines().map(|line| serde_json::from_str(line).unwrap_or_else(|why| panic!("{why}: {line}"))).collect()
}

/// Runs it, checks how it ends, and gives its lines.
fn run(arguments: &[&str], ends: i32) -> Vec<Measure> {
    let output = command(arguments).output().unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(ends), "{arguments:?}\n{errors}");
    let lines = lines(&output);
    for line in lines.iter().filter(|line| line.probe != "net.compare") {
        assert_eq!(line.labels["site"], "Testville", "{line:?}");
        for label in ["host", "network", "family"] {
            assert!(line.labels.contains_key(label), "{label} is missing: {line:?}");
        }
        // Who gives the connection is what the lab calls whoever is behind that interface.
        let isp = match line.labels["network"].as_str() {
            "loopback" => Some("nobody"),
            _ if line.labels.contains_key("interface") => Some("unknown"),
            _ => None,
        };
        assert_eq!(line.labels.get("isp").map(String::as_str), isp, "{line:?}");
    }
    lines
}

fn samples<'a>(measure: &'a Measure, metric: &str) -> &'a [f64] {
    measure.metrics.get(metric).map_or(&[], |series| &series.samples)
}

fn failures(measure: &Measure) -> BTreeMap<&str, u64> {
    measure.failures.iter().map(|(what, times)| (what.as_str(), *times)).collect()
}

fn find<'a>(all: &'a [Measure], label: &str, value: &str) -> Vec<&'a Measure> {
    all.iter().filter(|one| one.labels.get(label).is_some_and(|has| has == value)).collect()
}

/// Serves each connection in a thread of its own until the test ends.
fn serve(each: impl Fn(TcpStream, usize) + Send + Sync + 'static) -> SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let each = Arc::new(each);
    std::thread::spawn(move || {
        for (number, stream) in listener.incoming().flatten().enumerate() {
            let each = each.clone();
            stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
            std::thread::spawn(move || each(stream, number));
        }
    });
    address
}

/// Reads one request, with its body if it says how long it is.
fn request(stream: &mut TcpStream) -> Option<(String, Vec<u8>)> {
    let mut all = Vec::new();
    let mut piece = [0; 8192];
    loop {
        if let Some(end) = all.windows(4).position(|four| four == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&all[..end]).into_owned();
            let length =
                head.lines().find_map(|line| line.to_ascii_lowercase().strip_prefix("content-length: ")?.parse().ok());
            let body = all[end + 4..].to_vec();
            if body.len() >= length.unwrap_or(0_usize) {
                return Some((head, body));
            }
        }
        match stream.read(&mut piece) {
            Ok(size) if size > 0 => all.extend_from_slice(&piece[..size]),
            _ => return None,
        }
    }
}

const HELLO: &[u8] = b"HTTP/1.1 200 OK\r\ncontent-length: 5\r\n\r\nhello";

/// A certificate for `localhost`, and the file to trust it with.
struct Certificate {
    file: PathBuf,
    chain: Vec<rustls::pki_types::CertificateDer<'static>>,
    key: Vec<u8>,
}

fn certificate() -> &'static Certificate {
    static MADE: OnceLock<Certificate> = OnceLock::new();
    MADE.get_or_init(|| {
        let made = rcgen::generate_simple_self_signed(["localhost".to_owned()]).unwrap();
        let file = lab().join("ca.pem");
        std::fs::write(&file, made.cert.pem()).unwrap();
        Certificate { file, chain: vec![made.cert.der().clone()], key: made.signing_key.serialize_der() }
    })
}

/// A server with TLS that speaks these versions of HTTP, and counts its connections.
fn secure(offers: &[&[u8]], tickets: usize) -> (SocketAddr, Arc<AtomicUsize>) {
    let ours = certificate();
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let mut config = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(ours.chain.clone(), ours.key.clone().try_into().unwrap())
        .unwrap();
    config.alpn_protocols = offers.iter().map(|offer| offer.to_vec()).collect();
    config.send_tls13_tickets = tickets;
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
    let count = Arc::new(AtomicUsize::new(0));
    let connections = count.clone();
    let (tell, address) = mpsc::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async move {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            tell.send(listener.local_addr().unwrap()).unwrap();
            loop {
                let (stream, _) = listener.accept().await.unwrap();
                connections.fetch_add(1, Ordering::Relaxed);
                let acceptor = acceptor.clone();
                tokio::spawn(async move {
                    let Ok(stream) = acceptor.accept(stream).await else { return };
                    let two = stream.get_ref().1.alpn_protocol() == Some(b"h2");
                    let stream = hyper_util::rt::TokioIo::new(stream);
                    let hello = hyper::service::service_fn(async |_| {
                        let body = http_body_util::Full::new(bytes::Bytes::from_static(b"hello"));
                        Ok::<_, std::convert::Infallible>(hyper::Response::new(body))
                    });
                    if two {
                        let executor = hyper_util::rt::TokioExecutor::new();
                        let _ =
                            hyper::server::conn::http2::Builder::new(executor).serve_connection(stream, hello).await;
                    } else {
                        let _ = hyper::server::conn::http1::Builder::new().serve_connection(stream, hello).await;
                    }
                });
            }
        });
    });
    (address.recv().unwrap(), count)
}

fn trusted() -> &'static str {
    certificate().file.to_str().unwrap()
}

/// A server of DNS over UDP, and over TCP on the same port, that answers what `answer` says to each question.
fn names(answer: impl Fn(&[u8], bool) -> Vec<Vec<u8>> + Send + Sync + 'static) -> String {
    // The same port has to be free for both.
    let (udp, tcp) = (0..50)
        .find_map(|_| {
            let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
            let tcp = TcpListener::bind(udp.local_addr().unwrap()).ok()?;
            Some((udp, tcp))
        })
        .unwrap();
    let address = udp.local_addr().unwrap().to_string();
    let answer = Arc::new(answer);
    let over_tcp = answer.clone();
    std::thread::spawn(move || {
        let mut packet = [0; 1500];
        while let Ok((size, from)) = udp.recv_from(&mut packet) {
            for one in answer(&packet[..size], false) {
                udp.send_to(&one, from).unwrap();
            }
        }
    });
    std::thread::spawn(move || {
        for mut stream in tcp.incoming().flatten() {
            let mut size = [0; 2];
            stream.read_exact(&mut size).unwrap();
            let mut question = vec![0; usize::from(u16::from_be_bytes(size))];
            stream.read_exact(&mut question).unwrap();
            for one in over_tcp(&question, true) {
                stream.write_all(&(one.len() as u16).to_be_bytes()).unwrap();
                stream.write_all(&one).unwrap();
            }
        }
    });
    address
}

/// An answer to this question with these addresses.
fn reply(question: &[u8], flags: u16, addresses: &[[u8; 4]]) -> Vec<u8> {
    let mut packet = question[..question.len() - 11].to_vec();
    packet[2..4].copy_from_slice(&flags.to_be_bytes());
    packet[7] = addresses.len() as u8;
    packet[11] = 0;
    for address in addresses {
        packet.extend_from_slice(&[0xc0, 0x0c, 0, 1, 0, 1, 0, 0, 0, 60, 0, 4]);
        packet.extend_from_slice(address);
    }
    packet
}

#[test]
fn a_resolver_that_lies_first_does_not_win() {
    let server = names(|question, _| {
        let good = reply(question, 0x8180, &[[127, 0, 0, 1], [127, 0, 0, 2]]);
        let mut other = good.clone();
        other[0] ^= 1;
        vec![b"rubbish".to_vec(), other, good]
    });
    let lines = run(&["probe", "dns", "lab.test", "--resolver", &server, "--rounds", "5", "--every", "1ms"], 0);
    assert_eq!(lines.len(), 1);
    assert_eq!(samples(&lines[0], "resolve_ms").len(), 5);
    assert_eq!(samples(&lines[0], "addresses"), [2.0; 5]);
    assert_eq!(lines[0].labels["resolver"], server);
    assert_eq!(lines[0].labels["network"], "loopback");
    assert!(lines[0].notes.iter().any(|note| note.contains("did not answer the question")), "{:?}", lines[0].notes);
}

#[test]
fn an_answer_that_does_not_fit_comes_over_tcp() {
    let server = names(|question, over_tcp| {
        let addresses: Vec<_> = (0..200).map(|n| [10, 0, 0, n]).collect();
        vec![if over_tcp { reply(question, 0x8180, &addresses) } else { reply(question, 0x8380, &[]) }]
    });
    let lines = run(&["probe", "dns", "lab.test", "--resolver", &server, "--rounds", "2"], 0);
    assert_eq!(samples(&lines[0], "addresses"), [200.0; 2]);
}

#[test]
fn a_name_that_is_not_there_and_a_resolver_that_is_silent_are_two_things() {
    let missing = names(|question, _| vec![reply(question, 0x8183, &[])]);
    let silent = names(|_, _| Vec::new());
    let arguments = ["probe", "dns", "lab.test", "--rounds", "2", "--every", "1ms", "--timeout", "150ms"];
    let both = [&arguments[..], &["--resolver", &missing, "--resolver", &silent]].concat();
    let lines = run(&both, 1);
    assert_eq!(failures(find(&lines, "resolver", &missing)[0]), [("the name does not exist", 2)].into());
    assert_eq!(failures(find(&lines, "resolver", &silent)[0]), [("timed out", 2)].into());
}

#[test]
fn the_system_finds_this_computer() {
    let lines = run(&["probe", "dns", "localhost", "--rounds", "3", "--every", "1ms"], 0);
    assert_eq!(samples(&lines[0], "resolve_ms").len(), 3);
    assert_eq!(lines[0].labels["resolver"], "system");
}

#[test]
fn a_server_is_reached_where_its_resolver_says() {
    let server = serve(|_, _| {});
    let resolver = names(|question, _| vec![reply(question, 0x8180, &[[127, 0, 0, 1]])]);
    let target = format!("only-here.test:{}", server.port());
    let lines = run(&["probe", "tcp", &target, "--resolver", &resolver, "--rounds", "4", "--every", "1ms"], 0);
    assert_eq!(samples(&lines[0], "connect_ms").len(), 4);
    assert_eq!(lines[0].labels["host"], "only-here.test");
}

/// A port where nobody listens.
fn closed() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.local_addr().unwrap().to_string()
}

#[test]
fn a_closed_door_is_a_failure_and_not_a_fast_connection() {
    let lines = run(&["probe", "tcp", &closed(), "--rounds", "3", "--every", "1ms"], 1);
    assert_eq!(failures(&lines[0]), [("refused", 3)].into());
    assert!(lines[0].metrics.is_empty());
}

#[test]
fn a_handshake_with_a_ticket_is_told_from_a_whole_one() {
    let (server, _) = secure(&[b"h2", b"http/1.1"], 2);
    let target = format!("localhost:{}", server.port());
    let arguments = ["probe", "tls", &target, "--family", "ipv4", "--ca", trusted(), "--rounds", "6", "--every", "1ms"];
    let lines = run(&arguments, 0);
    assert_eq!(lines.len(), 2);
    for kind in ["full", "resumed"] {
        let one = find(&lines, "handshake", kind)[0];
        assert_eq!(samples(one, "handshake_ms").len(), 6, "{one:?}");
        assert_eq!((one.labels["tls"].as_str(), one.labels["alpn"].as_str()), ("1.3", "2"));
        assert_eq!(one.labels["group"], "X25519MLKEM768");
    }
}

#[test]
fn a_server_without_tickets_or_without_a_good_certificate_is_said() {
    let (server, _) = secure(&[b"http/1.1"], 0);
    let target = format!("localhost:{}", server.port());
    let base = ["probe", "tls", &target, "--family", "ipv4", "--rounds", "1"];
    let lines = run(&[&base[..], &["--ca", trusted()]].concat(), 0);
    let resumed = find(&lines, "handshake", "resumed")[0];
    assert_eq!(failures(resumed), [("the server gives no ticket to come back with", 1)].into());
    let lines = run(&base, 1);
    let full = find(&lines, "handshake", "full")[0];
    assert_eq!(failures(full), [("its certificate is not one to trust", 1)].into());
}

#[test]
fn what_does_not_speak_tls_or_does_not_speak_at_all_is_said() {
    let talks = serve(|mut stream, _| {
        let _ = stream.read(&mut [0; 100]);
        let _ = stream.write_all(b"220 welcome to my server of mail\r\n");
        let _ = request(&mut stream);
    });
    let silent = serve(|mut stream, _| drop(stream.read_to_end(&mut Vec::new())));
    let hangs_up = serve(|mut stream, _| drop(stream.read(&mut [0; 10_000])));
    let one = |server: SocketAddr| {
        let target = server.to_string();
        let arguments = ["probe", "tls", &target, "--ca", trusted(), "--rounds", "1", "--timeout", "300ms"];
        let lines = run(&arguments, 1);
        let full = find(&lines, "handshake", "full")[0].clone();
        full.failures.into_keys().next().unwrap()
    };
    assert_eq!(one(talks), "what it answers is not TLS");
    assert_eq!(one(silent), "timed out");
    let hung_up = one(hangs_up);
    assert!(["closed before it ended", "cut by the other side"].contains(&hung_up.as_str()), "{hung_up}");
}

#[test]
fn a_connection_is_used_again_only_where_it_says_so() {
    let (server, connections) = secure(&[b"h2", b"http/1.1"], 2);
    let target = format!("https://localhost:{}/", server.port());
    let arguments =
        ["probe", "http", &target, "--family", "ipv4", "--ca", trusted(), "--rounds", "5", "--every", "4ms"];
    let lines = run(&arguments, 0);
    assert_eq!(lines.len(), 4);
    for line in &lines {
        assert_eq!(samples(line, "ttfb_ms").len(), 5, "{line:?}");
        assert_eq!(samples(line, "answer_bytes"), [5.0; 5]);
        assert_eq!(line.labels["http"], line.labels["alpn"]);
        let steps = if line.labels["connection"] == "new" { 5 } else { 0 };
        assert_eq!(samples(line, "handshake_ms").len(), steps);
        assert_eq!(samples(line, "connect_ms").len(), steps);
        for (ttfb, total) in samples(line, "ttfb_ms").iter().zip(samples(line, "total_ms")) {
            assert!(ttfb <= total);
        }
    }
    // Five new ones and one that is used again, for each version.
    assert_eq!(connections.load(Ordering::Relaxed), 12);
}

#[test]
fn a_server_that_only_speaks_the_old_version_is_not_measured_as_the_new_one() {
    let (server, _) = secure(&[b"http/1.1"], 2);
    let target = format!("https://localhost:{}/", server.port());
    let arguments = ["probe", "http", &target, "--family", "ipv4", "--ca", trusted(), "--rounds", "1"];
    let lines = run(&arguments, 0);
    for line in find(&lines, "http", "2") {
        assert_eq!(failures(line), [("it does not speak that version of HTTP", 1)].into());
    }
    assert!(find(&lines, "http", "1.1").iter().all(|line| line.failures.is_empty()));
}

#[test]
fn answers_that_are_cut_or_are_not_http_do_not_count() {
    let one = |answer: &'static [u8]| {
        let server = serve(move |mut stream, _| {
            if request(&mut stream).is_some() {
                let _ = stream.write_all(answer);
            }
        });
        let lines = run(&["probe", "http", &format!("http://{server}/"), "--rounds", "1"], 1);
        assert_eq!(lines.len(), 2, "without TLS nobody tries HTTP/2");
        find(&lines, "connection", "new")[0].failures.keys().next().unwrap().clone()
    };
    assert_eq!(one(b"HTTP/1.1 200 OK\r\ncontent-length: 100\r\n\r\nhalf"), "closed before it ended");
    assert_eq!(one(b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n5\r\nhel"), "closed before it ended");
    assert_eq!(one(b"SSH-2.0-server\r\n\r\n"), "what it answers is not HTTP");
    assert_eq!(one(b""), "closed before it ended");
}

#[test]
fn a_server_that_hangs_up_after_each_answer_cannot_be_used_again() {
    let server = serve(|mut stream, _| {
        if request(&mut stream).is_some() {
            let _ = stream.write_all(b"HTTP/1.1 403 Forbidden\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
        }
    });
    let lines = run(&["probe", "http", &format!("http://{server}/"), "--rounds", "3", "--every", "1ms"], 0);
    let new = find(&lines, "connection", "new")[0];
    assert_eq!(samples(new, "total_ms").len(), 3);
    assert!(new.notes.iter().any(|note| note.ends_with("status 403")), "{:?}", new.notes);
    let reused = find(&lines, "connection", "reused")[0];
    assert_eq!(failures(reused), [("the server closes the connection after its answer", 3)].into());
}

#[test]
fn nothing_goes_that_nobody_asked_for() {
    let (tell, heard) = mpsc::channel();
    let tell = Mutex::new(tell);
    let server = serve(move |mut stream, _| {
        while let Some(asked) = request(&mut stream) {
            let _ = tell.lock().unwrap().send(asked);
            let _ = stream.write_all(HELLO);
        }
    });
    // Whatever the environment has stays there.
    let mut probe = command(&["probe", "http", &format!("http://{server}/v1?beta=true"), "--rounds", "1"]);
    let output = probe.env("ANTHROPIC_API_KEY", "not-a-key-but-looks-private").output().unwrap();
    assert!(output.status.success());
    let (head, body) = heard.recv_timeout(Duration::from_secs(5)).unwrap();
    let expected = format!("GET /v1?beta=true HTTP/1.1\r\nhost: {server}\r\nuser-agent: cc-net");
    assert_eq!((head.as_str(), body.len()), (expected.as_str(), 0));
    assert!(!String::from_utf8_lossy(&output.stdout).contains("beta"));

    while heard.try_recv().is_ok() {}
    let target = format!("http://{server}/");
    let lines = run(&["probe", "upload", &target, "--sizes", "20k", "--gzip", "yes", "--rounds", "1"], 0);
    let (head, body) = heard.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(head.starts_with("POST / HTTP/1.1\r\n") && head.contains("content-encoding: gzip"), "{head}");
    assert_eq!(samples(&lines[0], "wire_bytes"), [body.len() as f64]);
    let mut json = Vec::new();
    flate2::read::GzDecoder::new(&body[..]).read_to_end(&mut json).unwrap();
    assert_eq!(samples(&lines[0], "body_bytes"), [json.len() as f64]);
    assert!(serde_json::from_slice::<serde_json::Value>(&json).unwrap()["messages"].is_array());
}

#[test]
fn uploads_are_measured_by_size_and_by_how_they_are_packed() {
    let lines = run(&["probe", "upload", "--sizes", "1k,300k", "--rounds", "3", "--every", "1ms"], 0);
    assert_eq!(lines.len(), 4);
    let bytes = |size: &str, encoding: &str| {
        let line = find(&lines, "size", size).into_iter().find(|line| line.labels["encoding"] == encoding).unwrap();
        assert_eq!(samples(line, "upload_ms").len(), 3, "{line:?}");
        assert_eq!(samples(line, "gzip_ms").len(), if encoding == "gzip" { 3 } else { 0 });
        samples(line, "wire_bytes")[0]
    };
    assert!(bytes("307200", "identity") >= 307_200.0);
    assert!(bytes("307200", "gzip") * 2.0 < bytes("307200", "identity"));
    assert!(bytes("1024", "identity") < 2000.0);
}

#[test]
fn round_trips_have_a_distance_and_a_loss() {
    let server = serve(|_, _| {}).to_string();
    let lines = run(&["probe", "path", &server, "--with", "tcp", "--rounds", "30", "--every", "2ms"], 0);
    assert_eq!(samples(&lines[0], "rtt_ms").len(), 30);
    assert_eq!(samples(&lines[0], "loss_ratio"), [0.0]);
    assert_eq!(samples(&lines[0], "jitter_ms").len(), 1);
    assert_eq!(lines[0].labels["with"], "tcp");
    // On its own it finds something that works, wherever this runs, and says what it is.
    let lines = run(&["probe", "path", &server, "--rounds", "5", "--every", "2ms"], 0);
    assert!(["icmp", "tcp"].contains(&lines[0].labels["with"].as_str()));
    assert_eq!(samples(&lines[0], "rtt_ms").len(), 5);
}

#[test]
fn echoes_work_or_the_system_does_not_allow_them() {
    for address in ["127.0.0.1", "::1"] {
        let output =
            command(&["probe", "path", address, "--with", "icmp", "--rounds", "5", "--every", "2ms"]).output().unwrap();
        let line = &lines(&output)[0];
        if output.status.code() == Some(0) {
            assert_eq!(samples(line, "rtt_ms").len(), 5, "{line:?}");
        } else {
            // A machine without IPv6, or a Linux that does not let users send them.
            let why = line.failures.keys().next().unwrap();
            assert!(why != "timed out", "an echo to this computer always comes back: {line:?}");
            assert!(cfg!(target_os = "linux") || address == "::1", "{line:?}");
        }
    }
}

#[test]
fn every_event_of_a_stream_is_seen_and_gathering_shows() {
    let arguments = ["probe", "stream", "--events", "40", "--gap", "3ms", "--gather", "30ms", "--rounds", "2"];
    let lines = run(&arguments, 0);
    assert_eq!(lines.len(), 2);
    let (plain, gathered) = (find(&lines, "coalescing", "none")[0], find(&lines, "coalescing", "30ms")[0]);
    for line in &lines {
        // Forty pieces of text, with the three events before and the three after.
        for metric in ["serialise_ms", "parse_ms", "delivery_ms"] {
            assert_eq!(samples(line, metric).len(), 2 * 46, "{metric}");
        }
        assert_eq!(samples(line, "events_per_chunk").iter().sum::<f64>(), 92.0);
        assert_eq!(samples(line, "event_gap_ms").len(), 2 * 45);
        assert_eq!(samples(line, "first_event_ms").len(), 2);
    }
    // Forty pauses of 3 ms are at least 120 ms, however busy this machine is.
    assert!(samples(plain, "sent_gap_ms").iter().sum::<f64>() >= 2.0 * 100.0);
    assert!(samples(gathered, "events_per_chunk").len() * 3 < samples(plain, "events_per_chunk").len());
    let busiest = samples(gathered, "events_per_chunk").iter().copied().fold(0.0, f64::max);
    assert!(busiest >= 5.0, "{busiest}");
}

#[test]
fn a_stream_that_is_cut_is_not_a_whole_one() {
    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let follow = |answer: &'static [u8]| {
        let server = serve(move |mut stream, _| {
            let _ = request(&mut stream);
            let _ = stream.write_all(answer);
        });
        let target = format!("http://{server}/").parse().unwrap();
        runtime.block_on(cc_net::stream::follow(&target, server, Duration::from_secs(5)))
    };
    let whole = b"HTTP/1.1 200 OK\r\nconnection: close\r\n\r\nevent: ping\ndata: {\"type\": \"ping\"}\n\ndata: {\"type\": \"message_stop\"}\n\n";
    assert_eq!(follow(whole).unwrap().len(), 2);
    let cut = b"HTTP/1.1 200 OK\r\nconnection: close\r\n\r\nevent: ping\ndata: {\"type\": \"ping\"}\n\ndata: {\"type\": \"mess";
    assert_eq!(follow(cut).unwrap_err().0, "closed before it ended");
    let broken = b"HTTP/1.1 200 OK\r\nconnection: close\r\n\r\ndata: {\"type\n\n";
    assert_eq!(follow(broken).unwrap_err().0, "an event that is not JSON");
}

#[test]
fn the_slower_of_two_servers_is_found_round_by_round() {
    let server = |delay: u64| {
        serve(move |mut stream, _| {
            while request(&mut stream).is_some() {
                std::thread::sleep(Duration::from_millis(delay));
                let _ = stream.write_all(HELLO);
            }
        })
    };
    let (fast, slow) = (format!("http://{}/", server(0)), format!("http://{}/", server(40)));
    let arguments = ["compare", "--what", "http", &fast, &slow, "--rounds", "9", "--every", "1ms", "--seed", "3"];
    let lines = run(&arguments, 0);
    let slower: Vec<_> = lines.iter().filter(|line| line.probe == "net.compare").collect();
    assert_eq!((lines.len(), slower.len()), (7, 3));
    let slower = slower
        .iter()
        .find(|line| line.labels.contains_key("this.port") && !line.labels.contains_key("this.connection"));
    let mut differences = samples(slower.unwrap(), "difference_ms").to_vec();
    assert_eq!(differences.len(), 9);
    differences.sort_by(f64::total_cmp);
    assert!(differences[4] > 25.0, "{differences:?}");
    let alone = command(&["compare", &closed()]).output().unwrap();
    assert_eq!(alone.status.code(), Some(2));
}

#[test]
fn a_watch_writes_a_line_for_each_interval() {
    let server = serve(|_, _| {}).to_string();
    let file = lab().join("watch.jsonl");
    let out = file.to_str().unwrap();
    let arguments =
        ["watch", &server, "--every", "200ms", "--for", "600ms", "--tries", "3", "--with", "tcp", "--out", out];
    let lines = run(&arguments, 0);
    let watched: Vec<_> = lines.iter().filter(|line| line.probe == "net.watch").collect();
    assert_eq!(watched.iter().map(|line| line.labels["interval"].as_str()).collect::<Vec<_>>(), ["0", "1", "2"]);
    assert!(watched.iter().all(|line| samples(line, "rtt_ms").len() == 3 && line.labels.contains_key("at")));
    assert_eq!(lab_core::jsonl::read_all::<Measure>(&file).unwrap(), (lines, 0));
}

#[test]
fn whoever_stops_it_gets_what_there_was() {
    let connections = Arc::new(AtomicUsize::new(0));
    let count = connections.clone();
    let server = serve(move |_, _| {
        count.fetch_add(1, Ordering::Relaxed);
    })
    .to_string();
    let arguments = ["probe", "tcp", &server, "--rounds", "100000", "--every", "5ms"];
    let mut child = command(&arguments).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let limit = Instant::now() + Duration::from_secs(20);
    while connections.load(Ordering::Relaxed) < 3 {
        assert!(Instant::now() < limit && child.try_wait().unwrap().is_none(), "it does not begin");
        std::thread::sleep(Duration::from_millis(5));
    }
    let start = Instant::now();
    let pid = rustix::process::Pid::from_child(&child);
    rustix::process::kill_process(pid, rustix::process::Signal::INT).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(start.elapsed() < Duration::from_secs(10));
    assert_eq!(output.status.code(), Some(130));
    let lines = lines(&output);
    assert!(lines[0].notes.iter().any(|note| note.contains("stopped")), "{lines:?}");
}

/// Asks a tunnel for something, and gives the connection and the first line of the answer.
fn through(tunnel: &str, question: &str) -> (TcpStream, String) {
    let mut stream = TcpStream::connect(tunnel.trim().strip_prefix("http://").unwrap()).unwrap();
    stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    stream.write_all(question.as_bytes()).unwrap();
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut one = [0];
        stream.read_exact(&mut one).unwrap();
        head.push(one[0]);
    }
    let first = String::from_utf8(head).unwrap().lines().next().unwrap().to_owned();
    (stream, first)
}

#[test]
fn a_tunnel_carries_everything_and_only_to_where_it_may() {
    // It gives everything back once the other side has said that there is no more.
    let server = serve(|mut stream, _| {
        let mut all = Vec::new();
        let _ = stream.read_to_end(&mut all);
        let _ = stream.write_all(&all);
    });
    let (server, nobody) = (server.to_string(), closed());
    let mut tunnel = command(&["tunnel", &server, &nobody]).stdout(Stdio::piped()).spawn().unwrap();
    let mut address = String::new();
    BufReader::new(tunnel.stdout.take().unwrap()).read_line(&mut address).unwrap();

    // What comes together with the question is not lost.
    let (mut stream, said) = through(&address, &format!("CONNECT {server} HTTP/1.1\r\nHost: {server}\r\n\r\nearly, "));
    assert_eq!(said, "HTTP/1.1 200 Connection established");
    let much = vec![7; 1 << 20];
    stream.write_all(&much).unwrap();
    stream.shutdown(std::net::Shutdown::Write).unwrap();
    let mut back = Vec::new();
    stream.read_to_end(&mut back).unwrap();
    assert!(back == [b"early, ".as_slice(), &much].concat(), "{} bytes came back", back.len());

    for (question, answer) in [
        (format!("CONNECT {nobody} HTTP/1.1"), "502 Bad Gateway"),
        ("CONNECT example.com:443 HTTP/1.1".to_owned(), "403 Forbidden"),
        ("CONNECT example.com:door HTTP/1.1".to_owned(), "400 Bad Request"),
        (format!("GET http://{server}/ HTTP/1.1"), "405 Method Not Allowed"),
    ] {
        let (_, said) = through(&address, &format!("{question}\r\n\r\n"));
        assert_eq!(said, format!("HTTP/1.1 {answer}"), "{question}");
    }
    tunnel.kill().unwrap();
    tunnel.wait().unwrap();
}

#[test]
fn a_program_goes_through_the_tunnel_and_says_how_it_ends() {
    let script = "echo \"$HTTPS_PROXY ${NO_PROXY-none}\"; exit 7";
    let mut program = command(&["tunnel", "example.com", "--", "sh", "-c", script]);
    let output = program.env("NO_PROXY", "example.com").output().unwrap();
    let said = String::from_utf8(output.stdout).unwrap();
    assert_eq!(output.status.code(), Some(7), "{said}");
    assert!(said.starts_with("http://127.0.0.1:") && said.ends_with(" none\n"), "{said}");
    let nowhere = command(&["tunnel", "example.com", "--interface", "nothing0", "--", "true"]).output().unwrap();
    assert_eq!(nowhere.status.code(), Some(2));
}

/// Whether this computer can say what the hops of its way are, or why not.
fn walks() -> bool {
    let program = std::path::Path::new("/usr/sbin/traceroute");
    let can = cfg!(target_os = "linux") || program.exists();
    if !can {
        eprintln!("skipped: there is no traceroute here");
    }
    can
}

#[test]
fn the_way_to_this_computer_is_one_hop() {
    if !walks() {
        return;
    }
    let arguments = ["probe", "route", "127.0.0.1", "--addresses", "--rounds", "2", "--every", "1ms"];
    let output = command(&arguments).output().unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{errors}");
    let found = lines(&output);
    let [whole, hop] = &found[..] else { panic!("{found:?}") };
    assert_eq!((whole.probe.as_str(), hop.probe.as_str()), ("net.route", "net.hop"));
    assert_eq!((samples(whole, "hops"), samples(whole, "last_hop")), (&[1.0, 1.0][..], &[1.0, 1.0][..]));
    assert_eq!((samples(whole, "rtt_ms").len(), samples(hop, "hop_ms").len()), (2, 2));
    assert_eq!((whole.labels["reached"].as_str(), whole.labels["route"].len()), ("yes", 16));
    assert_eq!((hop.labels["hop"].as_str(), hop.labels["private"].as_str()), ("1", "yes"));
    assert_eq!(hop.labels["address"].len(), 12);
    // Nobody looks at a pipe.
    assert!(errors.contains("only for a screen"), "{errors}");
    assert!(!errors.lines().any(|line| line.contains("hop  1") && line.contains("127.0.0.1")), "{errors}");

    // Another moment, the same way.
    let again = run(&["probe", "route", "127.0.0.1", "--rounds", "1"], 0);
    assert_eq!(again[0].labels["route"], whole.labels["route"]);
}

#[test]
fn two_ways_are_compared_without_their_hops() {
    if !walks() {
        return;
    }
    let arguments = ["compare", "--what", "route", "127.0.0.1", "127.0.0.1", "--rounds", "2", "--every", "1ms"];
    let found = run(&arguments, 0);
    let probes: Vec<_> = found.iter().map(|line| line.probe.as_str()).collect();
    assert_eq!(probes, ["net.route", "net.route", "net.compare"]);
    assert!(!found[2].labels.contains_key("this.route"), "the same way is no difference: {:?}", found[2]);
}

/// Two networks of its own with a router in the middle: `here` 10.77.1.2, the router 10.77.1.1 and 10.77.2.1, and the
/// server 10.77.2.2. All of it goes away with the shell.
#[cfg(target_os = "linux")]
const ROUTER: &str = r#"
set -e
# Each network lives while its `sleep` does, and no longer than this shell.
trap 'kill $router $server 2>/dev/null || true' EXIT
unshare --net sleep 60 & router=$!
unshare --net sleep 60 & server=$!
mine=$(readlink /proc/self/ns/net)
for one in $router $server; do
  tries=0
  while [ "$(readlink /proc/$one/ns/net)" = "$mine" ]; do
    tries=$((tries + 1)); [ $tries -lt 500 ] || { echo "no network of its own" >&2; exit 77; }
    sleep 0.01
  done
done
in_router="nsenter --net=/proc/$router/ns/net"
in_server="nsenter --net=/proc/$server/ns/net"
ip link add a0 type veth peer name a1 netns $router || exit 77
$in_router ip link add b0 type veth peer name b1 netns $server
ip addr add 10.77.1.2/24 dev a0; ip link set a0 up; ip link set lo up
$in_router ip addr add 10.77.1.1/24 dev a1; $in_router ip link set a1 up
$in_router ip addr add 10.77.2.1/24 dev b0; $in_router ip link set b0 up
$in_router sh -c 'echo 1 > /proc/sys/net/ipv4/ip_forward'
$in_server ip addr add 10.77.2.2/24 dev b1; $in_server ip link set b1 up
$in_server ip route add default via 10.77.2.1
ip route add default via 10.77.1.1
"$@"
"#;

/// Leaves a test out and says why. Not on GitHub, whose machines let us: there nobody would see that it stopped running.
#[cfg(target_os = "linux")]
fn leave_out(why: &str) {
    assert!(std::env::var_os("GITHUB_ACTIONS").is_none(), "it has to run here: {why}");
    eprintln!("skipped: {why}");
}

#[cfg(target_os = "linux")]
#[test]
fn a_router_in_the_middle_is_a_hop() {
    let inside = ["--user", "--map-root-user", "--net", "--mount-proc", "--pid", "--fork"];
    let can = Command::new("unshare").args(inside).args(["ip", "link"]).output();
    match can {
        Ok(output) if output.status.success() => {}
        Ok(output) => {
            let why = String::from_utf8_lossy(&output.stderr).into_owned();
            return leave_out(&format!("no network of its own without root here: {why}"));
        }
        Err(why) => return leave_out(&format!("no unshare here: {why}")),
    }
    let ask = |server: &str| {
        let mut command = Command::new("unshare");
        command.args(inside).args(["sh", "-c", ROUTER, "sh", env!("CARGO_BIN_EXE_cc-net")]);
        command.args(["probe", "route", server, "--rounds", "2", "--every", "300ms", "--timeout", "500ms"]);
        let output = command.env("CC_LAB_HOME", lab()).stdin(Stdio::null()).output().unwrap();
        (output.status.code(), lines(&output), String::from_utf8_lossy(&output.stderr).into_owned())
    };
    let (ends, found, errors) = ask("10.77.2.2");
    if ends == Some(77) {
        return leave_out(&format!("no pair of interfaces here: {errors}"));
    }
    assert_eq!(ends, Some(0), "{errors}");
    assert_eq!(samples(&found[0], "hops"), [2.0, 2.0], "{errors}");
    assert_eq!(found[0].labels["reached"], "yes");
    let hops = &found[1..];
    assert_eq!(hops.iter().map(|hop| hop.labels["hop"].as_str()).collect::<Vec<_>>(), ["1", "2"]);
    assert!(hops.iter().all(|hop| hop.labels["private"] == "yes" && samples(hop, "hop_ms").len() == 2));
    // The router is in no line, and nobody asked for its address.
    let all = format!("{}{errors}", serde_json::to_string(&found).unwrap());
    assert!(!all.contains("10.77.1.1"), "{all}");

    // Nobody is there, and the router says so in the end or says nothing. Either way it is where the way stops.
    let (ends, found, errors) = ask("10.77.2.9");
    assert_eq!(ends, Some(0), "{errors}");
    assert_eq!(found[0].labels["reached"], "no");
    assert_eq!((samples(&found[0], "rtt_ms"), samples(&found[0], "hops")), (&[][..], &[][..]));
    assert_eq!(found[1].labels["address"], hops[0].labels["address"]);
}

#[test]
fn it_says_how_it_reaches_the_network() {
    let output = command(&["how", "--json"]).output().unwrap();
    assert!(output.status.success());
    let reach: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(reach["ipv4"].is_object() && reach["ipv6"].is_object(), "{reach}");
    assert!(command(&["how"]).output().unwrap().status.success());
}

#[test]
fn an_interface_that_does_not_reach_is_not_taken_for_one_that_does() {
    let server = serve(|_, _| {}).to_string();
    let inside = if cfg!(target_os = "macos") { "lo0" } else { "lo" };
    let base = ["probe", "tcp", &server, "--rounds", "2", "--every", "1ms", "--interface"];
    let output = command(&[&base[..], &[inside]].concat()).output().unwrap();
    let line = &lines(&output)[0];
    assert_eq!(line.labels["interface"], inside);
    // An old Linux lets only root choose, and then it says so.
    assert!(
        samples(line, "connect_ms").len() == 2 || failures(line).contains_key("the system does not allow it"),
        "{line:?}"
    );
    assert_eq!(command(&[&base[..], &["nothing0"]].concat()).output().unwrap().status.code(), Some(2));
}
