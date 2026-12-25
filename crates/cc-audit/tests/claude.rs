//! What the real Claude Code answers when it is asked for its options.
//!
//! Only where `CC_E2E_CLAUDE` says which `claude` to start, as `.github/workflows/e2e.yml` does.

use cc_audit::inventory::DOCUMENTED;
use cc_audit::{Places, audit};
use std::collections::BTreeMap;
use std::path::Path;

#[test]
fn the_options_that_we_know_are_those_that_it_tells() {
    let Some(claude) = std::env::var_os("CC_E2E_CLAUDE") else {
        eprintln!("CC_E2E_CLAUDE does not say which Claude Code, so nobody looked");
        return;
    };
    let folder = tempfile::tempdir().unwrap();
    let (home, bin) = (folder.path().join("home"), folder.path().join("bin"));
    for folder in [&home, &bin] {
        std::fs::create_dir(folder).unwrap();
    }
    std::os::unix::fs::symlink(Path::new(&claude), bin.join("claude")).unwrap();
    let environment = BTreeMap::from([("PATH", &bin), ("HOME", &home)]);
    let environment =
        environment.into_iter().map(|(name, path)| (name.to_owned(), path.display().to_string())).collect();
    let all = audit(&Places::of(&home, Some(&home), environment).unwrap(), None).unwrap().inventory;

    let options = all.options.value().unwrap_or_else(|| panic!("{:?}", all.options));
    for name in ["--model", "--print", "--setting-sources", "mcp"] {
        assert!(options.names.iter().any(|one| one == name), "{name}: {options:?}");
    }
    let version = all.installations[0].version.value().unwrap();
    println!("{version}: new {:?}, gone {:?}", options.new, options.gone);
    // Of another version we only want to be told.
    if version == DOCUMENTED {
        assert!(options.new.is_empty() && options.gone.is_empty(), "{options:?}");
    }
    assert_eq!(std::fs::read_dir(&home).unwrap().count(), 0, "asking left something behind");
}
