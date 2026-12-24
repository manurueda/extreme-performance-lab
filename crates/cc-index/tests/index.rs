//! That an answer is always of the revision that was asked about, whatever happens to the files and to the index.

mod common;

use cc_index::symbols::Kind;
use cc_index::{Filter, Index, Name, Options, Page, Source, verify};
use common::{Place, search, write};
use proptest::prelude::*;
use std::time::Duration;

#[test]
fn what_nobody_has_committed_counts() {
    let place = Place::new();
    place.write("src/a.rs", "fn first() {}\n");
    place.write("src/gone.rs", "fn first() {}\n");
    place.write(".gitignore", "target/\n");
    let commit = place.commit();
    let index = place.index();
    assert_eq!(search(&index, "first"), ["src/a.rs:1", "src/gone.rs:1"]);
    assert_eq!(index.view().unwrap().revision().commit.as_deref(), Some(&commit[..]));
    assert_eq!(index.view().unwrap().revision().changed, Some(0));

    place.write("src/a.rs", "\nfn second() {}\n");
    place.write("new/b.rs", "fn first() {}\n");
    place.write("target/c.rs", "fn first() {}\n");
    std::fs::remove_file(place.code().join("src/gone.rs")).unwrap();
    assert_eq!(search(&index, "first"), ["new/b.rs:1"]);
    assert_eq!(search(&index, "second"), ["src/a.rs:2"]);
    assert_eq!(index.view().unwrap().revision().changed, Some(3));

    // The commit still says what it said.
    let old = Index::new(place.store(), Source::Commit(place.code(), "HEAD".to_owned()));
    assert_eq!(search(&old, "first"), ["src/a.rs:1", "src/gone.rs:1"]);
    assert_eq!(search(&old, "second"), [""; 0]);
    // The clean files and the commit are the same code, so they have the same fingerprint.
    place.git(&["stash", "--quiet", "--include-untracked"]);
    assert_eq!(index.view().unwrap().revision().files, old.view().unwrap().revision().files);
}

#[test]
fn only_what_is_different_is_indexed() {
    let place = Place::new();
    for n in 0..30 {
        place.write(&format!("src/f{n}.rs"), format!("fn f{n}() {{}}\n"));
    }
    let first = place.commit();
    assert_eq!(place.index().view().unwrap().built().indexed, 30);
    // Another program, the same files.
    let built = place.index().view().unwrap().built().clone();
    assert_eq!((built.indexed, built.reused), (0, 30));

    place.write("src/f3.rs", "fn other() {}\n");
    place.git(&["mv", "src/f4.rs", "src/moved.rs"]);
    place.commit();
    assert_eq!(place.index().view().unwrap().built().indexed, 1);

    // Another worktree of the first commit has nothing new, and has answers of its own.
    place.git(&["worktree", "add", "--quiet", "--detach", "../other", &first]);
    let other = Index::new(place.store(), Source::Folder(place.path("other")));
    assert_eq!(other.view().unwrap().built().indexed, 0);
    assert_eq!(search(&other, "fn f3"), ["src/f3.rs:1"]);
    assert_eq!(search(&other, "fn f4"), ["src/f4.rs:1"]);
    assert_eq!(search(&place.index(), "fn f3"), [""; 0]);
    assert_eq!(search(&place.index(), "fn f4"), ["src/moved.rs:1"]);
    write(&place.path("other"), "src/f3.rs", "fn mine() {}\n");
    assert_eq!(search(&other, "mine"), ["src/f3.rs:1"]);
    assert_eq!(search(&place.index(), "mine"), [""; 0]);

    // So has a commit that is on no disk.
    let commit = Index::new(place.store(), Source::Commit(place.code(), first));
    assert_eq!(commit.view().unwrap().built().indexed, 0);
    assert!(Index::new(place.store(), Source::Commit(place.code(), "--all".into())).view().is_err());
}

#[test]
fn symbols_have_filters_and_pages() {
    let place = Place::new();
    place.write("a.rs", "pub struct Reader;\nimpl Reader { fn read(&self) {} }\nfn main() { Reader.read() }\n");
    place.write("b.py", "def read():\n    return read()\n");
    let index = place.index();
    let all = Filter::default();
    let page = Page::default();
    let found = index.definitions(&Name::Is("read".into()), &[], &all, page).unwrap();
    assert_eq!(found.total, 2);
    assert_eq!(found.found[0].inside, "Reader");
    assert_eq!(found.found[0].text, "impl Reader { fn read(&self) {} }");
    assert_eq!(index.definitions(&Name::Is("read".into()), &[Kind::Method], &all, page).unwrap().total, 1);
    let begins = index.definitions(&Name::Begins("Re".into()), &[], &all, page).unwrap();
    assert_eq!(begins.found.iter().map(|one| &one.name[..]).collect::<Vec<_>>(), ["Reader"]);
    let regex = regex::Regex::new("(?i)^READ").unwrap();
    assert_eq!(index.definitions(&Name::Matches(regex), &[], &all, page).unwrap().total, 3);

    let python = Filter::new(&["*.py".into()], None).unwrap();
    assert_eq!(index.references("read", false, &[], &python, page).unwrap().total, 1);
    assert_eq!(index.references("read", true, &[], &all, page).unwrap().total, 4);
    let mut lines = Vec::new();
    let mut page = Page { limit: 1, offset: 0 };
    loop {
        let answer = index.references("read", true, &[], &all, page).unwrap();
        lines.extend(answer.found.iter().map(|one| format!("{}:{}", one.path, one.line)));
        let Some(next) = answer.next else { break };
        page.offset = next;
    }
    assert_eq!(lines, ["a.rs:2", "a.rs:3", "b.py:1", "b.py:2"]);
    let past = index.references("read", true, &[], &all, Page { limit: 1, offset: 99 }).unwrap();
    assert_eq!((past.found.len(), past.total, past.next), (0, 4, None));
}

#[test]
fn what_is_damaged_is_made_again() {
    let place = Place::new();
    for n in 0..200 {
        place.write(&format!("f{n}.rs"), format!("fn common() {{ only_{n}() }}\n"));
    }
    let expected = search(&place.index(), "only_77");
    assert_eq!(expected, ["f77.rs:1"]);
    let files = |part: &str| -> Vec<_> {
        let folder = place.path("index/v1").join(part);
        std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()).collect()
    };
    for part in ["packs", "lists"] {
        for path in files(part) {
            let good = std::fs::read(&path).unwrap();
            let mut damages = vec![Vec::new(), good[..good.len() / 2].to_vec(), vec![0; good.len()]];
            for at in (0..good.len()).step_by(good.len() / 40) {
                let mut bad = good.clone();
                bad[at] ^= 0x10;
                damages.push(bad);
            }
            for bad in damages {
                for now in files("packs").into_iter().chain(files("lists")) {
                    std::fs::remove_file(now).unwrap();
                }
                std::fs::write(&path, bad).unwrap();
                let index = place.index();
                assert_eq!(search(&index, "only_77"), expected);
                assert_eq!(
                    index
                        .definitions(&Name::Is("common".into()), &[], &Filter::default(), Page::default())
                        .unwrap()
                        .total,
                    200
                );
            }
        }
    }
}

#[test]
fn cleaning_takes_only_what_nobody_uses() {
    let place = Place::new();
    place.write("a.rs", "fn stays() {}\n");
    place.write("b.rs", "fn goes() {}\n");
    let first = place.commit();
    let day = Duration::from_secs(24 * 3600);
    place.index().view().unwrap();
    place.git(&["worktree", "add", "--quiet", "--detach", "../other", &first]);
    let other = Index::new(place.store(), Source::Folder(place.path("other")));
    write(&place.path("other"), "c.rs", "fn other() {}\n");
    other.view().unwrap();
    place.write("b.rs", "fn new() {}\n");
    let index = place.index();
    index.view().unwrap();

    let cleaned = place.store().clean(day).unwrap();
    assert_eq!((cleaned.lists_removed, cleaned.pieces_removed, cleaned.pieces), (0, 0, 4));
    std::fs::remove_dir_all(place.path("other")).unwrap();
    let cleaned = place.store().clean(day).unwrap();
    assert_eq!((cleaned.lists_removed, cleaned.pieces_removed, cleaned.pieces), (1, 2, 2));
    assert!(cleaned.bytes < cleaned.bytes_before);
    // Whoever was open goes on, and nothing has to be made again.
    assert_eq!(search(&index, "stays"), ["a.rs:1"]);
    assert_eq!(place.index().view().unwrap().built().indexed, 0);
    let cleaned = place.store().clean(Duration::ZERO).unwrap();
    assert_eq!(cleaned.pieces, 0);
    assert_eq!(search(&index, "stays"), ["a.rs:1"]);
}

#[test]
fn many_small_packs_become_one() {
    let place = Place::new();
    let index = place.index();
    for n in 0..80 {
        place.write("a.rs", format!("fn now_{n}() {{}}\n"));
        assert_eq!(search(&index, &format!("now_{n}(")), ["a.rs:1"]);
    }
    let packs = std::fs::read_dir(place.path("index/v1/packs")).unwrap().count();
    assert!(packs <= 40, "{packs}");
    place.write("a.rs", "fn now_3() {}\n");
    assert_eq!(place.index().view().unwrap().built().indexed, 0);
}

#[test]
fn a_folder_without_git() {
    let home = tempfile::tempdir().unwrap();
    write(home.path(), "a/b.txt", "needle\n");
    let store = cc_index::Store::open(&home.path().join("index")).unwrap();
    let index = Index::new(store, Source::Folder(home.path().join("a")));
    assert_eq!(search(&index, "needle"), ["b.txt:1"]);
    assert_eq!(index.view().unwrap().revision().commit, None);
}

#[test]
fn files_that_are_no_text_are_left_out_and_counted() {
    let place = Place::new();
    place.write("a.bin", b"needle\0");
    place.write("latin.txt", b"caf\xe9 needle\n");
    let answer = place.index().search("needle", &Options::default(), &Filter::default(), Page::default()).unwrap();
    assert_eq!((answer.total, answer.left_out), (1, 1));
    assert_eq!(answer.found[0].text, "caf\u{fffd} needle");
    assert_eq!(answer.found[0].column, 6);
}

/// What somebody does to a repository between two questions.
#[derive(Debug, Clone)]
enum Step {
    Write(u8, String),
    Remove(u8),
    Commit,
    Clean,
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        6 => (0u8..6, "((fn|let|use) (ab|abc|bcd|xyz)[ ;(){}]{0,3}\n){0,6}").prop_map(|(n, text)| Step::Write(n, text)),
        1 => (0u8..6).prop_map(Step::Remove),
        1 => Just(Step::Commit),
        1 => Just(Step::Clean),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 16, max_shrink_iters: 40, ..ProptestConfig::default() })]

    #[test]
    fn it_always_says_the_same_as_reading_the_files(steps in prop::collection::vec(step(), 1..12)) {
        let place = Place::new();
        let index = place.index();
        let names = ["a.rs", "b.py", "c/d.ts", "c/e.go", "f.txt", "g.js"];
        for step in steps {
            match step {
                Step::Write(n, text) => place.write(names[n as usize], text),
                Step::Remove(n) => drop(std::fs::remove_file(place.code().join(names[n as usize]))),
                Step::Commit => {
                    place.git(&["add", "--all"]);
                    place.git(&["commit", "--quiet", "--allow-empty", "--message", "x"]);
                }
                Step::Clean => drop(place.store().clean(Duration::from_secs(60)).unwrap()),
            }
            let report = index.ask(|view| {
                let mut patterns = verify::sample(view, 6)?;
                patterns.push(("ab|xyz".to_owned(), Options::default()));
                patterns.push(("ABC?".to_owned(), Options { ignore_case: true, ..Options::default() }));
                verify::verify(view, &patterns)
            }).unwrap();
            prop_assert_eq!(report.differences, Vec::<String>::new());
        }
    }
}

#[test]
fn an_index_inside_of_the_code_is_not_code() {
    let home = tempfile::tempdir().unwrap();
    write(home.path(), "b.txt", "needle\n");
    let store = cc_index::Store::open(&home.path().join("lab/index")).unwrap();
    let index = Index::new(store, Source::Folder(home.path().to_owned()));
    let first = index.view().unwrap().revision().clone();
    assert_eq!(index.view().unwrap().built().files, 1);
    assert_eq!(*index.view().unwrap().revision(), first);
}

#[test]
fn how_many_files_are_changed_is_what_git_says() {
    let place = Place::new();
    let index = place.index();
    let check = |what: &str| {
        // Twice, because the second time nobody asks Git if nothing has moved.
        for _ in 0..2 {
            let revision = index.view().unwrap().revision().clone();
            let status = place.git(&["status", "--porcelain", "--untracked-files=all", "--no-renames"]);
            let expected = revision.commit.is_some().then_some(status.lines().count() as u64);
            assert_eq!(revision.changed, expected, "{what}: {status}");
        }
    };
    place.write("a.rs", "fn a() {}\n");
    place.write("b.sh", "echo\n");
    std::os::unix::fs::symlink("a.rs", place.code().join("link")).unwrap();
    check("there is no commit");
    // So that the files are old enough to be known by what the disk says of them.
    let settled = |what: &str| {
        let limit = std::time::Instant::now() + Duration::from_secs(20);
        let old =
            |view: &cc_index::index::View| view.files().iter().all(|entry| entry.mark != cc_index::files::Mark::Fresh);
        while !old(&index.view().unwrap()) {
            assert!(std::time::Instant::now() < limit, "{what}");
        }
        check(what);
    };
    place.commit();
    settled("clean");
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(place.code().join("b.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
    settled("it can be executed");
    std::fs::remove_file(place.code().join("link")).unwrap();
    std::os::unix::fs::symlink("b.sh", place.code().join("link")).unwrap();
    settled("a link goes somewhere else");
    place.write("new.rs", "");
    settled("a new one");
    place.git(&["add", "new.rs"]);
    settled("Git has it");
    std::fs::create_dir(place.code().join("inside")).unwrap();
    place.git(&["init", "--quiet", "inside"]);
    settled("another repository");
    std::fs::remove_file(place.code().join("a.rs")).unwrap();
    settled("one is gone");
    place.git(&["rm", "--quiet", "--cached", "a.rs"]);
    settled("Git knows that it is gone");
    place.git(&["commit", "--quiet", "--message", "x"]);
    settled("a commit of some of it");
}
