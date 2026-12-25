//! What Cargo asks rustc for, read from its words.
//!
//! A library goes to another machine only if we know every option that it has. With any other it stays here, and nothing
//! is lost but time.

use serde::{Deserialize, Serialize};
use std::ffi::OsString;

/// Options about the code that mean the same on every machine with the same compiler, and that write nothing else.
const CODE: [&str; 33] = [
    "code-model",
    "codegen-units",
    "control-flow-guard",
    "debug-assertions",
    "debuginfo",
    "default-linker-libraries",
    "dwarf-version",
    "embed-bitcode",
    "extra-filename",
    "force-frame-pointers",
    "force-unwind-tables",
    "jump-tables",
    "link-arg",
    "link-args",
    "link-dead-code",
    "link-self-contained",
    "linker",
    "linker-flavor",
    "linker-plugin-lto",
    "llvm-args",
    "lto",
    "metadata",
    "opt-level",
    "overflow-checks",
    "panic",
    "prefer-dynamic",
    "relocation-model",
    "relro-level",
    "rpath",
    "strip",
    "symbol-mangling-version",
    "target-cpu",
    "target-feature",
];

/// Options with a value that is neither a file nor a folder.
const PLAIN: [&str; 17] = [
    "--edition",
    "--error-format",
    "--cfg",
    "--check-cfg",
    "--cap-lints",
    "--remap-path-scope",
    "--diagnostic-width",
    "--color",
    "--allow",
    "--warn",
    "--force-warn",
    "--deny",
    "--forbid",
    "-A",
    "-W",
    "-D",
    "-F",
];

/// Stands in a word for the folder where another machine has all that it gets: in `r` the files of this machine, each one
/// with its whole path, and in `d` the libraries and the macros that it needs, all together.
pub(super) const ROOT: &str = "@ROOT@";

/// What one call of rustc is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) enum Call {
    /// A question, of Cargo or of a build script. Nothing of the build is compiled.
    Asks,
    /// Only this machine does it, and why.
    Stays(String),
    /// A library whose code any machine can make.
    Goes(Library),
}

/// A library that Cargo wants.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Library {
    /// What rustc calls it, such as `serde_json`.
    pub name: String,
    /// How the names of its files begin, such as `serde_json-0123456789abcdef`.
    pub file: String,
    /// The folder where Cargo wants them.
    pub out: String,
    /// The files of the libraries that it names.
    pub externs: Vec<String>,
    /// The folders with those that they need in turn, one for each.
    pub folders: Vec<String>,
    /// All that Cargo says, besides the folder where the files go.
    pub words: Vec<String>,
    /// The same for another machine, with [`ROOT`] in its paths.
    pub there: Vec<String>,
}

impl Call {
    /// Reads the words that follow the name of the compiler.
    pub fn read(words: &[OsString]) -> Self {
        let Some(words) = words.iter().map(|word| word.to_str()).collect::<Option<Vec<_>>>() else {
            return Self::Stays("a word of its command is not text".to_owned());
        };
        if words.iter().any(|word| word.starts_with('@') || word.contains(ROOT)) {
            return Self::Stays("its command is in a file".to_owned());
        }
        // Cargo wants to hear JSON while a library is compiled. Build scripts that try the compiler do not.
        let json =
            words.contains(&"--error-format=json") || words.windows(2).any(|two| two == ["--error-format", "json"]);
        if !json || words.iter().any(|word| word.starts_with("--print")) {
            return Self::Asks;
        }
        Library::read(&words).map_or_else(Self::Stays, Self::Goes)
    }
}

impl Library {
    /// Reads all of it, or says why it cannot go anywhere.
    fn read(words: &[&str]) -> Result<Self, String> {
        let mut all = Self::default();
        let (mut extra, mut source, mut kinds, mut emit, mut hears) = ("", "", Vec::new(), "", false);
        let mut words = words.iter();
        while let Some(word) = words.next() {
            let (option, joined) = split(word);
            if ["-g", "-O"].contains(word) {
                all.say([*word], [*word]);
                continue;
            }
            if *word == "--test" {
                return Err("it is no library: test".to_owned());
            }
            // `--name=value` and `-Cvalue` are one word, `--name value` and `-C value` are two.
            let value = match joined {
                Some(value) => value,
                None => words.next().ok_or_else(|| format!("{option} has no value"))?,
            };
            // Where a path begins in the value, if it has one.
            let mut path = None;
            let mut there = None;
            match option {
                "" if value == "-" || !source.is_empty() => return Err("its source is not one file".to_owned()),
                "" => {
                    source = value;
                    path = Some(0);
                }
                "--crate-name" => all.name = value.to_owned(),
                "--crate-type" => kinds.extend(value.split(',')),
                "--emit" => emit = value,
                "--json" => hears = value.split(',').any(|one| one == "artifacts"),
                "--out-dir" => {
                    all.out = value.to_owned();
                    continue;
                }
                "--extern" => {
                    if let Some((name, path)) = value.split_once('=') {
                        all.externs.push(path.to_owned());
                        let file = path.rsplit('/').next().unwrap_or(path);
                        there = Some(format!("{name}={ROOT}/d/{file}"));
                    }
                }
                "-L" => {
                    let (kind, folder) = value.split_once('=').unwrap_or(("all", value));
                    if !["native", "framework"].contains(&kind) {
                        // There one folder has all of them.
                        all.folders.push(folder.to_owned());
                        all.words.push((*word).to_owned());
                        all.words.extend(joined.is_none().then(|| value.to_owned()));
                        continue;
                    }
                    path = Some(value.len() - folder.len());
                }
                "-l" if value.starts_with("static") => return Err("it has a library of C inside".to_owned()),
                "-l" => {}
                "-C" | "--codegen" => extra = code(value)?.unwrap_or(extra),
                "--remap-path-prefix" => path = Some(0),
                "--target" if value.ends_with(".json") => return Err("it is for a machine of its own".to_owned()),
                "--target" => {}
                _ if PLAIN.contains(&option) => {}
                _ => return Err(format!("it has an option that we do not know: {option}")),
            }
            let there = there.unwrap_or_else(|| match path.map(|at| value.split_at(at)) {
                Some((before, path)) if path.starts_with('/') => format!("{before}{ROOT}/r{path}"),
                _ => value.to_owned(),
            });
            match joined {
                Some(value) => all.say([*word], [&*format!("{}{there}", &word[..word.len() - value.len()])]),
                None => all.say([*word, value], [*word, &*there]),
            }
        }
        if let Some(other) =
            kinds.iter().find(|kind| !["lib", "rlib"].contains(kind)).or(kinds.is_empty().then_some(&"bin"))
        {
            // Those have a linker, or run while others compile.
            return Err(format!("it is no library: {other}"));
        }
        let mut emit: Vec<_> = emit.split(',').collect();
        emit.sort_unstable();
        if emit != ["dep-info", "link", "metadata"] || !hears {
            return Err("Cargo does not ask for its metadata first".to_owned());
        }
        if [&all.name, &all.out, extra, source].iter().any(|one| one.is_empty()) {
            return Err("Cargo asks for it in another way".to_owned());
        }
        if all.folders.contains(&all.out) {
            // Up to 1.99 the folder of all of them is one, and nobody says which ones this one needs.
            return Err("this Cargo is too old to say which libraries it needs: 1.100 does".to_owned());
        }
        all.file = format!("{}{extra}", all.name);
        all.there.push(format!("-Ldependency={ROOT}/d"));
        Ok(all)
    }

    /// Adds some words for here, and what another machine gets in their place.
    fn say<'a>(&mut self, here: impl IntoIterator<Item = &'a str>, there: impl IntoIterator<Item = &'a str>) {
        self.words.extend(here.into_iter().map(str::to_owned));
        self.there.extend(there.into_iter().map(str::to_owned));
    }

    /// What the compiler of here gets, besides the folder for the files. It says of every path that it is what it is: then
    /// the metadata is the same that another machine makes, which has to say it.
    pub fn here(&self) -> Vec<String> {
        // The last one that fits counts, so whatever Cargo says of a path goes before this.
        std::iter::once("--remap-path-prefix=/=/".to_owned()).chain(self.words.iter().cloned()).collect()
    }

    /// What the one of another machine gets.
    pub fn there(&self) -> Vec<String> {
        std::iter::once(format!("--remap-path-prefix={ROOT}/r=/")).chain(self.there.iter().cloned()).collect()
    }
}

/// The option and its value, if both are in this word. What is no option has no name.
fn split(word: &str) -> (&str, Option<&str>) {
    if word.starts_with("--") {
        return word.split_once('=').map_or((word, None), |(option, value)| (option, Some(value)));
    }
    match word.split_at_checked(2) {
        Some((option, "")) if option.starts_with('-') => (option, None),
        Some((option, value)) if option.starts_with('-') => (option, Some(value)),
        _ => ("", Some(word)),
    }
}

/// Looks at an option about the code. If it says how the names of the files end, that is the answer.
fn code(value: &str) -> Result<Option<&str>, String> {
    let (name, value) = value.split_once('=').unwrap_or((value, ""));
    match name.replace('_', "-").as_str() {
        "extra-filename" => Ok(Some(value)),
        "incremental" => Err("it is built in parts, and those that did not change are here".to_owned()),
        "target-cpu" if value == "native" => Err("it is for the processor of this machine".to_owned()),
        // On a Mac what stays apart is inside of a library too.
        "split-debuginfo" if value == "off" || (cfg!(target_os = "macos") && value == "unpacked") => Ok(None),
        "split-debuginfo" => Err("what a debugger needs of it goes to another file".to_owned()),
        name if CODE.contains(&name) => Ok(None),
        name => Err(format!("it has an option that we do not know: -C {name}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As Cargo says it.
    const SERDE: &str = "--crate-name serde --edition=2021 /home/ada/.cargo/registry/src/x/serde-1.0.0/src/lib.rs \
        --error-format=json --json=diagnostic-rendered-ansi,artifacts,future-incompat --crate-type lib \
        --emit=dep-info,metadata,link -C embed-bitcode=no -C debuginfo=2 --cfg feature=\"std\" \
        --check-cfg cfg(docsrs,test) -C metadata=0123 -C extra-filename=-0123456789abcdef --out-dir /w/build/serde/1/out \
        -L dependency=/w/build/itoa/2/out --extern serde_core=/w/build/serde_core/3/out/libserde_core-3.rmeta \
        --extern proc_macro --cap-lints allow -L native=/usr/lib -l z";

    fn read(text: &str) -> Call {
        Call::read(&text.split_whitespace().map(OsString::from).collect::<Vec<_>>())
    }

    fn library(text: &str) -> Library {
        match read(text) {
            Call::Goes(library) => library,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_library_of_cargo_goes() {
        let serde = library(SERDE);
        assert_eq!((serde.name.as_str(), serde.file.as_str()), ("serde", "serde-0123456789abcdef"));
        assert_eq!(serde.out, "/w/build/serde/1/out");
        assert_eq!(serde.externs, ["/w/build/serde_core/3/out/libserde_core-3.rmeta"]);
        assert_eq!(serde.folders, ["/w/build/itoa/2/out"]);
        // Here the same is asked, and the folder for the files is not said.
        let same =
            SERDE.split_whitespace().collect::<Vec<_>>().join(" ").replace("--out-dir /w/build/serde/1/out ", "");
        assert_eq!(serde.here().join(" "), format!("--remap-path-prefix=/=/ {same}"));
        // There every path is under a folder, and becomes ours again.
        let there = serde.there().join(" ");
        assert!(
            there.starts_with("--remap-path-prefix=@ROOT@/r=/ --crate-name serde --edition=2021 @ROOT@/r/home/ada")
        );
        for part in [
            " @ROOT@/r/home/ada/.cargo/registry/src/x/serde-1.0.0/src/lib.rs ",
            " --extern serde_core=@ROOT@/d/libserde_core-3.rmeta ",
            " --extern proc_macro --cap-lints ",
            " -L native=@ROOT@/r/usr/lib -l z",
            " -Ldependency=@ROOT@/d",
        ] {
            assert!(there.contains(part), "{part}: {there}");
        }
        assert!(!there.contains("/w/build") && there.matches("@ROOT@").count() == 5, "{there}");
    }

    #[test]
    fn paths_that_somebody_calls_otherwise_stay_so() {
        let more = format!("{SERDE} --remap-path-prefix=/home/ada=/a=b src/more.rs");
        assert_eq!(read(&more), Call::Stays("its source is not one file".to_owned()));
        let one = library(&format!("{SERDE} --remap-path-prefix=/home/ada=/a"));
        assert!(one.there().contains(&"--remap-path-prefix=@ROOT@/r/home/ada=/a".to_owned()));
        assert!(one.here().ends_with(&["--remap-path-prefix=/home/ada=/a".to_owned()]));
        let relative = library(&SERDE.replace("/home/ada/.cargo/registry/src/x/serde-1.0.0/", "crates/serde/"));
        assert!(relative.there().contains(&"crates/serde/src/lib.rs".to_owned()));
    }

    #[test]
    fn what_is_no_library_stays() {
        for (from, to, why) in [
            ("--crate-type lib", "--crate-type bin", "no library: bin"),
            ("--crate-type lib", "", "no library: bin"),
            ("--crate-type lib", "--crate-type proc-macro", "no library: proc-macro"),
            ("--crate-type lib", "--crate-type cdylib --crate-type lib", "no library: cdylib"),
            ("--crate-type lib", "--test", "no library: test"),
            ("--cap-lints allow", "-C incremental=/w/target/debug/incremental", "in parts"),
            ("--cap-lints allow", "-Cincremental=/x", "in parts"),
            ("--cap-lints allow", "-Ctarget-cpu=native", "processor of this machine"),
            ("--cap-lints allow", "-C save-temps", "do not know: -C save-temps"),
            ("--cap-lints allow", "-C profile-use=/x", "do not know: -C profile-use"),
            ("--cap-lints allow", "-Z threads=8", "do not know: -Z"),
            ("--cap-lints allow", "--sysroot /x", "do not know: --sysroot"),
            ("--cap-lints allow", "-C split-debuginfo=packed", "another file"),
            ("--cap-lints allow", "@/w/words", "in a file"),
            ("--cap-lints allow", "--cfg @ROOT@", "in a file"),
            ("-l z", "-l static=z", "library of C"),
            ("-l z", "-l static:+whole-archive=z", "library of C"),
            ("dep-info,metadata,link", "dep-info,metadata,link,asm", "metadata first"),
            ("artifacts,", "", "metadata first"),
            ("-C extra-filename=-0123456789abcdef", "", "another way"),
            ("/w/build/itoa/2/out", "/w/build/serde/1/out", "one folder"),
        ] {
            assert!(SERDE.contains(from), "{from}");
            match read(&SERDE.replace(from, to)) {
                Call::Stays(said) => assert!(said.contains(why), "{to}: {said}"),
                other => panic!("{to}: {other:?}"),
            }
        }
    }

    #[test]
    fn questions_are_no_work() {
        for question in [
            "-vV",
            "- --crate-name ___ --print=file-names --crate-type bin --error-format=json",
            "--crate-name probe0 --crate-type=lib --emit=metadata --out-dir /x -",
        ] {
            assert_eq!(read(question), Call::Asks, "{question}");
        }
    }
}
