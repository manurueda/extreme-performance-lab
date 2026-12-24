//! What the program answers, and what is there when it is opened again.

mod common;

use common::{Folder, good, run};

#[test]
fn keys_are_there_the_next_time() {
    let folder = Folder::new();
    assert_eq!(good(&folder.0, "SET a 1\nSET b \"two words\"\nDEL a\nDEL a"), ["OK", "OK", "1", "0"]);
    assert_eq!(good(&folder.0, "GET a\nget b"), ["(nil)", "two words"]);
}

#[test]
fn numbers() {
    let folder = Folder::new();
    assert_eq!(good(&folder.0, "INCR n\nINCR n 41\nINCR n -2"), ["1", "42", "40"]);
    let (lines, code) = run(&folder.0, "SET t text\nINCR t\nGET t\nINCR n 9223372036854775807\nGET n");
    assert!(lines[1].starts_with("error: ") && lines[3].starts_with("error: "), "{lines:?}");
    assert_eq!((&lines[2][..], &lines[4][..], code), ("text", "40", 1));
}

#[test]
fn selects() {
    let folder = Folder::new();
    good(&folder.0, "SET s:apple 12\nSET s:fig 7\nSET s:kiwi 100\nSET s:lime none\nSET other 1");
    for (select, expected) in [
        ("SELECT keys FROM s:*", &["s:apple", "s:fig", "s:kiwi", "s:lime"][..]),
        ("SELECT pairs FROM s:* WHERE value < 50", &["s:apple = 12", "s:fig = 7"]),
        ("SELECT keys FROM s:* ORDER BY value DESC LIMIT 2", &["s:lime", "s:kiwi"]),
        ("SELECT count FROM *", &["5"]),
        ("SELECT sum FROM s:* WHERE key != s:lime", &["119"]),
        ("SELECT values FROM other", &["1"]),
        ("SELECT values FROM nobody", &["(empty)"]),
    ] {
        assert_eq!(good(&folder.0, select), expected, "{select}");
    }
}

#[test]
fn a_snapshot_begins_a_new_log() {
    let folder = Folder::new();
    good(&folder.0, "SET a 1\nSET b 2");
    let before = std::fs::metadata(folder.file("log")).unwrap().len();
    good(&folder.0, "SNAPSHOT\nSET c 3");
    assert!(std::fs::metadata(folder.file("log")).unwrap().len() < before);
    assert_eq!(good(&folder.0, "SELECT pairs FROM *"), ["a = 1", "b = 2", "c = 3"]);
}

#[test]
fn the_last_record_may_be_cut_and_no_other_one() {
    let folder = Folder::new();
    good(&folder.0, "SET a 1\nSET b 2");
    let whole = std::fs::read(folder.file("log")).unwrap();
    std::fs::write(folder.file("log"), &whole[..whole.len() - 1]).unwrap();
    assert_eq!(good(&folder.0, "SELECT pairs FROM *\nSET c 3"), ["a = 1", "OK"]);
    assert_eq!(good(&folder.0, "SELECT pairs FROM *"), ["a = 1", "c = 3"]);

    let mut damaged = whole;
    damaged[25] ^= 1;
    std::fs::write(folder.file("log"), damaged).unwrap();
    assert_eq!(run(&folder.0, "GET a").1, 2);
}
