//! What takes part when Cargo or rustc do, and nobody names: the C compiler that links, what somebody put in the place of
//! rustc, the program of a subcommand, and the SDK of a Mac. Nothing here starts any of them.

use crate::tools;
use lab_core::private::sha256;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The programs that take the place of those of Rust, as `[build]` has them. In a variable it is `RUSTC_WRAPPER`, or
/// `CARGO_BUILD_RUSTC_WRAPPER`.
const IN_PLACE: [&str; 4] = ["rustc", "rustdoc", "rustc-wrapper", "rustc-workspace-wrapper"];

/// The files that nobody named, by where they are said and not by what is said there: two places can say `./link.sh` and
/// mean two files, and a variable can have a secret. Nothing where there is none now: one that comes later is a change.
/// The configurations are the nearest first, each with its name.
pub fn programs(
    command: &[String],
    folder: &Path,
    env: &BTreeMap<String, OsString>,
    configurations: &[(&str, &Path)],
) -> BTreeMap<String, Option<PathBuf>> {
    let path = env.get("PATH");
    let mut all = BTreeMap::new();
    let mut add = |place: &str, said: &str, from: &Path| {
        // An empty wrapper is none.
        if !said.is_empty() {
            all.insert(format!("program {place}"), tools::find(said, from, path).ok());
        }
    };
    // rustc links with `cc`, whatever `CC` says, and `cc` starts `ld`. `CC` is for what a build script compiles.
    add("cc", "cc", folder);
    add("ld", "ld", folder);
    let mut compilers = Vec::new();
    for (name, value) in env {
        let value = value.to_string_lossy();
        let of_build = name.strip_prefix("CARGO_BUILD_").unwrap_or(name).to_lowercase().replace('_', "-");
        if name == "CC" || name == "CXX" {
            // It can be `sccache clang -m64`, or a path with a space: whoever compiles looks for the whole one first.
            let words = match tools::find(&value, folder, path) {
                Ok(_) => vec![&*value],
                Err(_) => value.split_whitespace().take_while(|word| !word.starts_with('-')).collect(),
            };
            for (at, word) in words.into_iter().enumerate() {
                add(&format!("{} of {name}", at + 1), word, folder);
            }
        } else if IN_PLACE.contains(&of_build.as_str()) {
            add(&format!("of {name}"), &value, folder);
            compilers.push((name.clone(), tools::find(&value, folder, path)));
        } else if name.starts_with("CARGO_TARGET_") && name.ends_with("_LINKER") {
            add(&format!("of {name}"), &value, folder);
        }
    }
    let mut aliases = BTreeMap::new();
    for (configuration, file) in configurations {
        // What cannot be read is for Cargo to say.
        let Some(said) = std::fs::read_to_string(file).ok().and_then(|text| text.parse::<toml::Table>().ok()) else {
            continue;
        };
        // A path is from the folder where `.cargo` is.
        let from = file.ancestors().nth(2).unwrap_or(folder);
        for (target, about) in said.get("target").and_then(toml::Value::as_table).into_iter().flatten() {
            if let Some(linker) = about.get("linker").and_then(toml::Value::as_str) {
                add(&format!("of target.{target}.linker in {configuration}"), linker, from);
            }
        }
        for name in IN_PLACE {
            if let Some(program) = said.get("build").and_then(|build| build.get(name)).and_then(toml::Value::as_str) {
                let place = format!("build.{name} in {configuration}");
                add(&format!("of {place}"), program, from);
                compilers.push((place, tools::find(program, from, path)));
            }
        }
        for (name, value) in said.get("alias").and_then(toml::Value::as_table).into_iter().flatten() {
            let words: Vec<String> = match value {
                toml::Value::String(text) => text.split_whitespace().map(str::to_owned).collect(),
                other => other.clone().try_into().unwrap_or_default(),
            };
            // The nearest one counts, and it is the first.
            aliases.entry(name.clone()).or_insert(words);
        }
    }
    for (place, file) in compilers {
        for (name, library) in file.map(|file| libraries(&file)).unwrap_or_default() {
            all.insert(format!("library {name} of {place}"), Some(library));
        }
    }
    if let Some((name, file)) = subcommand(command, &aliases).and_then(|name| {
        let name = format!("cargo-{name}");
        // Cargo looks in its own folder too, first unless the PATH has it.
        let home = env.get("CARGO_HOME").map(PathBuf::from);
        let home = home.or_else(|| env.get("HOME").map(|home| Path::new(home).join(".cargo")))?.join("bin");
        let said = path.is_some_and(|path| std::env::split_paths(path).any(|at| at == home));
        let own = if said { None } else { tools::find(&name, folder, Some(&home.into_os_string())).ok() };
        // `cargo build` has no program of its own.
        let file = own.or_else(|| tools::find(&name, folder, path).ok())?;
        Some((name, file))
    }) {
        all.insert(format!("program {name}"), Some(file));
    }
    all
}

/// What a rustc is apart from its program, which is small and stays the same when the compiler is built again: the
/// compiler itself and the standard library, if they are next to it.
fn libraries(rustc: &Path) -> Vec<(String, PathBuf)> {
    let Ok(rustc) = std::fs::canonicalize(rustc) else { return Vec::new() };
    let Some(root) = rustc.ancestors().nth(2) else { return Vec::new() };
    let inside = |at: &Path| {
        std::fs::read_dir(at).into_iter().flatten().flatten().map(|one| one.path()).collect::<Vec<PathBuf>>()
    };
    let targets = inside(&root.join("lib/rustlib"));
    if targets.is_empty() {
        return Vec::new();
    }
    // In `/usr/lib` there is much more than Rust.
    let ours = |file: &PathBuf| {
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        name.starts_with("librustc_driver") || name.starts_with("libLLVM")
    };
    let mut all: Vec<_> = inside(&root.join("lib")).into_iter().filter(ours).collect();
    all.extend(
        targets
            .iter()
            .flat_map(|at| ["lib", "bin", "codegen-backends"].map(|name| at.join(name)))
            .flat_map(|at| inside(&at)),
    );
    let name = |file: PathBuf| Some((file.strip_prefix(root).ok()?.display().to_string(), file));
    all.into_iter().filter(|file| file.is_file()).filter_map(name).collect()
}

/// The first word for Cargo that is not an option, and what it stands for if it is an alias.
fn subcommand(command: &[String], aliases: &BTreeMap<String, Vec<String>>) -> Option<String> {
    let (first, mut words) = command.split_first()?;
    if Path::new(first).file_name()? != "cargo" {
        return None;
    }
    // An alias of an alias has an end, unless somebody made a circle.
    for _ in 0..8 {
        let mut rest = words.iter();
        let word = loop {
            match rest.next()?.as_str() {
                "--config" | "--color" | "-C" | "-Z" => _ = rest.next(),
                word if word.starts_with(['-', '+']) => {}
                word => break word,
            }
        };
        match aliases.get(word) {
            Some(more) => words = more,
            None => return Some(word.to_owned()),
        }
    }
    None
}

/// The SDK that a Mac compiles with: its place, its version and its build. It is looked for as `xcrun` does, without
/// starting it. `system` is the root of the disk.
pub fn sdk(env: &BTreeMap<String, OsString>, system: &Path) -> String {
    let set = |name: &str| env.get(name).map(PathBuf::from);
    let selected = || std::fs::read_link(system.join("var/db/xcode_select_link")).ok();
    let usual = ["Applications/Xcode.app", "Library/Developer/CommandLineTools"].map(|at| system.join(at));
    let developer = set("DEVELOPER_DIR").or_else(selected).into_iter().chain(usual);
    let inside = developer.flat_map(|at| {
        const OF_XCODE: &str = "Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk";
        [at.join("Contents/Developer").join(OF_XCODE), at.join(OF_XCODE), at.join("SDKs/MacOSX.sdk")]
    });
    for sdk in set("SDKROOT").into_iter().chain(inside) {
        let Ok(place) = std::fs::canonicalize(sdk) else { continue };
        if let Ok(settings) = std::fs::read(place.join("SDKSettings.json")) {
            let build =
                std::fs::read(place.join("System/Library/CoreServices/SystemVersion.plist")).unwrap_or_default();
            return sha256(&[place.as_os_str().as_encoded_bytes(), &settings, &build].join(&0));
        }
    }
    "not found".to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_subcommand_is_the_first_word_that_is_not_an_option() {
        let words = |text: &str| text.split(' ').map(str::to_owned).collect::<Vec<_>>();
        let aliases = [("nt", "--color always nextest run"), ("a", "b"), ("b", "a")];
        let aliases = aliases.map(|(name, text)| (name.to_owned(), words(text))).into();
        for (command, found) in [
            ("cargo nextest run", Some("nextest")),
            ("/x/cargo +nightly --config a=1 -q clippy --all", Some("clippy")),
            ("cargo nt x", Some("nextest")),
            ("cargo a", None),
            ("cargo --version", None),
            ("rustc x", None),
        ] {
            assert_eq!(subcommand(&words(command), &aliases).as_deref(), found, "{command}");
        }
    }

    #[test]
    fn another_sdk_is_another_word() {
        let disk = tempfile::tempdir().unwrap();
        let root = disk.path();
        let make = |at: &str, version: &str| {
            std::fs::create_dir_all(root.join(at)).unwrap();
            std::fs::write(root.join(at).join("SDKSettings.json"), version).unwrap();
        };
        let ask = |env: &[(&str, &str)]| {
            sdk(&env.iter().map(|(name, at)| ((*name).to_owned(), root.join(at).into())).collect(), root)
        };
        assert_eq!(ask(&[]), "not found");
        make("Library/Developer/CommandLineTools/SDKs/MacOSX.sdk", "15.2");
        let tools = ask(&[]);
        make("Library/Developer/CommandLineTools/SDKs/MacOSX.sdk", "15.4");
        let newer = ask(&[]);
        const INSIDE: &str = "Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk";
        make(&format!("beta/Contents/Developer/{INSIDE}"), "15.4");
        make("mine.sdk", "15.4");
        std::fs::create_dir_all(root.join("var/db")).unwrap();
        std::os::unix::fs::symlink(root.join("beta/Contents/Developer"), root.join("var/db/xcode_select_link"))
            .unwrap();
        let selected = ask(&[]);
        let all = [&tools, &newer, &selected, &ask(&[("SDKROOT", "mine.sdk")])];
        for (at, one) in all.iter().enumerate() {
            assert!(*one != "not found" && !all[..at].contains(one), "{at}");
        }
        // `xcrun` takes the folder of the application too.
        assert_eq!(ask(&[("DEVELOPER_DIR", "beta")]), selected);
        assert_eq!(ask(&[("DEVELOPER_DIR", "Library/Developer/CommandLineTools")]), newer);
        assert_eq!(ask(&[("SDKROOT", "macosx")]), selected);
    }
}
