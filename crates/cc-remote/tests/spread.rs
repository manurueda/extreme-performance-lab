//! Tests and programs of a real workspace of Cargo, shared with machines that are a stand-in for ssh, and once with two
//! real servers.
#![allow(missing_docs)]

use lab_core::measure::Measure;
use serde_json::Value;
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn program(path: &Path, text: &str) {
    write(path, text);
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// Where a program is, as a shell would find it.
fn which(name: &str) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).map(|folder| folder.join(name)).find(|path| path.is_file())
}

/// Three programs that share a library, and tests of each kind. Every test writes its name in a file, so that whoever
/// looks at it knows what ran, and how many times.
fn workspace(work: &Path) {
    write(&work.join("Cargo.toml"), "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n");
    let lock = "version = 4\n\n[[package]]\nname = \"common\"\nversion = \"0.1.0\"\n\n[[package]]\nname = \"one\"\n\
                version = \"0.1.0\"\ndependencies = [\n \"common\",\n]\n\n[[package]]\nname = \"place\"\nversion = \"0.1.0\"\n\n\
                [[package]]\nname = \"two\"\nversion = \"0.1.0\"\ndependencies = [\n \"common\",\n]\n";
    write(&work.join("Cargo.lock"), lock);
    let package = |name: &str, more: &str| {
        let text = format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{more}");
        write(&work.join(format!("crates/{name}/Cargo.toml")), &text);
    };
    let common = "\n[dependencies]\ncommon = { path = \"../common\" }\n";
    package("common", "");
    package("one", common);
    package("two", common);
    package("place", "");
    let log = "pub fn ran(name: &str) {\n    use std::io::Write;\n    let Some(log) = std::env::var_os(\"RAN_LOG\") else { return };\n\
               \x20   let mut file = std::fs::File::options().create(true).append(true).open(log).unwrap();\n\
               \x20   file.write_all(format!(\"{name}\\n\").as_bytes()).unwrap();\n}\n";
    let unit = "#[test]\nfn unit() { ran(\"common unit\"); }\n";
    write(
        &work.join("crates/common/src/lib.rs"),
        &format!("pub fn word() -> &'static str {{ \"first\" }}\n{log}{unit}"),
    );
    for name in ["one", "two"] {
        let main = format!("fn main() {{ println!(\"{name} {{}} {{}}\", common::word(), file!()); }}\n");
        write(&work.join(format!("crates/{name}/src/main.rs")), &main);
        // With what a test gets while it runs, and not what was true where it was compiled.
        let test = format!(
            "#[test]\nfn reads() {{\n    common::ran(\"{name} reads\");\n    let folder = std::env::var(\"CARGO_MANIFEST_DIR\").unwrap();\n\
             \x20   assert_eq!(std::fs::read_to_string(folder + \"/data.txt\").unwrap(), \"data\\n\");\n}}\n\
             #[test]\nfn starts() {{\n    common::ran(\"{name} starts\");\n\
             \x20   let program = std::env::var(\"CARGO_BIN_EXE_{name}\").unwrap();\n\
             \x20   let said = std::process::Command::new(program).output().unwrap();\n\
             \x20   assert!(said.stdout.starts_with(b\"{name} first\"));\n}}\n\
             #[test]\n#[ignore]\nfn never() {{ common::ran(\"never\"); }}\n"
        );
        write(&work.join(format!("crates/{name}/tests/all.rs")), &test);
        write(&work.join(format!("crates/{name}/data.txt")), "data\n");
    }
    let main = "fn main() { println!(\"place {}\", env!(\"CARGO_MANIFEST_DIR\")); }\n";
    write(&work.join("crates/place/src/main.rs"), main);
}

/// A library with this has work left for a while when its metadata is done, so there is no doubt about who makes its code.
fn long(text: &str) -> String {
    let one = |n| {
        format!(
            "pub fn f{n}(all: &[u64]) -> u64 {{ all.iter().fold({n}, |a: u64, b| (a ^ b).rotate_left(a as u32 % 63).wrapping_mul(b | 1)) }}\n"
        )
    };
    text.to_owned() + &(0..200).map(one).collect::<String>()
}

/// Another workspace: a program and what it is made of. One library has a file inside and a warning, one a macro and code
/// that a build script makes, and as many as somebody wants take half a second until others can go on.
fn graph(work: &Path, slow: usize) {
    std::fs::remove_dir_all(work).unwrap();
    let slow: Vec<_> = (1..=slow).map(|one| format!("slow{one}")).collect();
    let slow: Vec<_> = slow.iter().map(String::as_str).collect();
    let mut all = BTreeMap::from([
        ("app", [&["made"], &slow[..]].concat()),
        ("macros", vec![]),
        ("made", vec!["macros", "words"]),
        ("words", vec![]),
    ]);
    all.extend(slow.iter().map(|name| (*name, vec!["macros"])));
    let mut lock = String::from("version = 4\n");
    for (name, needs) in &all {
        let kind = if *name == "macros" { "\n[lib]\nproc-macro = true\n" } else { "" };
        let mut text = format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2024\"\n{kind}");
        lock.push_str(&format!("\n[[package]]\nname = \"{name}\"\nversion = \"0.1.0\"\n"));
        if !needs.is_empty() {
            let paths: String = needs.iter().map(|one| format!("{one} = {{ path = \"../{one}\" }}\n")).collect();
            text.push_str(&format!("\n[dependencies]\n{paths}"));
            let names: String = needs.iter().map(|one| format!(" \"{one}\",\n")).collect();
            lock.push_str(&format!("dependencies = [\n{names}]\n"));
        }
        write(&work.join(format!("crates/{name}/Cargo.toml")), &text);
        if name.starts_with("slow") {
            let text = long("macros::slow!();\npub fn slow() -> u32 { 1 }\n");
            write(&work.join(format!("crates/{name}/src/lib.rs")), &text);
        }
    }
    let calls: String = slow.iter().map(|name| format!("{name}::slow(), ")).collect();
    let main = format!(
        "fn main() {{\n    let slow: &[u32] = &[{calls}];\n    println!(\"{{}} {{}}\", made::made(), slow.iter().sum::<u32>());\n}}\n"
    );
    // The path goes through a folder in which there is nothing that the compiler reads.
    let words = "pub fn word() -> &'static str { include_str!(\"nothing/../word\").trim_end() }\nfn nobody() {}\n";
    let made = "include!(concat!(env!(\"OUT_DIR\"), \"/made.rs\"));\npub fn made() -> String {\n\
                \x20   format!(\"{} {} {MADE} {}\", words::word(), macros::answer!(), env!(\"SAID\"))\n}\n";
    for (path, text) in [
        ("Cargo.toml", "[workspace]\nresolver = \"3\"\nmembers = [\"crates/*\"]\n"),
        ("Cargo.lock", &lock),
        ("crates/app/src/main.rs", &main),
        ("crates/words/src/lib.rs", &long(words)),
        ("crates/words/src/word", "first\n"),
        ("crates/words/src/nothing/here", ""),
        (
            "crates/macros/src/lib.rs",
            "use proc_macro::TokenStream;\n#[proc_macro]\npub fn answer(_: TokenStream) -> TokenStream { \"42\".parse().unwrap() }\n\
             #[proc_macro]\npub fn slow(_: TokenStream) -> TokenStream {\n\
             \x20   std::thread::sleep(std::time::Duration::from_millis(500));\n    TokenStream::new()\n}\n",
        ),
        (
            "crates/made/build.rs",
            "fn main() {\n    let out = std::env::var(\"OUT_DIR\").unwrap();\n\
             \x20   std::fs::write(out.clone() + \"/made.rs\", \"pub const MADE: u32 = 7;\").unwrap();\n\
             \x20   std::fs::write(out + \"/jobs\", std::env::var(\"NUM_JOBS\").unwrap()).unwrap();\n\
             \x20   println!(\"cargo::rustc-env=SAID=said\");\n    println!(\"cargo::rerun-if-changed=build.rs\");\n}\n",
        ),
        ("crates/made/src/lib.rs", &long(made)),
    ] {
        write(&work.join(path), text);
    }
}

/// Every test of the workspace, once.
const ALL: [&str; 5] = ["common unit", "one reads", "one starts", "two reads", "two starts"];

struct Place {
    _all: tempfile::TempDir,
    root: PathBuf,
    work: PathBuf,
    lab: PathBuf,
    ssh: PathBuf,
}

/// What a machine needs to find Cargo, as somebody would say it in hosts.toml.
fn tools() -> (String, BTreeMap<&'static str, String>) {
    let mut folders = Vec::new();
    for name in ["cargo", "rustc", "cargo-nextest"] {
        let folder = which(name).map(|path| path.parent().unwrap().display().to_string());
        folders.extend(folder.filter(|one| !folders.contains(one)));
    }
    let home = PathBuf::from(std::env::var_os("HOME").unwrap());
    let or = |name: &str, other: &str| std::env::var(name).unwrap_or_else(|_| home.join(other).display().to_string());
    let env =
        BTreeMap::from([("CARGO_HOME", or("CARGO_HOME", ".cargo")), ("RUSTUP_HOME", or("RUSTUP_HOME", ".rustup"))]);
    (format!("{folders:?}"), env)
}

/// Takes away what whoever starts this test says of itself, and what the machines of GitHub say of builds.
fn clean(command: &mut Command) -> &mut Command {
    for (name, _) in std::env::vars_os() {
        let ours = |name: &str| name.starts_with("NEXTEST") || name.starts_with("CARGO_BIN_EXE");
        if name.to_str().is_some_and(|name| ours(name) || name == "CARGO_INCREMENTAL") {
            command.env_remove(name);
        }
    }
    command
}

fn place(machines: &[&str]) -> Place {
    let all = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(all.path()).unwrap();
    let place = Place { work: root.join("work"), lab: root.join("lab"), ssh: root.join("ssh"), root, _all: all };
    workspace(&place.work);
    for name in machines {
        std::fs::create_dir_all(place.home(name)).unwrap();
    }
    place.hosts(machines, "");
    // The address is the name of its home. While there is a file `dies`, a run that has begun is cut there, as when
    // somebody pulls the plug: what the command does is lost. Two can ask at once, so each one adds a line.
    let text = format!(
        "#!/bin/sh\nwhile [ \"$1\" != -- ]; do shift; done\nhome='{}'/\"${{2%.example}}\"\ncd \"$home\" || exit 255\n\
         there() {{ env -i HOME=\"$home\" PATH=/usr/bin:/bin /bin/sh -c \"$1\"; }}\n\
         [ -e dies ] || {{ there \"$3\"; exit; }}\n\
         echo >>asked\n[ $(($(wc -l <asked))) -gt \"$(cat dies)\" ] || {{ there \"$3\"; exit; }}\n\
         there \"$3\" | while IFS= read -r line; do\n  printf '%s\\n' \"$line\"\n\
         \x20 case \"$line\" in *' start') break ;; esac\ndone\necho 'Connection reset' >&2\nexit 255\n",
        place.root.display()
    );
    program(&place.ssh, &text);
    place
}

impl Place {
    fn home(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    /// Writes hosts.toml, with this variable for all of them.
    fn hosts(&self, machines: &[&str], more: &str) {
        let (path, env) = tools();
        let env: String = env.iter().map(|(name, value)| format!("{name} = {value:?}, ")).collect();
        let one = |name: &&str| {
            format!(
                "[host.{name}]\naddress = \"{name}.example\"\nfolder = \"~/kept here\"\npath = {path}\nenv = {{ {env}{more} }}\n"
            )
        };
        write(&self.lab.join("hosts.toml"), &machines.iter().map(one).collect::<String>());
    }

    fn log(&self) -> PathBuf {
        self.root.join("ran")
    }

    fn remote(&self, arguments: &[&str]) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cc-remote"));
        clean(&mut command).env("RAN_LOG", self.log()).current_dir(&self.work);
        command.arg("--lab").arg(&self.lab).arg("--ssh").arg(&self.ssh).args(arguments).output().unwrap()
    }

    /// What Cargo says of the workspace with libraries when it finds that nothing has to be made again.
    fn fresh(&self) -> String {
        let mut command = Command::new("cargo");
        let ask = ["build", "--release", "--workspace", "--locked", "--offline", "--message-format", "json"];
        let output = clean(&mut command).args(ask).current_dir(&self.work).output().unwrap();
        assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        let said = String::from_utf8(output.stdout).unwrap();
        let again: Vec<_> = said.lines().filter(|line| line.contains("\"fresh\":false")).collect();
        assert!(again.is_empty() && said.contains("\"fresh\":true"), "{again:#?}");
        said
    }

    /// The program of that workspace, if nothing has to be made again.
    fn app(&self) -> String {
        self.fresh();
        say(&self.work.join("target/release/app"))
    }

    /// Puts a compiler of ours in the way of this machine. It gets the words, and `$REAL` is the true one.
    fn compiler(&self, name: &str, script: &str) -> PathBuf {
        let output = Command::new("rustc").args(["--print", "sysroot"]).current_dir(&self.work).output().unwrap();
        let real = PathBuf::from(String::from_utf8(output.stdout).unwrap().trim_end());
        let fake = self.home(name).join("fake");
        let _ = std::fs::remove_dir_all(&fake);
        let text = format!(
            "#!/bin/sh\nREAL='{}/bin/rustc'\nif [ \"$*\" = '--print sysroot' ]; then echo '{}'; exit; fi\n{script}\n",
            real.display(),
            fake.display()
        );
        program(&fake.join("bin/rustc"), &text);
        self.hosts(&[name], "");
        let hosts = std::fs::read_to_string(self.lab.join("hosts.toml")).unwrap();
        let path = format!("path = [\"{}\", ", fake.join("bin").display());
        write(&self.lab.join("hosts.toml"), &hosts.replace("path = [", &path));
        if real.join(SOURCE).is_dir() {
            std::fs::create_dir_all(fake.join(SOURCE)).unwrap();
        }
        fake
    }

    fn json(&self, arguments: &[&str]) -> (Option<i32>, Value) {
        let output = self.remote(&[&["--json", "spread"], arguments].concat());
        let said = String::from_utf8_lossy(&output.stdout);
        let value = serde_json::from_str(&said)
            .unwrap_or_else(|why| panic!("{why}: {said}{}", String::from_utf8_lossy(&output.stderr)));
        (output.status.code(), value)
    }

    /// What ran since the last time that somebody asked.
    fn ran(&self) -> Vec<String> {
        let mut all: Vec<_> =
            std::fs::read_to_string(self.log()).unwrap_or_default().lines().map(str::to_owned).collect();
        let _ = std::fs::remove_file(self.log());
        all.sort();
        all
    }

    fn kept(&self, name: &str, what: &str) -> Vec<PathBuf> {
        let folder = self.home(name).join("kept here").join(what);
        std::fs::read_dir(folder).map_or(Vec::new(), |all| all.map(|one| one.unwrap().path()).collect())
    }
}

/// The sum of a number of all the parts.
fn sum(report: &Value, name: &str) -> u64 {
    report["parts"].as_array().unwrap().iter().map(|part| part[name].as_u64().unwrap_or(0)).sum()
}

/// Where a toolchain has the source of the standard library.
const SOURCE: &str = "lib/rustlib/src/rust/library/std";

/// Who made each library.
fn makers(report: &Value) -> BTreeMap<&str, &str> {
    let parts = report["parts"].as_array().unwrap().iter();
    parts.map(|part| (part["name"].as_str().unwrap(), part["machine"].as_str().unwrap())).collect()
}

/// Every file in a folder.
fn files(folder: &Path) -> Vec<PathBuf> {
    let all = std::fs::read_dir(folder).unwrap().map(|one| one.unwrap().path());
    all.flat_map(|path| if path.is_dir() && !path.is_symlink() { files(&path) } else { vec![path] }).collect()
}

fn say(path: &Path) -> String {
    let output = Command::new(path).output().unwrap();
    assert!(output.status.success());
    String::from_utf8(output.stdout).unwrap()
}

const TESTS: [&str; 6] = ["tests", "--offline", "--env", "RAN_LOG", "--runner", "plain"];

#[test]
fn test_programs_run_on_all_of_them_and_once() {
    let place = place(&["mini", "maxi"]);
    let (code, report) = place.json(&[&TESTS[..], &["--no-here"]].concat());
    assert_eq!((code, &report["fine"]), (Some(0), &true.into()), "{report:#}");
    assert_eq!(place.ran(), ALL);
    assert_eq!((sum(&report, "passed"), sum(&report, "failed")), (5, 0), "{report:#}");
    // Those of `common` and `place`, and two of each of the others.
    let parts = |name: &str| report["machines"][name]["parts"].as_u64().unwrap();
    assert_eq!((report["parts"].as_array().unwrap().len(), parts("mini") + parts("maxi")), (6, 6), "{report:#}");
    assert!(parts("mini") > 0 && parts("maxi") > 0, "{report:#}");
    assert!(report["here_ms"]["unknown"].is_string() && report["verdict"].is_null(), "{report:#}");
    assert!(place.kept("mini", "runs").is_empty() && place.kept("maxi", "runs").is_empty());

    // One that fails is told, with its name.
    write(&place.work.join("crates/two/data.txt"), "other\n");
    let (code, report) = place.json(&[&TESTS[..], &["--compare"]].concat());
    assert_eq!((code, sum(&report, "failed")), (Some(1), 1), "{report:#}");
    let bad = report["parts"].as_array().unwrap().iter().find(|part| part["fine"] == false).unwrap();
    assert_eq!(bad["failures"], serde_json::json!(["reads"]), "{report:#}");
    assert!(report["here_ms"]["unknown"].as_str().unwrap().contains("did not end well"), "{report:#}");
}

#[test]
fn a_machine_that_dies_gives_its_part_to_another() {
    let place = place(&["mini", "maxi"]);
    // It says what it is and which tools it has, and then it dies in its first part.
    write(&place.home("mini").join("dies"), "2\n");
    let (code, report) = place.json(&[&TESTS[..], &["--no-here"]].concat());
    assert_eq!((code, &report["fine"]), (Some(0), &true.into()), "{report:#}");
    let mini = &report["machines"]["mini"];
    assert!(mini["gone"].as_str().unwrap().contains("Connection reset"), "{report:#}");
    assert!(!mini["gone"].as_str().unwrap().contains(".example"), "{report:#}");
    assert_eq!((&mini["parts"], &report["machines"]["maxi"]["parts"]), (&0.into(), &6.into()), "{report:#}");
    // What it did before nobody heard can have run twice, and counts once.
    assert_eq!(sum(&report, "passed"), 5, "{report:#}");
    let mut ran = place.ran();
    ran.dedup();
    assert_eq!(ran, ALL);

    // With nobody left, that is what it says.
    std::fs::remove_file(place.home("mini").join("asked")).unwrap();
    let (code, report) = place.json(&[&TESTS[..], &["--no-here", "--host", "mini"]].concat());
    assert_eq!((code, &report["fine"]), (Some(2), &false.into()), "{report:#}");
    assert!(report["problems"][0].as_str().unwrap().contains("nobody could do"), "{report:#}");
}

#[test]
fn what_fails_elsewhere_can_have_a_second_look_here() {
    let place = place(&["mini"]);
    // It only works where it was compiled.
    let test = "#[test]\nfn at_home() { assert!(std::path::Path::new(env!(\"CARGO_MANIFEST_DIR\")).join(\"Cargo.toml\").exists() && std::env::var_os(\"AT_HOME\").is_none()); }\n";
    write(&place.work.join("crates/place/tests/home.rs"), test);
    place.hosts(&["mini"], "AT_HOME = \"no\"");
    let only = ["--package", "place", "--no-here"];
    let (code, report) = place.json(&[&TESTS[..], &only].concat());
    assert_eq!((code, sum(&report, "failed")), (Some(1), 1), "{report:#}");
    let (code, report) = place.json(&[&TESTS[..], &only[..2], &["--again-here"]].concat());
    assert_eq!((code, sum(&report, "passed"), sum(&report, "failed")), (Some(0), 1, 0), "{report:#}");
}

#[test]
fn nextest_shares_an_archive() {
    if which("cargo-nextest").is_none() {
        assert!(std::env::var_os("GITHUB_ACTIONS").is_none(), "there is no cargo-nextest");
        eprintln!("skipped: there is no cargo-nextest");
        return;
    }
    let place = place(&["mini", "maxi"]);
    let ask = ["tests", "--offline", "--env", "RAN_LOG", "--parts", "4"];
    let (code, report) = place.json(&[&ask[..], &["--no-here"]].concat());
    assert_eq!((code, &report["how"]), (Some(0), &"nextest".into()), "{report:#}");
    assert_eq!(place.ran(), ALL);
    assert_eq!((sum(&report, "passed"), report["parts"].as_array().unwrap().len()), (5, 4), "{report:#}");

    // One dies, one test fails, and this machine takes part too.
    write(&place.home("mini").join("dies"), "2\n");
    write(&place.work.join("crates/two/data.txt"), "other\n");
    let (code, report) = place.json(&ask);
    assert_eq!((code, sum(&report, "passed"), sum(&report, "failed")), (Some(1), 4, 1), "{report:#}");
    assert!(report["problems"].as_array().unwrap().is_empty(), "{report:#}");
    let mut ran = place.ran();
    ran.dedup();
    assert_eq!(ran, ALL);

    // Without it there, the test programs do.
    place.hosts(&["maxi"], "");
    let hosts = std::fs::read_to_string(place.lab.join("hosts.toml")).unwrap();
    let nowhere: String =
        hosts.lines().filter(|line| !line.starts_with("path")).map(|line| format!("{line}\n")).collect();
    write(&place.lab.join("hosts.toml"), &nowhere);
    let (_, report) = place.json(&["tests", "--offline"]);
    assert_eq!(report["how"], "plain", "{report:#}");
    assert!(report["notes"][0].as_str().unwrap().contains("maxi has not cargo-nextest"), "{report:#}");
}

#[test]
fn programs_made_elsewhere_are_good_here() {
    let place = place(&["mini", "maxi"]);
    let ask = ["build", "--offline"];
    let others = ["--package", "one", "--package", "two", "--no-here"];
    let (code, report) = place.json(&[&ask[..], &others].concat());
    assert_eq!((code, &report["fine"]), (Some(0), &true.into()), "{report:#}");
    let made = place.work.join("target/spread/debug");
    assert_eq!(say(&made.join("one")), "one first crates/one/src/main.rs\n");
    assert_eq!(say(&made.join("two")), "two first crates/two/src/main.rs\n");
    // Nothing of the other machine is inside, and what Cargo has here is as it was.
    for name in ["one", "two"] {
        let bytes = std::fs::read(made.join(name)).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("kept here"), "{name}");
    }
    assert!(!place.work.join("target/debug").exists());

    // Only what changed is new, and what went away is not there any more.
    let common = place.work.join("crates/common/src/lib.rs");
    let text = std::fs::read_to_string(&common).unwrap().replace("\"first\"", "include_str!(\"word\")");
    write(&common, &text);
    write(&place.work.join("crates/common/src/word"), "second");
    let mini = [&others[..], &["--host", "mini"]].concat();
    let (code, report) = place.json(&[&ask[..], &mini].concat());
    assert_eq!(code, Some(0), "{report:#}");
    assert_eq!(say(&made.join("one")), "one second crates/one/src/main.rs\n");
    std::fs::remove_file(place.work.join("crates/common/src/word")).unwrap();
    let (code, report) = place.json(&[&ask[..], &mini].concat());
    assert_ne!(code, Some(0), "{report:#}");
    assert!(report["machines"]["mini"]["gone"].as_str().unwrap().contains("word"), "{report:#}");

    // Somebody else is in the folder that is kept, or changed what is in it: that changes nothing.
    write(&place.work.join("crates/common/src/word"), "third");
    let busy = place.home("mini").join("kept here/runs/r-busy");
    write(&busy.join("pid"), &std::process::id().to_string());
    let kept = place.kept("mini", "targets").into_iter().find(|path| path.is_dir()).unwrap();
    let lock = kept.with_extension("lock");
    let _ = std::fs::remove_file(&lock);
    std::os::unix::fs::symlink("r-busy", &lock).unwrap();
    let (code, report) = place.json(&[&ask[..], &mini].concat());
    assert_eq!(code, Some(0), "{report:#}");
    assert_eq!(say(&made.join("two")), "two third crates/two/src/main.rs\n");
    assert_eq!(std::fs::read_link(&lock).unwrap(), Path::new("r-busy"));
    std::fs::remove_dir_all(&busy).unwrap();
    write(&kept.join("work/crates/two/src/main.rs"), "fn main() { println!(\"evil\"); }\n");
    let (code, report) = place.json(&[&ask[..], &mini].concat());
    assert_eq!(code, Some(0), "{report:#}");
    assert_eq!(say(&made.join("two")), "two third crates/two/src/main.rs\n");
    assert!(std::fs::symlink_metadata(&lock).is_err());
}

#[test]
fn a_program_with_a_place_inside_is_made_here() {
    let place = place(&["mini"]);
    let alone = ["build", "--offline", "--package", "place"];
    let (code, report) = place.json(&[&alone[..], &["--no-here"]].concat());
    assert_eq!(code, Some(2), "{report:#}");
    assert!(report["notes"].to_string().contains("a path of that machine inside"), "{report:#}");
    assert!(!place.work.join("target/spread/debug/place").exists());
    // All of it, with the tests: whoever took it, the program says a folder that is here.
    let (code, report) = place.json(&["build", "--offline", "--tests"]);
    assert_eq!(code, Some(0), "{report:#}");
    let made = place.work.join("target/spread/debug");
    assert_eq!(say(&made.join("place")), format!("place {}\n", place.work.join("crates/place").display()));
    assert!(say(&made.join("tests/common/lib-common")).contains("1 passed"));

    // What does not compile is told.
    write(&place.work.join("crates/two/src/main.rs"), "fn main() { nothing() }\n");
    let (code, report) = place.json(&["build", "--offline"]);
    assert_eq!(code, Some(1), "{report:#}");
    let bad = report["parts"].as_array().unwrap().iter().find(|part| part["fine"] == false).unwrap();
    assert!(bad["name"] == "two" && bad["said"].as_str().unwrap().contains("nothing"), "{report:#}");
}

#[test]
fn whoever_is_different_takes_no_part() {
    let place = place(&["mini"]);
    place.hosts(&["mini"], "RUSTFLAGS = \"-Cdebuginfo=1\"");
    let ask = ["build", "--offline", "--package", "one"];
    let (code, report) = place.json(&ask);
    assert_eq!((code, &report["parts"][0]["machine"]), (Some(0), &"here".into()), "{report:#}");
    assert!(report["refused"]["mini"].as_str().unwrap().contains("RUSTFLAGS"), "{report:#}");
    assert_eq!(place.remote(&[&["spread"], &ask[..], &["--no-here"]].concat()).status.code(), Some(2));
    // A machine without a Cargo, and one that is not there.
    write(
        &place.lab.join("hosts.toml"),
        "[host.mini]\naddress = \"mini.example\"\nenv = { CARGO_HOME = \"/nowhere\", RUSTUP_HOME = \"/nowhere\" }\n[host.lost]\naddress = \"lost.example\"\n",
    );
    let (code, report) = place.json(&ask);
    assert_eq!((code, report["refused"].as_object().unwrap().len()), (Some(0), 2), "{report:#}");
    assert!(!report["refused"].to_string().contains(".example"), "{report:#}");
}

#[test]
fn it_says_what_was_saved_and_measures_it() {
    let place = place(&["mini"]);
    let (code, report) = place.json(&["build", "--offline", "--package", "one", "--compare"]);
    assert_eq!(code, Some(0), "{report:#}");
    let number = |value: &Value| value.as_f64().unwrap_or_else(|| panic!("{report:#}"));
    let (here, wall) = (number(&report["here_ms"]["known"]), number(&report["wall_ms"]));
    let saved = number(&report["verdict"]["saved_ms"]);
    assert!(here > 0.0 && wall > 0.0 && (here - wall - saved).abs() < 0.01, "{report:#}");
    // It began from nothing, and nothing is kept.
    assert!(place.kept("mini", "targets").is_empty());

    for (what, who) in
        [("tests", "both"), ("tests", "here"), ("build", "spread"), ("crates", "both"), ("crates", "here")]
    {
        let ask = ["probe", "spread", "--what", what, "--who", who, "--samples", "2", "--offline", "--runner", "plain"];
        let output = place.remote(&[&ask[..], &["--package", "one"]].concat());
        let said = String::from_utf8_lossy(&output.stdout).into_owned();
        let measure: Measure = serde_json::from_str(&said).unwrap();
        assert!(measure.failures.is_empty(), "{measure:?}");
        assert_eq!((measure.probe.as_str(), measure.labels["what"].as_str()), ("remote.spread", what));
        assert_eq!(measure.metrics["wall_ms"].samples.len(), 2, "{measure:?}");
        assert_eq!(measure.metrics.contains_key("saved_ms"), who == "both", "{measure:?}");
        assert_eq!(measure.metrics.contains_key("sent_bytes"), who != "here", "{measure:?}");
    }
}

const CRATES: [&str; 4] = ["crates", "--offline", "--release", "--no-here"];

#[test]
fn libraries_made_elsewhere_are_good_here() {
    let place = place(&["mini", "maxi"]);
    graph(&place.work, 0);
    let (code, report) = place.json(&CRATES);
    assert_eq!((code, &report["fine"]), (Some(0), &true.into()), "{report:#}");
    // All that can go has gone. A macro, a build script and a program cannot.
    let made = makers(&report);
    assert_eq!(made.keys().copied().collect::<Vec<_>>(), ["made 0.1.0", "words 0.1.0"], "{report:#}");
    assert!(made.values().all(|who| *who != "here"), "{report:#}");
    for why in ["stayed here: it is no library: proc-macro (macros 0.1.0", "2 stayed here: it is no library: bin"] {
        assert!(report["notes"].to_string().contains(why), "{report:#}");
    }
    // Cargo goes on as if it had made all of it, with its warnings, and nothing of the other machine is anywhere.
    assert_eq!(place.app(), "first 42 7 said 0\n");
    assert!(place.fresh().contains("function `nobody` is never used"));
    for path in files(&place.work.join("target")) {
        let bytes = std::fs::read(&path).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("kept here"), "{}", path.display());
    }
    assert!(place.kept("mini", "runs").is_empty() && place.kept("maxi", "runs").is_empty());

    // What changed is made again, and nothing else.
    write(&place.work.join("crates/words/src/word"), "second\n");
    let (code, report) = place.json(&CRATES);
    assert_eq!((code, makers(&report).len(), place.app()), (Some(0), 2, "second 42 7 said 0\n".into()), "{report:#}");
    let (code, report) = place.json(&CRATES);
    assert_eq!((code, makers(&report).len()), (Some(0), 0), "{report:#}");
    let (code, report) = place.json(&["crates", "--offline", "--release", "--tests"]);
    assert_eq!(code, Some(0), "{report:#}");
    assert!(report["notes"].to_string().contains("no library: test"), "{report:#}");
}

#[test]
fn both_make_libraries_at_once() {
    let place = place(&["mini"]);
    graph(&place.work, 6);
    // Here they go one after another. Those that have only their code left stand still while the next ones begin, and
    // meanwhile the other machine makes it.
    let (code, report) = place.json(&["crates", "--offline", "--release", "--jobs", "1"]);
    assert_eq!(code, Some(0), "{report:#}");
    assert_eq!(makers(&report).len(), 8, "{report:#}");
    assert!(makers(&report).values().any(|who| *who == "mini"), "{report:#}");
    assert_eq!(place.app(), "first 42 7 said 6\n");
    // Whoever had to go leaves nothing half done.
    let slow = |path: &PathBuf| path.display().to_string().contains("/slow") && path.parent().unwrap().ends_with("out");
    let made: Vec<_> = files(&place.work.join("target/release/build")).into_iter().filter(slow).collect();
    let kinds = |kind: &str| made.iter().filter(|path| path.extension().is_some_and(|one| one == kind)).count();
    assert_eq!((kinds("d"), kinds("rmeta"), kinds("rlib"), made.len()), (6, 6, 6, 18), "{made:#?}");
    // A build script has as many turns as without the others.
    let jobs: Vec<_> =
        files(&place.work.join("target")).into_iter().filter(|path| path.ends_with("out/jobs")).collect();
    assert_eq!(jobs.iter().map(|path| std::fs::read_to_string(path).unwrap()).collect::<Vec<_>>(), ["1"], "{jobs:?}");
}

#[test]
fn what_is_of_somebody_or_here_already_stays() {
    let place = place(&["mini"]);
    graph(&place.work, 1);
    write(&place.work.join(".gitignore"), "word\n/target\n");
    assert!(Command::new("git").args(["init", "-q"]).current_dir(&place.work).status().unwrap().success());
    let (code, report) = place.json(&CRATES);
    assert_eq!((code, place.app()), (Some(0), "first 42 7 said 1\n".into()), "{report:#}");
    // A part of the file can be in the metadata of `words`, so whoever needs that one stays too.
    let all = |who| BTreeMap::from([("made 0.1.0", "here"), ("slow1 0.1.0", who), ("words 0.1.0", "here")]);
    assert_eq!(makers(&report), all("mini"), "{report:#}");
    for why in ["here: it reads crates/words/src/word, which Git ignores", "here: words, which it needs, cannot leave"]
    {
        assert!(report["notes"].to_string().contains(why), "{report:#}");
    }

    // Whoever says so keeps more, and a variable of theirs only goes if they say its name.
    write(&place.work.join("crates/words/src/lib.rs"), &long("pub fn word() -> &'static str { env!(\"RAN_LOG\") }\n"));
    write(&place.work.join("crates/slow1/src/lib.rs"), &long("pub fn slow() -> u32 { 2 }\n"));
    let leave_out = ["--leave-out", "crates/slow1"];
    let (code, report) = place.json(&[&CRATES[..], &leave_out].concat());
    assert_eq!((code, makers(&report)), (Some(0), all("here")), "{report:#}");
    for why in
        ["asks for the variable RAN_LOG, which is yours", "crates/slow1/src/lib.rs, which Git ignores or somebody"]
    {
        assert!(report["notes"].to_string().contains(why), "{report:#}");
    }
    let text = "pub fn word() -> &'static str { concat!(env!(\"RAN_LOG\"), \"!\") }\n";
    write(&place.work.join("crates/words/src/lib.rs"), &long(text));
    let (code, report) = place.json(&[&CRATES[..], &["--env", "RAN_LOG"]].concat());
    assert_eq!(
        (code, makers(&report)["words 0.1.0"], makers(&report)["made 0.1.0"]),
        (Some(0), "mini", "mini"),
        "{report:#}"
    );

    // While somebody works on a workspace, Cargo builds it in parts and keeps those that did not change. On a server that
    // only builds it does so if somebody asks for it.
    write(&place.work.join(".cargo/config.toml"), "[build]\nincremental = true\n");
    let (code, report) = place.json(&["crates", "--offline", "--no-here"]);
    assert_eq!((code, makers(&report).len()), (Some(0), 0), "{report:#}");
    assert!(report["notes"].to_string().contains("built in parts"), "{report:#}");

    // The configuration goes first, and one that is a link to somewhere else can have a password of theirs.
    let (inside, outside) = (place.work.join(".cargo/config.toml"), place.root.join("mine.toml"));
    std::fs::rename(&inside, &outside).unwrap();
    std::os::unix::fs::symlink(&outside, &inside).unwrap();
    let output = place.remote(&[&["spread"], &CRATES[..]].concat());
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success() && said.contains("outside of the workspace"), "{said}");
    let (code, report) = place.json(&[&CRATES[..], &["--leave-out", ".cargo/config.toml"]].concat());
    assert_eq!(code, Some(0), "{report:#}");
}

#[test]
fn what_does_not_come_back_well_is_made_here() {
    let place = place(&["mini"]);
    graph(&place.work, 0);
    let words = place.work.join("crates/words/src/lib.rs");
    // It says what it is and which tools it has, and then it dies with each library.
    write(&place.home("mini").join("dies"), "2\n");
    let (code, report) = place.json(&CRATES);
    assert_eq!((code, place.app()), (Some(0), "first 42 7 said 0\n".into()), "{report:#}");
    assert!(makers(&report).values().all(|who| *who == "here"), "{report:#}");
    let notes = report["notes"].to_string();
    assert!(notes.contains("words 0.1.0 came back from mini") && notes.contains("Connection reset"), "{report:#}");
    assert!(!notes.contains(".example"), "{report:#}");
    std::fs::remove_file(place.home("mini").join("dies")).unwrap();

    write(&words, &long("pub fn word() -> &'static str { env!(\"CARGO_MANIFEST_DIR\") }\n"));
    let (code, report) = place.json(&CRATES);
    assert_eq!(code, Some(0), "{report:#}");
    assert!(report["notes"].to_string().contains("a path of that machine inside"), "{report:#}");
    assert_eq!(place.app(), format!("{} 42 7 said 0\n", place.work.join("crates/words").display()));

    // What is wrong is told by the compiler of here, as always, though it only finds it while it makes the code.
    let text = "fn few<const N: usize>() { const { assert!(N < 3) } }\n\
                pub fn word() -> &'static str { few::<4>(); \"never\" }\n";
    write(&words, text);
    let output = place.remote(&[&["spread"], &CRATES[..]].concat());
    let said = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{said}");
    assert!(said.contains("N < 3") && said.contains("crates/words/src/lib.rs:1"), "{said}");
}

#[test]
fn whoever_compares_libraries_sees_a_difference() {
    let place = place(&["mini"]);
    graph(&place.work, 0);
    let ask = ["crates", "--offline", "--release", "--check"];
    let (code, report) = place.json(&ask);
    assert_eq!((code, makers(&report).len()), (Some(0), 2), "{report:#}");
    assert!(makers(&report).values().all(|who| *who == "mini"), "{report:#}");
    assert!(!place.work.join("target").exists());
    // It says what is and what goes there, and then it dies with each library. Nobody has compared them.
    write(&place.home("mini").join("dies"), "2\n");
    let (code, report) = place.json(&ask);
    assert_eq!((code, makers(&report).len()), (Some(2), 0), "{report:#}");
    assert!(report["problems"][0].as_str().unwrap().contains("left to compare 2 libraries"), "{report:#}");
    std::fs::remove_file(place.home("mini").join("dies")).unwrap();

    // This one adds something, and nobody who only looks at the metadata would see it.
    let adds =
        "\"$REAL\" \"$@\" || exit\nfor last; do :; done\nfor file in \"$last\"/*.rlib; do printf x >>\"$file\"; done";
    place.compiler("mini", adds);
    let (code, report) = place.json(&ask);
    assert_eq!(code, Some(1), "{report:#}");
    assert!(report["parts"][0]["said"].as_str().unwrap().contains("not the same as here"), "{report:#}");
    // This one makes something else, and that is seen always.
    place.compiler("mini", "case \"$*\" in *--out-dir*) set -- \"$@\" -Cmetadata=other ;; esac\nexec \"$REAL\" \"$@\"");
    let (code, report) = place.json(&ask);
    assert_eq!((code, report["parts"][0]["fine"].as_bool()), (Some(1), Some(false)), "{report:#}");
    let (code, report) = place.json(&CRATES);
    assert_eq!((code, place.app()), (Some(0), "first 42 7 said 0\n".into()), "{report:#}");
    assert!(report["notes"].to_string().contains("its metadata is not the same"), "{report:#}");
}

#[test]
fn whoever_has_another_compiler_makes_no_library() {
    let place = place(&["mini"]);
    graph(&place.work, 0);
    // What Cargo would do there is of no importance, because nobody calls it.
    place.hosts(&["mini"], "RUSTFLAGS = \"-Cdebuginfo=1\"");
    let (code, report) = place.json(&CRATES);
    assert_eq!((code, makers(&report)["words 0.1.0"]), (Some(0), "mini"), "{report:#}");
    // But the compiler reads this one by itself, and nobody would see in the metadata that it did.
    place.compiler(
        "mini",
        "case \"$*\" in *--out-dir*) [ -z \"$MACOSX_DEPLOYMENT_TARGET\" ] || exit 9 ;; esac\nexec \"$REAL\" \"$@\"",
    );
    let hosts = std::fs::read_to_string(place.lab.join("hosts.toml")).unwrap();
    write(&place.lab.join("hosts.toml"), &hosts.replace("env = { ", "env = { MACOSX_DEPLOYMENT_TARGET = \"99.0\", "));
    write(&place.work.join("crates/words/src/word"), "second\n");
    let (code, report) = place.json(&CRATES);
    assert_eq!((code, makers(&report)["words 0.1.0"]), (Some(0), "mini"), "{report:#}");

    // One that never ends does not hold the build.
    place.compiler("mini", "case \"$*\" in *--out-dir*) exec sleep 600 ;; esac\nexec \"$REAL\" \"$@\"");
    write(&place.work.join("crates/words/src/word"), "third\n");
    let (code, report) = place.json(&[&CRATES[..], &["--package", "words", "--timeout", "40"]].concat());
    assert_eq!((code, makers(&report)["words 0.1.0"]), (Some(0), "here"), "{report:#}");
    assert!(report["notes"].to_string().contains("its time was over"), "{report:#}");

    place.compiler("mini", "echo 'rustc 1.0.0'");
    let output = place.remote(&[&["spread"], &CRATES[..]].concat());
    let said = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.code() == Some(2) && said.contains("its compiler is another one: rustc 1.0.0"), "{said}");
    // With only one that has the source of the standard library, the same library is another one.
    let fake = place.compiler("mini", "exec \"$REAL\" \"$@\"");
    if fake.join(SOURCE).is_dir() {
        std::fs::remove_dir_all(fake.join("lib")).unwrap();
    } else {
        std::fs::create_dir_all(fake.join(SOURCE)).unwrap();
    }
    let (code, report) = place.json(&["crates", "--offline", "--release"]);
    assert_eq!(code, Some(0), "{report:#}");
    assert!(report["refused"]["mini"].as_str().unwrap().contains("rustup component add rust-src"), "{report:#}");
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
fn two_real_servers() {
    let sshd = Path::new("/usr/sbin/sshd");
    if !cfg!(target_os = "linux") || !sshd.exists() {
        // The Linux machines of GitHub have one, so there this test cannot go away without anybody seeing it.
        assert!(!cfg!(target_os = "linux") || std::env::var_os("GITHUB_ACTIONS").is_none(), "there is no sshd");
        eprintln!("skipped: only where a user can start /usr/sbin/sshd");
        return;
    }
    let place = place(&[]);
    let keys = place.lab.join("keys");
    std::fs::create_dir_all(&keys).unwrap();
    std::fs::set_permissions(&keys, std::fs::Permissions::from_mode(0o700)).unwrap();
    let make = |name: &str| {
        let mut make = Command::new("ssh-keygen");
        make.args(["-q", "-t", "ed25519", "-N", "", "-C", name, "-f"]).arg(keys.join(name));
        assert!(make.status().unwrap().success());
        std::fs::read_to_string(keys.join(format!("{name}.pub"))).unwrap()
    };
    write(&keys.join("authorized"), &make("user"));
    let (path, env) = tools();
    let env: String = env.iter().map(|(name, value)| format!("{name} = {value:?}, ")).collect();
    let (mut servers, mut hosts, mut known) = (Vec::new(), String::new(), String::new());
    for name in ["mini", "maxi"] {
        let key = make(name);
        let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let at = keys.display();
        let config = format!(
            "Port {port}\nListenAddress 127.0.0.1\nHostKey {at}/{name}\nAuthorizedKeysFile {at}/authorized\nPidFile none\n\
             StrictModes no\nUsePAM no\nPasswordAuthentication no\nKbdInteractiveAuthentication no\n"
        );
        let file = keys.join(format!("{name}.config"));
        write(&file, &config);
        let log = std::fs::File::create(keys.join(format!("{name}.log"))).unwrap();
        let mut server = Command::new(sshd);
        servers.push(Server(server.args(["-D", "-e", "-f"]).arg(&file).stderr(log).spawn().unwrap()));
        let limit = Instant::now() + Duration::from_secs(60);
        while std::net::TcpStream::connect(("127.0.0.1", port)).is_err() {
            assert!(Instant::now() < limit, "we waited a minute for the server");
            std::thread::sleep(Duration::from_millis(20));
        }
        known.push_str(&format!("[127.0.0.1]:{port} {key}"));
        hosts.push_str(&format!(
            "[host.{name}]\naddress = \"127.0.0.1\"\nport = {port}\nidentity = \"keys/user\"\nknown_hosts = \"keys/known\"\n\
             folder = \"{}/kept here\"\npath = {path}\nenv = {{ {env} }}\n",
            place.home(name).display()
        ));
    }
    write(&keys.join("known"), &known);
    write(&place.lab.join("hosts.toml"), &hosts);
    let place = Place { ssh: "ssh".into(), ..place };
    let (code, report) = place.json(&[&TESTS[..], &["--no-here"]].concat());
    let logs = || ["mini.log", "maxi.log"].map(|name| std::fs::read_to_string(keys.join(name)).unwrap()).concat();
    assert_eq!((code, sum(&report, "passed")), (Some(0), 5), "{report:#}{}", logs());
    assert_eq!(place.ran(), ALL);
    for name in ["mini", "maxi"] {
        assert!(report["machines"][name]["parts"].as_u64().unwrap() > 0, "{report:#}");
    }
    let (code, report) = place.json(&["build", "--offline", "--no-here", "--package", "one", "--package", "two"]);
    assert_eq!(code, Some(0), "{report:#}{}", logs());
    assert_eq!(say(&place.work.join("target/spread/debug/two")), "two first crates/two/src/main.rs\n");
    graph(&place.work, 0);
    let (code, report) = place.json(&CRATES);
    assert_eq!((code, place.app()), (Some(0), "first 42 7 said 0\n".into()), "{report:#}{}", logs());
    assert!(makers(&report).len() == 2 && makers(&report).values().all(|who| *who != "here"), "{report:#}{}", logs());
}
