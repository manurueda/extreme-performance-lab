//! The program, with a stand-in for ssh that starts a shell with another home, and once with a real server.
#![allow(missing_docs)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::{Duration, Instant};

struct Place {
    _all: tempfile::TempDir,
    /// The folder of the work, here.
    work: PathBuf,
    /// The home of the other machine.
    there: PathBuf,
    lab: PathBuf,
    ssh: PathBuf,
}

fn program(path: &Path, text: &str) {
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn place() -> Place {
    let all = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(all.path()).unwrap();
    let [work, there, lab] = ["work", "there", "lab"].map(|name| root.join(name));
    for folder in [&work.join("src"), &there, &lab] {
        std::fs::create_dir_all(folder).unwrap();
    }
    std::fs::write(work.join("src/a.txt"), "one\n").unwrap();
    std::fs::write(lab.join("hosts.toml"), "[host.mini]\naddress = \"mini.example\"\nfolder = \"~/work space\"\n")
        .unwrap();
    let ssh = root.join("ssh");
    // As the real one: it takes its options, and gives the last word to the shell of the user. That shell says hello.
    let text = format!(
        "#!/bin/sh\necho \"$@\" >> '{log}'\nwhile [ \"$1\" != -- ]; do shift; done\n\
         [ \"$2\" = mini.example ] || {{ echo 'Host key verification failed.' >&2; exit 255; }}\ncd '{home}'\necho hello from .profile\n\
         exec env -i HOME='{home}' PATH=/usr/bin:/bin /bin/sh -c \"$3\"\n",
        log = root.join("ssh.log").display(),
        home = there.display()
    );
    program(&ssh, &text);
    Place { _all: all, work, there, lab, ssh }
}

impl Place {
    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cc-remote"));
        command.current_dir(&self.work).arg("--lab").arg(&self.lab).arg("--ssh").arg(&self.ssh).args(arguments);
        command
    }

    fn remote(&self, arguments: &[&str]) -> Output {
        self.command(arguments).output().unwrap()
    }

    fn run(&self, more: &[&str], command: &[&str]) -> Output {
        let mut all = vec!["run", "--host", "mini"];
        all.extend(more);
        all.push("--");
        all.extend(command);
        self.remote(&all)
    }

    fn base(&self) -> PathBuf {
        self.there.join("work space")
    }

    fn runs_left(&self) -> usize {
        std::fs::read_dir(self.base().join("runs")).map_or(0, Iterator::count)
    }

    fn contents(&self) -> usize {
        std::fs::read_dir(self.base().join("blobs")).unwrap().count()
    }
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// How many bytes went.
fn sent(output: &Output) -> u64 {
    let said = err(output);
    let end = said.find(" bytes sent").unwrap_or_else(|| panic!("{said}"));
    said[..end].rsplit('(').next().unwrap().parse().unwrap()
}

const BUILD: &str = "mkdir -p out/deep; cat src/*.txt > out/deep/all; echo x > \"out/it's a \\$name\"; ln -s deep/all out/link; \
                     ln out/deep/all out/twin; printf '#!/bin/sh\\n' > out/tool; chmod +x out/tool; echo built; echo hm >&2";

#[test]
fn it_goes_and_comes_back_whole() {
    let place = place();
    let first = place.run(&["--input", "src", "--output", "out"], &["/bin/sh", "-c", BUILD]);
    assert_eq!((first.status.code(), out(&first).as_str()), (Some(0), "built\n"), "{}", err(&first));
    assert!(err(&first).contains("hm\n"));
    let made = place.work.join("out");
    for name in ["deep/all", "link", "twin"] {
        assert_eq!(std::fs::read_to_string(made.join(name)).unwrap(), "one\n", "{name}");
    }
    assert_eq!(std::fs::read_to_string(made.join("it's a $name")).unwrap(), "x\n");
    assert_eq!(std::fs::read_link(made.join("link")).unwrap(), Path::new("deep/all"));
    assert_eq!(std::fs::metadata(made.join("tool")).unwrap().permissions().mode() & 0o100, 0o100);
    assert_eq!((place.runs_left(), place.contents()), (0, 1));
    assert_eq!(std::fs::metadata(place.base().join("blobs")).unwrap().permissions().mode() & 0o777, 0o700);

    // What never may be forgotten, in the words that ssh got.
    let log = std::fs::read_to_string(place.ssh.with_file_name("ssh.log")).unwrap();
    assert!(log.contains("StrictHostKeyChecking=yes") && log.contains("ForwardAgent=no"), "{log}");
}

#[test]
fn only_what_is_missing_is_sent() {
    let place = place();
    let large: Vec<u8> = (0..500_000_u32).flat_map(|at| at.wrapping_mul(2_654_435_761).to_le_bytes()).collect();
    std::fs::write(place.work.join("src/large"), &large).unwrap();
    let ask = || place.run(&["--input", "src"], &["wc", "-c", "src/large", "src/a.txt"]);
    let first = ask();
    assert!(out(&first).contains("2000000"), "{}", err(&first));
    assert!(sent(&first) > 2_000_000);
    assert!(sent(&ask()) < 100_000);
    std::fs::write(place.work.join("src/a.txt"), "two\n").unwrap();
    assert!(sent(&ask()) < 100_000);
    assert_eq!(place.contents(), 3);

    // Somebody spoils what is kept there: it is sent again, and nobody notices.
    let mut spoiled = 0;
    for folder in std::fs::read_dir(place.base().join("blobs")).unwrap() {
        let file = folder.unwrap().path().join("large");
        if file.exists() {
            std::fs::write(file, "spoiled").unwrap();
            spoiled += 1;
        }
    }
    assert_eq!(spoiled, 1);
    let again = ask();
    assert!(out(&again).contains("2000000") && sent(&again) > 2_000_000, "{}", err(&again));
    assert_eq!(place.runs_left(), 0);
}

#[test]
fn many_files_in_many_folders() {
    let place = place();
    for at in 0..450 {
        let folder = place.work.join(format!("many/d{}", at % 3));
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(format!("f {at}.txt")), at.to_string()).unwrap();
    }
    program(&place.work.join("many/go.sh"), "#!/bin/sh\nfind many -type f | wc -l | tr -d ' '\n");
    let all = place.run(&["--input", "many"], &["./many/go.sh"]);
    assert_eq!(out(&all), "451\n", "{}", err(&all));
}

#[test]
fn nothing_is_interpreted_on_the_way() {
    let place = place();
    let words = ["$HOME", "`id`", "a  b", "it's", "\"q\"", "; exit 9", "*", "\\n", "-n", "", "new\nline", "!x", "ñ"];
    let mut command = vec!["printf", "[%s]"];
    command.extend(words);
    let said = place.run(&[], &command);
    assert_eq!(out(&said), words.map(|word| format!("[{word}]")).concat(), "{}", err(&said));

    let odd = "it's $(a) `name`; \"x\" *.txt";
    std::fs::write(place.work.join("src").join(odd), "odd\n").unwrap();
    let copy = "cp \"src/$1\" \"$1\" && cat \"$1\"";
    let back = place.run(&["--input", "src", "--output", odd], &["/bin/sh", "-c", copy, "sh", odd]);
    assert_eq!(out(&back), "odd\n", "{}", err(&back));
    assert_eq!(std::fs::read_to_string(place.work.join(odd)).unwrap(), "odd\n");
    std::fs::write(place.work.join("src/back\\slash"), "").unwrap();
    assert_eq!(place.run(&["--input", "src"], &["true"]).status.code(), Some(2));
}

#[test]
fn the_environment_is_clean() {
    let place = place();
    std::fs::write(
        place.lab.join("hosts.toml"),
        "[host.mini]\naddress = \"mini.example\"\nfolder = \"~/w\"\npath = [\"/opt/my tools\"]\nenv = { FLAVOUR = \"it's\" }\n",
    )
    .unwrap();
    let mut command = place.command(&["run", "--host", "mini", "--env", "TOKEN", "--env", "ABSENT", "--", "env"]);
    let all = command.env("TOKEN", "a $b 'c'").env("LEAK", "yes").output().unwrap();
    let text = out(&all);
    for line in ["TOKEN=a $b 'c'", "FLAVOUR=it's", "PATH=/opt/my tools:/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin"] {
        assert!(text.lines().any(|one| one == line), "{line}: {text}");
    }
    assert!(!text.contains("LEAK"), "{text}");
    let home = text.lines().find_map(|line| line.strip_prefix("HOME=")).unwrap();
    assert!(home.starts_with(place.there.join("w/runs").to_str().unwrap()), "{home}");
    assert!(err(&all).contains("ABSENT is not set here"));
    // The value does not go where everybody can see it.
    assert!(!std::fs::read_to_string(place.ssh.with_file_name("ssh.log")).unwrap().contains("$b"));
}

#[test]
fn failures_say_what_happened() {
    let place = place();
    let failed = place.run(&["--output", "log"], &["/bin/sh", "-c", "echo why > log; exit 9"]);
    assert_eq!(failed.status.code(), Some(9), "{}", err(&failed));
    assert_eq!(std::fs::read_to_string(place.work.join("log")).unwrap(), "why\n");
    assert_eq!(place.run(&[], &["/bin/sh", "-c", "kill -s KILL $$"]).status.code(), Some(137));
    assert_eq!(place.run(&[], &["no-such-program"]).status.code(), Some(127));
    let nothing = place.run(&["--output", "out"], &["true"]);
    assert_eq!(nothing.status.code(), Some(2));
    assert!(err(&nothing).contains("it did not make out"));
    let late = place.run(&["--timeout", "1"], &["/bin/sh", "-c", "trap '' TERM; while :; do sleep 0.1; done"]);
    assert!(err(&late).contains("its time was over") && late.status.code() != Some(0), "{}", err(&late));
    let sly = place.run(&["--output", "out"], &["ln", "-s", "/etc/passwd", "out"]);
    assert_eq!(sly.status.code(), Some(2));
    assert!(err(&sly).contains("outside of what the command makes"), "{}", err(&sly));
    assert!(std::fs::symlink_metadata(place.work.join("out")).is_err());
    let stubborn = place.run(&[], &["/bin/sh", "-c", "mkdir -p a/b && chmod 500 a"]);
    assert_eq!(stubborn.status.code(), Some(0));
    assert_eq!(place.runs_left(), 0);

    std::fs::write(place.lab.join("hosts.toml"), "[host.mini]\naddress = \"stranger.example\"\n").unwrap();
    let stranger = place.run(&[], &["true"]);
    assert_eq!(stranger.status.code(), Some(2));
    assert!(err(&stranger).contains("Host key verification failed"), "{}", err(&stranger));
}

/// Waits for something, and not for ever.
#[track_caller]
fn until(what: &str, mut fine: impl FnMut() -> bool) {
    let limit = Instant::now() + Duration::from_secs(60);
    while !fine() {
        assert!(Instant::now() < limit, "we waited a minute for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Whether a process goes on. A dead one that nobody has asked for yet does not.
fn alive(pid: &str) -> bool {
    let state = Command::new("ps").args(["-o", "stat=", "-p", pid]).output().unwrap();
    let state = String::from_utf8_lossy(&state.stdout).trim().to_owned();
    !state.is_empty() && !state.starts_with('Z')
}

#[test]
fn after_a_cut_nothing_is_left() {
    let place = place();
    let note = place.there.join("pid");
    let script = format!("echo $$ > '{0}.new'; mv '{0}.new' '{0}'; sleep 600", note.display());
    let mut command = place.command(&["run", "--host", "mini", "--input", "src", "--", "/bin/sh", "-c", &script]);
    let mut child = command.stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
    until("the command", || note.exists());
    let pid = std::fs::read_to_string(&note).unwrap().trim().to_owned();
    assert!(alive(&pid));
    assert_eq!(place.runs_left(), 1);
    child.kill().unwrap();
    child.wait().unwrap();
    until("the end of the command", || !alive(&pid));
    until("the folder to go", || place.runs_left() == 0);

    // What a machine that went down left behind goes the next time. No process has this number.
    let old = place.base().join("runs/r-old");
    std::fs::create_dir_all(old.join("work")).unwrap();
    std::fs::write(old.join("pid"), "999999999").unwrap();
    assert_eq!(place.run(&[], &["true"]).status.code(), Some(0));
    assert!(!old.exists());
}

#[test]
fn check_says_what_there_is() {
    let place = place();
    let check = place.remote(&["check", "--tool", "sh", "--json"]);
    assert_eq!(check.status.code(), Some(0), "{}{}", out(&check), err(&check));
    let said: serde_json::Value = serde_json::from_str(&out(&check)).unwrap();
    assert_eq!((&said["host"], &said["fit"]), (&"mini".into(), &"yes".into()), "{said}");
    assert!(said["cores"].as_u64().unwrap() > 0);
    let lacking = place.remote(&["check", "--tool", "no-such-tool"]);
    assert_eq!(lacking.status.code(), Some(1));
    assert!(out(&lacking).contains("no-such-tool: it is not there"));
    assert_eq!(place.remote(&["check", "--host", "maxi"]).status.code(), Some(2));
}

#[test]
fn comparing_says_whether_it_is_worth_it() {
    let place = place();
    let all =
        place.run(&["--input", "src", "--output", "out", "--compare", "--samples", "2"], &["cp", "src/a.txt", "out"]);
    // The way costs more than copying a file, and that is an answer: no.
    assert_eq!(all.status.code(), Some(1), "{}", err(&all));
    assert!(out(&all).contains("it costs") && out(&all).contains("the way"), "{}", out(&all));
    assert!(!place.work.join("out").exists());
    let failed = place.run(&["--compare"], &["false"]);
    assert_eq!(failed.status.code(), Some(2));
}

#[test]
fn the_probe_measures_the_way() {
    let place = place();
    let probe = place.remote(&["probe", "--samples", "2", "--bytes", "300000"]);
    let all: Vec<lab_core::measure::Measure> =
        out(&probe).lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    let many = |at: usize, metric: &str| all[at].metrics[metric].samples.len();
    assert_eq!((many(0, "wall_ms"), many(1, "wall_ms"), many(2, "sent_bytes_per_s")), (2, 20, 2), "{all:?}");
}

#[test]
fn a_measure_does_not_say_the_address() {
    let place = place();
    std::fs::write(place.lab.join("hosts.toml"), "[host.mini]\naddress = \"private.example\"\n").unwrap();
    let probe = out(&place.remote(&["probe", "--samples", "1", "--bytes", "10"]));
    assert!(probe.contains("mini does not answer") && !probe.contains("private.example"), "{probe}");
}

/// A server of ours on this machine, as the user that runs the tests. It ends with the test.
struct Server(std::process::Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn a_real_server() {
    let sshd = Path::new("/usr/sbin/sshd");
    if !cfg!(target_os = "linux") || !sshd.exists() {
        // The Linux machines of GitHub have one, so there this test cannot go away without anybody seeing it.
        assert!(!cfg!(target_os = "linux") || std::env::var_os("GITHUB_ACTIONS").is_none(), "there is no sshd");
        eprintln!("skipped: only where a user can start /usr/sbin/sshd");
        return;
    }
    let place = place();
    let keys = place.lab.join("keys");
    std::fs::create_dir(&keys).unwrap();
    std::fs::set_permissions(&keys, std::fs::Permissions::from_mode(0o700)).unwrap();
    for name in ["host", "user", "other"] {
        let mut make = Command::new("ssh-keygen");
        make.args(["-q", "-t", "ed25519", "-N", "", "-C", name, "-f"]).arg(keys.join(name));
        assert!(make.status().unwrap().success());
    }
    std::fs::copy(keys.join("user.pub"), keys.join("authorized")).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
    let at = keys.display();
    let config = format!(
        "Port {port}\nListenAddress 127.0.0.1\nHostKey {at}/host\nAuthorizedKeysFile {at}/authorized\nPidFile none\n\
         StrictModes no\nUsePAM no\nPasswordAuthentication no\nKbdInteractiveAuthentication no\n"
    );
    std::fs::write(keys.join("sshd_config"), config).unwrap();
    let log = std::fs::File::create(keys.join("log")).unwrap();
    let mut server = Command::new(sshd);
    server.args(["-D", "-e", "-f"]).arg(keys.join("sshd_config")).stderr(log);
    let _server = Server(server.spawn().unwrap());
    until("the server", || std::net::TcpStream::connect(("127.0.0.1", port)).is_ok());

    let known = |name: &str| {
        let key = std::fs::read_to_string(keys.join(format!("{name}.pub"))).unwrap();
        std::fs::write(keys.join("known"), format!("[127.0.0.1]:{port} {key}")).unwrap();
    };
    let hosts = format!(
        "[host.real]\naddress = \"127.0.0.1\"\nport = {port}\nidentity = \"keys/user\"\nknown_hosts = \"keys/known\"\n\
         folder = \"{}\"\n",
        place.base().display()
    );
    std::fs::write(place.lab.join("hosts.toml"), hosts).unwrap();
    let ask = || {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cc-remote"));
        command.current_dir(&place.work).arg("--lab").arg(&place.lab).args(["run", "--host", "real", "--input", "src"]);
        command.args(["--output", "out", "--", "/bin/sh", "-c", BUILD]).output().unwrap()
    };
    known("host");
    let fine = ask();
    let server_said = || std::fs::read_to_string(keys.join("log")).unwrap();
    assert_eq!((fine.status.code(), out(&fine).as_str()), (Some(0), "built\n"), "{}{}", err(&fine), server_said());
    assert_eq!(std::fs::read_to_string(place.work.join("out/link")).unwrap(), "one\n");
    assert_eq!(place.runs_left(), 0);

    // Somebody else answers at that address.
    std::fs::remove_dir_all(place.work.join("out")).unwrap();
    known("other");
    let stranger = ask();
    assert_eq!(stranger.status.code(), Some(2));
    assert!(err(&stranger).to_lowercase().contains("host key"), "{}", err(&stranger));
    assert!(!place.work.join("out").exists());
}
