//! A real Cargo with this program in the place of rustc and of the linker: what is built is the same, and the notes are
//! there.

use lab_core::measure::Measure;
use std::path::Path;
use std::process::{Command, Output, Stdio};

/// A library with a script of its own, and a program that needs it.
fn workspace(root: &Path) {
    let write = |name: &str, text: &str| {
        let path = root.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write(
        "Cargo.toml",
        "[workspace]\nresolver = \"3\"\nmembers = [\"below\", \"above\"]\n[profile.dev]\ndebug = false\n",
    );
    write("below/Cargo.toml", "[package]\nname = \"below\"\nversion = \"0.1.0\"\nedition = \"2024\"\n");
    write("below/build.rs", "fn main() {\n    println!(\"cargo::rustc-env=SAID=seven\");\n}\n");
    write("below/src/lib.rs", "pub fn f() -> &'static str {\n    env!(\"SAID\")\n}\n");
    write(
        "above/Cargo.toml",
        "[package]\nname = \"above\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[dependencies]\nbelow = { path = \"../below\" }\n",
    );
    write("above/src/main.rs", "fn main() {\n    println!(\"{}\", below::f());\n}\n");
    write("lab.toml", "");
}

/// What is said to the Cargo that runs this test is not for these.
fn command(program: &str, folder: &Path) -> Command {
    let mut command = Command::new(program);
    for (variable, _) in std::env::vars_os() {
        let text = variable.to_string_lossy();
        if (text.starts_with("CARGO") && text != "CARGO_HOME") || text.starts_with("RUSTC") || text == "RUSTFLAGS" {
            command.env_remove(&variable);
        }
    }
    for variable in ["MAKEFLAGS", "MFLAGS", "CC_LAB_HOME", cc_resources::client::INSIDE] {
        command.env_remove(variable);
    }
    // What a probe leaves in the temporary folder is seen here.
    std::fs::create_dir_all(folder.join("temporary")).unwrap();
    command.current_dir(folder).env("TMPDIR", folder.join("temporary")).stdin(Stdio::null());
    command
}

fn beside(folder: &Path, arguments: &[&str]) -> (Output, Vec<Measure>) {
    let mut command = command(env!("CARGO_BIN_EXE_cc-resources"), folder);
    let output = command.args(["probe", "beside", "--memory", "1M"]).args(arguments).output().unwrap();
    let lines = String::from_utf8(output.stdout.clone()).unwrap();
    let measures = lines.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!(std::fs::read_dir(folder.join("temporary")).unwrap().count(), 0, "it left something: {output:?}");
    (output, measures)
}

const BUILD: [&str; 5] = ["cargo", "build", "--offline", "--target-dir", "target-{copy}"];

#[test]
fn builds_and_agents_alone_and_at_once_and_what_is_built_is_the_same() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    workspace(folder);
    let alone = command("cargo", folder).args(["build", "--offline", "--target-dir", "target-0"]).output().unwrap();
    assert!(alone.status.success(), "{alone:?}");
    let program = folder.join("target-0/debug/above");
    let before = std::fs::read(&program).unwrap();

    let options = ["--repeat", "1", "--sessions", "2", "--agent", "grep -r fn above/src > /dev/null && sleep 0.05"];
    let clean = ["--prepare", "rm -rf target-{copy}", "--"];
    let (output, all) = beside(folder, &[&options[..], &clean, &BUILD].concat());
    assert!(output.status.success(), "{output:?}");
    assert!(before == std::fs::read(&program).unwrap(), "the program is another one");
    let said = Command::new(&program).output().unwrap();
    assert_eq!(said.stdout, b"seven\n");

    let ways: Vec<_> = all.iter().map(|one| (one.labels["queue"].as_str(), one.labels["what"].as_str())).collect();
    let three = |queue| ["builds", "agents", "both"].map(|what| (queue, what));
    assert_eq!(ways, [three("without"), three("with")].concat());
    for one in &all {
        let samples = |name: &str| one.metrics.get(name).map_or(0, |series| series.samples.len());
        let what = one.labels["what"].as_str();
        assert_eq!(samples("wall_ms"), 1, "{one:?}");
        assert_eq!(samples("agent_wall_ms"), if what == "builds" { 0 } else { 4 }, "{one:?}");
        // Two builds, each with a script, a library and a program. The library has no linker.
        let builds = what != "agents";
        assert_eq!((samples("rustc_ms"), samples("linker_ms")), if builds { (6, 4) } else { (0, 0) }, "{one:?}");
        assert_eq!(samples("queue_ms"), if builds { 2 } else { 0 }, "{one:?}");
        for name in ["build_alone_ms", "build_lost_ratio", "agent_alone_ms", "agent_lost_ratio", "agents_compilers_ms"]
        {
            assert_eq!(samples(name), usize::from(what == "both"), "{name}: {one:?}");
        }
        if builds {
            let value = |name: &str| one.metrics[name].samples[0];
            assert!(value("rustc_busy_ms") > 0.0 && value("rustc_busy_ms") <= value("wall_ms"), "{one:?}");
            assert!(value("linker_busy_ms") > 0.0 && value("rustc_linker_ms") <= value("linker_busy_ms"), "{one:?}");
            assert!(value("rustc_peak") >= 1.0 && value("linker_peak") >= 1.0, "{one:?}");
        }
    }
}

/// A linker with a whole path and another name is found too, and gets what it would have got without us.
#[test]
fn the_linker_that_somebody_chose_is_the_one_that_links() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    workspace(folder);
    let linker = folder.join("tools/my-gcc");
    std::fs::create_dir_all(folder.join("tools")).unwrap();
    std::fs::create_dir_all(folder.join(".cargo")).unwrap();
    let script = format!(
        "#!/bin/sh\ncase \"$PATH\" in *stopwatch*) exit 9 ;; esac\necho \"$CC_LAB_STOPWATCH\" >> {}\nexec cc \"$@\"\n",
        folder.join("linked").display()
    );
    std::fs::write(&linker, script).unwrap();
    std::fs::set_permissions(&linker, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let flags = format!("[build]\nrustflags = [\"-Clinker={}\"]\n", linker.display());
    std::fs::write(folder.join(".cargo/config.toml"), flags).unwrap();
    let options = ["--queue", "without", "--repeat", "1", "--builds", "1", "--agents", "1", "--agent", "true"];
    let clean = ["--prepare", "rm -rf target-{copy}", "--"];
    let (output, all) = beside(folder, &[&options[..], &clean, &BUILD].concat());
    assert!(output.status.success(), "{output:?}");
    assert_eq!(all.len(), 3);
    assert_eq!(all[0].metrics["linker_ms"].samples.len(), 2, "{:?}", all[0]);
    // Alone and with the agent, and each time a script and a program.
    assert_eq!(std::fs::read_to_string(folder.join("linked")).unwrap(), "\n".repeat(4));
}

#[test]
fn a_build_that_fails_says_so_and_nothing_of_it_is_kept() {
    let folder = tempfile::tempdir().unwrap();
    let folder = folder.path();
    workspace(folder);
    std::fs::write(folder.join("above/src/main.rs"), "fn main() {\n    below::g();\n}\n").unwrap();
    let options = ["--queue", "without", "--repeat", "1", "--builds", "1", "--agents", "1", "--agent", "true", "--"];
    let (output, all) = beside(folder, &[&options[..], &BUILD].concat());
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    for one in &all {
        if one.labels["what"] == "agents" {
            assert!(one.failures.is_empty() && one.metrics.contains_key("agent_wall_ms"), "{one:?}");
        } else {
            assert_eq!((one.failures.values().sum::<u64>(), one.metrics.len()), (1, 0), "{one:?}");
            assert!(one.failures.keys().next().unwrap().contains("101"), "{one:?}");
        }
    }
}
