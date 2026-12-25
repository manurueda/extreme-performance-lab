//! The program, with real commands, files and processes.
#![allow(missing_docs)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

struct Place {
    _all: tempfile::TempDir,
    work: PathBuf,
    cache: PathBuf,
}

/// A folder with a program that says how many times it ran: it adds a line to `ran`, which is outside of the inputs.
fn place() -> Place {
    let all = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(all.path()).unwrap();
    let (work, cache) = (root.join("work"), root.join("cache"));
    std::fs::create_dir_all(work.join("src")).unwrap();
    std::fs::write(work.join("src/a.txt"), "one\n").unwrap();
    Place { _all: all, work, cache }
}

const BUILD: &str = "echo ran >> ran; mkdir -p out/deep; cat src/*.txt > out/deep/all; \
                     printf '#!/bin/sh\\n' > out/tool; chmod +x out/tool; ln -sf deep/all out/link; echo built; echo hm >&2";

impl Place {
    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_cc-cache"));
        command.current_dir(&self.work).env("CC_CACHE_DIR", &self.cache).args(arguments);
        command
    }

    fn cache(&self, arguments: &[&str]) -> Output {
        self.command(arguments).output().unwrap()
    }

    /// Runs a script of the shell with `src` as its input and `out` as its output.
    fn run(&self, more: &[&str], script: &str) -> Output {
        let mut all = vec!["run", "--check-every", "0", "--input", "src"];
        all.extend(more);
        all.extend(["--", "/bin/sh", "-c", script]);
        self.cache(&all)
    }

    fn build(&self) -> Output {
        self.run(&["--output", "out"], BUILD)
    }

    fn times(&self) -> usize {
        std::fs::read_to_string(self.work.join("ran")).map_or(0, |text| text.lines().count())
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.work.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    /// A program that writes in `started` that somebody started it.
    fn program(&self, name: &str, version: &str) {
        self.script(name, &format!("echo \"$0\" >> '{}' # {version}", self.work.join("started").display()));
    }

    fn script(&self, name: &str, text: &str) {
        self.write(name, &format!("#!/bin/sh\n{text}\n"));
        std::fs::set_permissions(self.work.join(name), std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    /// Tools of Rust that are ours. Only `cargo` and `rustc` can be started.
    fn rust(&self) {
        for folder in ["bin", ".cargo", "home/.cargo/bin"] {
            std::fs::create_dir_all(self.work.join(folder)).unwrap();
        }
        for name in ["cargo", "rustc"] {
            self.script(&format!("bin/{name}"), "cat \"$0.version\"");
            self.write(&format!("bin/{name}.version"), "1.0");
        }
        for name in ["cc", "ld", "sccache", "clang", "cargo-nextest"] {
            self.program(&format!("bin/{name}"), "1.0");
        }
    }

    /// Neither the tools of this computer nor what its variables say.
    fn only_its_tools(&self, command: &mut Command) {
        command.env_clear().env("CC_CACHE_DIR", &self.cache).env("HOME", self.work.join("home"));
        command.env("PATH", format!("{}:/usr/bin:/bin", self.work.join("bin").display()));
    }

    fn cargo(&self, folder: &str, words: &[&str], env: &[(&str, &str)]) -> Output {
        let mut command = self.command(&[&["run", "--check-every", "0", "--", "cargo"], words].concat());
        self.only_its_tools(&mut command);
        command.current_dir(self.work.join(folder)).envs(env.iter().copied()).output().unwrap()
    }
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[track_caller]
fn is(output: &Output, state: &str) {
    assert!(err(output).contains(&format!("cc-cache: {state} in")), "{state}: {}", err(output));
}

#[track_caller]
fn changed(output: &Output, what: &str) {
    is(output, "miss");
    assert!(err(output).contains(&format!("{what} changed")), "{what}: {}", err(output));
}

#[test]
fn the_second_time_it_is_there() {
    let place = place();
    let first = place.build();
    is(&first, "miss");
    assert_eq!((first.status.code(), first.stdout.as_slice()), (Some(0), &b"built\n"[..]));
    std::fs::remove_dir_all(place.work.join("out")).unwrap();

    let second = place.build();
    is(&second, "hit");
    assert_eq!((second.status.code(), second.stdout.as_slice()), (Some(0), &b"built\n"[..]));
    assert!(err(&second).starts_with("hm\n"));
    assert_eq!(place.times(), 1);
    let out = place.work.join("out");
    assert_eq!(std::fs::read_to_string(out.join("link")).unwrap(), "one\n");
    assert_eq!(std::fs::read_link(out.join("link")).unwrap(), Path::new("deep/all"));
    assert_eq!(std::fs::metadata(out.join("tool")).unwrap().permissions().mode() & 0o100, 0o100);
    assert_eq!(std::fs::metadata(out.join("deep/all")).unwrap().permissions().mode() & 0o100, 0);

    // What is already right is not touched, so nobody who looks at its time works again.
    let before = std::fs::metadata(out.join("deep/all")).unwrap().modified().unwrap();
    is(&place.build(), "hit");
    assert_eq!(std::fs::metadata(out.join("deep/all")).unwrap().modified().unwrap(), before);
    assert_eq!(std::fs::metadata(&place.cache).unwrap().permissions().mode() & 0o777, 0o700);
}

#[test]
fn any_change_is_another_key_and_it_says_which() {
    let place = place();
    place.build();
    place.write("src/a.txt", "two\n");
    let changed = place.build();
    is(&changed, "miss");
    assert!(err(&changed).contains("input src/a.txt changed"), "{}", err(&changed));
    assert_eq!(std::fs::read_to_string(place.work.join("out/deep/all")).unwrap(), "two\n");
    // Back to what it was: that result is still there.
    place.write("src/a.txt", "one\n");
    is(&place.build(), "hit");
    place.write("src/b.txt", "new\n");
    let new = place.build();
    is(&new, "miss");
    assert!(err(&new).contains("input src/b.txt is new"), "{}", err(&new));
    std::fs::set_permissions(place.work.join("src/b.txt"), std::fs::Permissions::from_mode(0o755)).unwrap();
    is(&place.build(), "miss");
    place.write("Cargo.lock", "");
    let lock = place.build();
    assert!(err(&lock).contains("lock Cargo.lock is new"), "{}", err(&lock));
    assert_eq!(place.times(), 5);
}

#[test]
fn a_command_only_sees_the_variables_that_are_in_the_key() {
    let place = place();
    let ask = |more: &[&str], value: &str| {
        let mut all = vec!["run", "--check-every", "0", "--input", "src"];
        all.extend(more);
        all.extend(["--", "/bin/sh", "-c", "echo \"[$FLAVOUR]\""]);
        place.command(&all).env("FLAVOUR", value).output().unwrap()
    };
    assert_eq!(ask(&[], "sweet").stdout, b"[]\n");
    is(&ask(&[], "sour"), "hit");
    let named = ["--env", "FLAVOUR"];
    assert_eq!(ask(&named, "sweet").stdout, b"[sweet]\n");
    let sour = ask(&named, "sour");
    is(&sour, "miss");
    assert_eq!(sour.stdout, b"[sour]\n");
    assert!(err(&sour).contains("variable FLAVOUR changed"), "{}", err(&sour));
    is(&ask(&named, "sweet"), "hit");
    // Its value is nowhere in the cache, only what the command printed.
    let asked = std::fs::read_dir(place.cache.join("asked")).unwrap();
    for file in asked {
        assert!(!std::fs::read_to_string(file.unwrap().path()).unwrap().contains("sour"));
    }
}

#[test]
fn a_tool_is_its_file_and_what_it_says() {
    let place = place();
    let bin = place.work.join("bin");
    std::fs::create_dir(&bin).unwrap();
    let tool = |version: &str| {
        // The version comes from another file, as with rustup: the program itself is the same.
        place.write("bin/version", version);
        std::fs::write(bin.join("mytool"), "#!/bin/sh\ncat \"$(dirname \"$0\")/version\"\n").unwrap();
        std::fs::set_permissions(bin.join("mytool"), std::fs::Permissions::from_mode(0o755)).unwrap();
        let path = format!("{}:/usr/bin:/bin", bin.display());
        let all = ["run", "--check-every", "0", "--input", "src", "--tool", "mytool", "--", "true"];
        place.command(&all).env("PATH", path).output().unwrap()
    };
    is(&tool("1.0"), "miss");
    is(&tool("1.0"), "hit");
    let newer = tool("1.1");
    is(&newer, "miss");
    assert!(err(&newer).contains("version of mytool changed"), "{}", err(&newer));
    let unknown = place.run(&["--tool", "no-such-tool"], "true");
    assert_eq!(unknown.status.code(), Some(2));
}

#[test]
fn what_cargo_starts_is_in_the_key_without_a_name() {
    let place = place();
    place.rust();
    place.program("link.sh", "1.0");
    place.write(
        ".cargo/config.toml",
        "alias.nt = 'nextest run'\n[target.x]\nlinker = 'cc'\n[target.y]\nlinker = './link.sh'\n",
    );
    let ask = |words: &[&str]| place.cargo(".", words, &[("CC", "sccache clang -m64")]);
    let nextest = ["nt"];
    is(&ask(&nextest), "miss");
    is(&ask(&nextest), "hit");
    for (file, name) in [
        ("bin/cc", "cc"),
        ("bin/ld", "ld"),
        ("bin/sccache", "1 of CC"),
        ("bin/clang", "2 of CC"),
        ("bin/cargo-nextest", "cargo-nextest"),
        ("link.sh", "of target.y.linker in configuration .cargo/config.toml"),
        // Cargo takes the one in its own folder before one of the PATH.
        ("home/.cargo/bin/cargo-nextest", "cargo-nextest"),
    ] {
        place.program(file, "1.1");
        changed(&ask(&nextest), &format!("program {name}"));
        is(&ask(&nextest), "hit");
    }
    for name in ["cargo", "rustc"] {
        place.write(&format!("bin/{name}.version"), "1.1");
        changed(&ask(&nextest), &format!("version of {name}"));
    }
    // A path with a space is one program, and not two that are not there.
    place.program("my tools/clang", "1.0");
    let spaced = || place.cargo(".", &nextest, &[("CC", "./my tools/clang")]);
    is(&spaced(), "miss");
    place.program("my tools/clang", "1.1");
    changed(&spaced(), "program 1 of CC");
    // Another command has nothing to do with it.
    is(&ask(&["build"]), "miss");
    place.program("home/.cargo/bin/cargo-nextest", "1.2");
    is(&ask(&["build"]), "hit");
}

#[test]
fn nobody_starts_what_nobody_named() {
    let place = place();
    place.rust();
    for name in ["link.sh", "near.sh", "wrapper.sh", "rustc.sh"] {
        place.program(name, "1.0");
    }
    place.write(".cargo/config.toml", "[build]\nrustc-wrapper = './wrapper.sh'\n[target.x]\nlinker = './link.sh'\n");
    let env = [("CC", "sccache clang"), ("CARGO_TARGET_X_LINKER", "./near.sh"), ("RUSTC", "./rustc.sh")];
    let ask = || place.cargo(".", &["nextest", "run"], &env);
    is(&ask(), "miss");
    is(&ask(), "hit");
    let started = std::fs::read_to_string(place.work.join("started")).unwrap_or_default();
    assert_eq!(started, "");
}

#[test]
fn two_places_that_say_the_same_name_are_two_programs() {
    let place = place();
    place.rust();
    std::fs::create_dir_all(place.work.join("sub/.cargo")).unwrap();
    for folder in ["", "sub/"] {
        place.write(&format!("{folder}.cargo/config.toml"), "[target.x]\nlinker = './link.sh'\n");
        place.program(&format!("{folder}link.sh"), "1.0");
    }
    let ask = |env: &[(&str, &str)]| place.cargo("sub", &["build"], env);
    is(&ask(&[]), "miss");
    place.program("sub/link.sh", "1.1");
    changed(&ask(&[]), "program of target.x.linker in configuration .cargo/config.toml");
    place.program("link.sh", "1.1");
    changed(&ask(&[]), "program of target.x.linker in configuration ../.cargo/config.toml");
    // From the parent of `.cargo` in a file, and from where Cargo starts in a variable.
    place.write("sub/.cargo/config.toml", "");
    let variable = [("CARGO_TARGET_X_LINKER", "./link.sh")];
    is(&ask(&variable), "miss");
    place.program("sub/link.sh", "1.2");
    changed(&ask(&variable), "program of CARGO_TARGET_X_LINKER");
}

#[test]
fn what_is_in_the_place_of_rustc_counts_by_its_content() {
    let place = place();
    place.rust();
    std::fs::create_dir_all(place.work.join("stage1/bin")).unwrap();
    let mut version = 0;
    let mut next = |file: &str| {
        version += 1;
        place.program(file, &version.to_string());
    };
    next("stage1/bin/tool");
    for name in ["RUSTC", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER", "RUSTDOC", "CARGO_BUILD_RUSTC"] {
        let ask = || place.cargo(".", &["build"], &[(name, "stage1/bin/tool")]);
        is(&ask(), "miss");
        is(&ask(), "hit");
        next("stage1/bin/tool");
        changed(&ask(), &format!("program of {name}"));
    }
    let ask = || place.cargo(".", &["build"], &[]);
    for name in ["rustc", "rustc-wrapper", "rustc-workspace-wrapper", "rustdoc"] {
        place.write(".cargo/config.toml", &format!("[build]\n{name} = 'stage1/bin/tool'\n"));
        is(&ask(), "miss");
        next("stage1/bin/tool");
        changed(&ask(), &format!("program of build.{name} in configuration .cargo/config.toml"));
    }

    // The program of a rustc is small. The compiler is a library next to it.
    place.write(".cargo/config.toml", "");
    std::fs::create_dir_all(place.work.join("stage1/lib/rustlib/x/lib")).unwrap();
    let ask = || place.cargo(".", &["build"], &[("RUSTC", "stage1/bin/tool")]);
    for file in ["lib/librustc_driver-1.so", "lib/rustlib/x/lib/libstd-1.rlib"] {
        place.write(&format!("stage1/{file}"), "1");
        is(&ask(), "miss");
        is(&ask(), "hit");
        place.write(&format!("stage1/{file}"), "2");
        changed(&ask(), &format!("library {file} of RUSTC"));
    }
}

#[test]
fn the_same_program_in_another_place_is_another_one_unless_it_is_of_the_repository() {
    let place = place();
    place.rust();
    let link = |to: &str| {
        let _ = std::fs::remove_file(place.work.join("bin/cc"));
        std::os::unix::fs::symlink(place.work.join(to), place.work.join("bin/cc")).unwrap();
    };
    for name in ["cc-1", "cc-2"] {
        place.program(name, "the same");
    }
    link("cc-1");
    is(&place.cargo(".", &["build"], &[]), "miss");
    link("cc-2");
    changed(&place.cargo(".", &["build"], &[]), "program cc");

    for folder in ["one", "two"] {
        std::fs::create_dir_all(place.work.join(folder).join(".cargo")).unwrap();
        let git = Command::new("git").args(["init", "-q"]).current_dir(place.work.join(folder)).output().unwrap();
        assert!(git.status.success());
        place.write(&format!("{folder}/.cargo/config.toml"), "[target.x]\nlinker = './link.sh'\n");
        place.program(&format!("{folder}/link.sh"), "1.0");
    }
    let ask = |folder: &str| {
        let mut command = place.command(&["run", "--check-every", "0", "--any-folder", "--any-commit", "--", "cargo"]);
        place.only_its_tools(&mut command);
        command.current_dir(place.work.join(folder)).output().unwrap()
    };
    is(&ask("one"), "miss");
    is(&ask("two"), "hit");
}

#[test]
fn another_commit_is_another_key_unless_somebody_says() {
    let place = place();
    let git = |arguments: &[&str]| {
        let mut git = Command::new("git");
        git.current_dir(&place.work).args(["-c", "user.name=a", "-c", "user.email=a@example.com"]).args(arguments);
        assert!(git.output().unwrap().status.success(), "{arguments:?}");
    };
    git(&["init", "-q"]);
    is(&place.run(&[], "true"), "miss");
    git(&["commit", "-q", "--allow-empty", "-m", "one"]);
    let first = place.run(&[], "true");
    is(&first, "miss");
    assert!(err(&first).contains("commit changed"), "{}", err(&first));
    is(&place.run(&[], "true"), "hit");
    is(&place.run(&["--any-commit"], "true"), "miss");
    git(&["commit", "-q", "--allow-empty", "-m", "two"]);
    is(&place.run(&[], "true"), "miss");
    is(&place.run(&["--any-commit"], "true"), "hit");

    // Another worktree has another path, and the same content.
    git(&["add", "src"]);
    git(&["commit", "-q", "-m", "three"]);
    git(&["worktree", "add", "-q", "../other"]);
    let share = |folder: &Path| {
        let all =
            ["run", "--check-every", "0", "--input", "src", "--any-folder", "--any-commit", "--", "cat", "src/a.txt"];
        place.command(&all).current_dir(folder).output().unwrap()
    };
    is(&share(&place.work), "miss");
    is(&share(&place.work.join("../other")), "hit");
}

#[test]
fn a_damaged_result_is_a_miss_and_changes_nothing() {
    let place = place();
    place.build();
    let blobs: Vec<_> = std::fs::read_dir(place.cache.join("blobs")).unwrap().map(|one| one.unwrap().path()).collect();
    let all = blobs.iter().find(|path| std::fs::read(path).unwrap() == b"one\n").unwrap();
    std::fs::write(all, "0ne\n").unwrap();
    std::fs::remove_dir_all(place.work.join("out")).unwrap();
    let again = place.build();
    is(&again, "miss");
    assert!(err(&again).contains("damaged"), "{}", err(&again));
    assert_eq!(std::fs::read_to_string(place.work.join("out/deep/all")).unwrap(), "one\n");
    is(&place.build(), "hit");

    let entry = std::fs::read_dir(place.cache.join("entries")).unwrap().next().unwrap().unwrap().path();
    let text = std::fs::read_to_string(&entry).unwrap();
    std::fs::write(&entry, text.replace("\"code\":0", "\"code\":3")).unwrap();
    let again = place.build();
    is(&again, "miss");
    assert_eq!(again.status.code(), Some(0));
    // Nothing half done is left next to the outputs.
    let left = std::fs::read_dir(place.work.join("out")).unwrap();
    assert!(left.map(|one| one.unwrap().file_name()).all(|name| !name.to_string_lossy().starts_with('.')));
}

#[test]
fn failures_are_not_kept_unless_somebody_asks() {
    let place = place();
    let fail = "echo ran >> ran; echo no; exit 9";
    for _ in 0..2 {
        let failed = place.run(&[], fail);
        is(&failed, "miss");
        assert_eq!((failed.status.code(), failed.stdout.as_slice()), (Some(9), &b"no\n"[..]));
        assert!(err(&failed).contains("not kept: it failed"));
    }
    place.run(&["--keep-failures"], fail);
    let kept = place.run(&["--keep-failures"], fail);
    is(&kept, "hit");
    assert_eq!((kept.status.code(), place.times()), (Some(9), 3));
    let late = place.run(&["--timeout", "0.2", "--keep-failures"], "sleep 60");
    assert!(err(&late).contains("its time was over"), "{}", err(&late));
}

#[test]
fn nothing_is_kept_if_an_input_changed_meanwhile() {
    let place = place();
    let busy = place.run(&[], "echo more >> src/a.txt");
    assert!(err(&busy).contains("not kept: an input changed"), "{}", err(&busy));
    // Also if it is put back as it was.
    let sly = place.run(&[], "cp src/a.txt a; echo x > src/a.txt; cat a > src/a.txt");
    assert!(err(&sly).contains("somebody touched src/a.txt"), "{}", err(&sly));
    let forgetful = place.run(&["--output", "nothing"], "true");
    assert!(err(&forgetful).contains("an output is missing: nothing"), "{}", err(&forgetful));
    assert_eq!(std::fs::read_dir(place.cache.join("entries")).unwrap().count(), 0);
}

#[test]
fn a_result_that_changes_by_itself_turns_its_key_off() {
    let place = place();
    let ask = |every: &str, more: &[&str]| {
        let mut all = vec!["run", "--check-every", every, "--input", "src", "--output", "out"];
        all.extend(more);
        // It reads `ran`, and does not say so.
        all.extend(["--", "/bin/sh", "-c", "echo ran >> ran; mkdir -p out; wc -l < ran > out/n; date > /dev/null"]);
        place.cache(&all)
    };
    is(&ask("0", &[]), "miss");
    is(&ask("0", &[]), "hit");
    let caught = ask("1", &[]);
    is(&caught, "differs");
    assert!(err(&caught).contains("THE SAME KEY MADE SOMETHING ELSE") && err(&caught).contains("out/n"));
    is(&ask("0", &[]), "off");
    assert_eq!(place.times(), 3);
    let key = std::fs::read_dir(place.cache.join("off")).unwrap().next().unwrap().unwrap().file_name();
    assert_eq!(place.cache(&["on", key.to_str().unwrap()]).status.code(), Some(0));
    is(&ask("0", &[]), "miss");

    let honest = place.run(&[], "echo same");
    is(&honest, "miss");
    let all = ["run", "--check-every", "1", "--input", "src", "--", "/bin/sh", "-c", "echo same"];
    is(&place.cache(&all), "checked");
    // What it prints is part of it, unless somebody says that it does not count.
    let noisy = "echo ran >> ran; wc -l < ran";
    let ask = |more: &[&str]| {
        let mut all = vec!["run", "--check-every", "1", "--input", "src"];
        all.extend(more);
        all.extend(["--", "/bin/sh", "-c", noisy]);
        place.cache(&all)
    };
    is(&ask(&["--any-text"]), "miss");
    is(&ask(&["--any-text"]), "checked");
    is(&ask(&[]), "differs");
}

/// Waits for something, and not for ever.
#[track_caller]
fn until(what: &str, mut fine: impl FnMut() -> bool) {
    let limit = Instant::now() + Duration::from_secs(60);
    while !fine() {
        assert!(Instant::now() < limit, "we waited a minute for {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Starts a command that says that it has begun and waits for somebody to write `go`.
fn waiting(place: &Place) -> Child {
    let script = "echo ran >> ran; while [ ! -e go ]; do sleep 0.05; done; echo done";
    let all = ["run", "--check-every", "0", "--input", "src", "--", "/bin/sh", "-c", script];
    place.command(&all).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap()
}

#[test]
fn one_works_and_the_others_wait() {
    let place = place();
    let all: Vec<_> = (0..6).map(|_| waiting(&place)).collect();
    until("the first one", || place.times() == 1);
    place.write("go", "");
    let all: Vec<_> = all.into_iter().map(|child| child.wait_with_output().unwrap()).collect();
    assert!(all.iter().all(|one| one.stdout == b"done\n" && one.status.success()));
    assert_eq!(place.times(), 1);
    let hits = all.iter().filter(|one| err(one).contains("cc-cache: hit in")).count();
    assert_eq!(hits, 5);
}

#[test]
fn if_the_one_who_works_dies_another_one_goes_on() {
    let place = place();
    let mut first = waiting(&place);
    until("the first one", || place.times() == 1);
    let second = waiting(&place);
    first.kill().unwrap();
    first.wait().unwrap();
    until("the second one", || place.times() == 2);
    place.write("go", "");
    let second = second.wait_with_output().unwrap();
    is(&second, "miss");
    assert_eq!(second.stdout, b"done\n");
}

#[test]
fn explain_runs_nothing() {
    let place = place();
    let ask = |command: &[&str]| {
        let mut all = vec!["explain", "--input", "src", "--output", "out", "--"];
        all.extend(command);
        place.cache(&all)
    };
    let build = ["/bin/sh", "-c", BUILD];
    let first = ask(&build);
    assert_eq!(first.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&first.stdout).contains("nobody has asked"));
    assert_eq!(place.times(), 0);
    place.build();
    assert_eq!(ask(&build).status.code(), Some(0));
    place.write("src/a.txt", "two\n");
    let changed = ask(&build);
    assert!(String::from_utf8_lossy(&changed.stdout).contains("input src/a.txt changed"));
    assert_eq!(place.times(), 1);
    let wrong = place.cache(&["run", "--input", "out/**", "--output", "out", "--", "true"]);
    assert_eq!(wrong.status.code(), Some(2));
    assert!(err(&wrong).contains("an input and an output"));
}

#[test]
fn cleaning_leaves_what_was_used_last_and_what_is_in_use() {
    let place = place();
    let make =
        |name: &str| place.run(&["--output", name], &format!("head -c 100000 /dev/zero | tr '\\0' {name} > {name}"));
    make("a");
    make("b");
    make("c");
    // The one that was made first is used last. The disk tells the times apart.
    is(&make("a"), "hit");
    let say = place.cache(&["gc", "--max-size", "250000", "--dry-run", "--json"]);
    assert!(String::from_utf8_lossy(&say.stdout).contains("\"entries\":1"), "{say:?}");
    let went = place.cache(&["gc", "--max-size", "250000", "--json"]);
    assert_eq!(say.stdout, went.stdout);
    is(&make("a"), "hit");
    is(&make("c"), "hit");
    is(&make("b"), "miss");

    let mut busy = waiting(&place);
    until("the command", || place.times() == 1);
    assert_eq!(place.cache(&["gc", "--max-size", "0"]).status.code(), Some(0));
    assert_eq!(std::fs::read_dir(place.cache.join("blobs")).unwrap().count(), 0);
    place.write("go", "");
    assert!(busy.wait().unwrap().success());
    is(&waiting(&place).wait_with_output().unwrap(), "hit");

    let stats = place.cache(&["stats", "--json"]);
    let stats: serde_json::Value = serde_json::from_slice(&stats.stdout).unwrap();
    assert_eq!((&stats["misses"], &stats["hits"]), (&5.into(), &4.into()), "{stats}");
}

#[test]
fn a_cache_that_others_can_open_is_not_used() {
    let place = place();
    place.build();
    std::fs::set_permissions(&place.cache, std::fs::Permissions::from_mode(0o755)).unwrap();
    let open = place.build();
    assert_eq!(open.status.code(), Some(2));
    assert!(err(&open).contains("can be opened by others"));
}

#[test]
fn a_result_is_not_put_through_a_link() {
    let place = place();
    place.build();
    let elsewhere = place.work.parent().unwrap().join("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    std::fs::remove_dir_all(place.work.join("out")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, place.work.join("out")).unwrap();
    let odd = place.build();
    assert!(!err(&odd).contains("cc-cache: hit in"), "{}", err(&odd));
}

#[test]
fn the_probe_measures_both() {
    let place = place();
    let probe = place.cache(&["probe", "--samples", "2", "--files", "3", "--bytes", "1000"]);
    let all: Vec<lab_core::measure::Measure> =
        String::from_utf8(probe.stdout).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!(
        all.iter().map(|one| one.probe.as_str()).collect::<Vec<_>>(),
        ["cache.command", "cache.miss", "cache.hit"]
    );
    assert!(all.iter().all(|one| one.failures.is_empty() && one.metrics["wall_ms"].samples.len() == 2), "{all:?}");
    let left = std::fs::read_dir(&place.cache).unwrap();
    assert!(left.map(|one| one.unwrap().file_name()).all(|name| !name.to_string_lossy().starts_with("probe-")));
}
