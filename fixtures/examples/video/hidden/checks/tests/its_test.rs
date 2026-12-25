//! The test that was asked for passes with the code that was left, and fails with the code of 2.0.
//!
//! Both are looked at in copies of the project, that differ in `src/` and in nothing else.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Copies a folder without what Cargo and Git keep in it, and without us.
fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().map(Result::unwrap) {
        let name = entry.file_name();
        if ["target", "checks", ".git"].iter().any(|not| name == *not) {
            continue;
        }
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &to.join(name));
        } else {
            fs::copy(entry.path(), to.join(name)).unwrap();
        }
    }
}

/// A copy of the project, with this in the place of its `src/`.
fn project(name: &str, code: &Path) -> PathBuf {
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    if folder.exists() {
        fs::remove_dir_all(&folder).unwrap();
    }
    copy(Path::new(".."), &folder);
    fs::remove_dir_all(folder.join("src")).unwrap();
    copy(code, &folder.join("src"));
    folder
}

/// Whether Cargo ended well with these arguments, and what it said.
fn cargo(folder: &Path, arguments: &[&str]) -> (bool, String) {
    let said = Command::new(env!("CARGO"))
        .args(["test", "--offline", "--test", "quality"])
        .args(arguments)
        .current_dir(folder)
        .output()
        .unwrap();
    (said.status.success(), String::from_utf8_lossy(&[said.stdout, said.stderr].concat()).into_owned())
}

#[test]
fn it_passes_now_and_would_have_failed_with_2_0() {
    assert!(Path::new("../tests/quality.rs").is_file(), "there is no tests/quality.rs");

    let now = project("now", Path::new("../src"));
    let (passes, said) = cargo(&now, &[]);
    assert!(passes, "tests/quality.rs does not pass with the code that was left:\n{said}");
    assert!(!said.contains(" 0 passed"), "there is no test in tests/quality.rs:\n{said}");

    let then = project("then", Path::new("version-2.0/src"));
    let (compiles, said) = cargo(&then, &["--no-run"]);
    assert!(compiles, "tests/quality.rs does not compile with the code of 2.0:\n{said}");
    let (passes, said) = cargo(&then, &[]);
    assert!(!passes, "tests/quality.rs does not notice what is wrong with 2.0:\n{said}");
    assert!(said.contains("test result: FAILED"), "it did not get to say anything about 2.0:\n{said}");
}
