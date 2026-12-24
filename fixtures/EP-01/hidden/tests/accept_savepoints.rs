//! Going back to the middle of a transaction.

mod accept_common;

use accept_common::{Folder, good, run};

#[test]
fn going_back_and_on() {
    let folder = Folder::new();
    good(&folder.0, "SET a 1\nSET b 1");
    let lines = good(
        &folder.0,
        "BEGIN\nSET a 2\nSAVEPOINT half\nDEL b\nSET a 3\nSET c 3\nROLLBACK TO half\nSELECT pairs FROM *\nSET d 4\nCOMMIT",
    );
    assert_eq!(lines, ["OK", "OK", "OK", "1", "OK", "OK", "OK", "a = 2", "b = 1", "OK", "OK"]);
    assert_eq!(good(&folder.0, "SELECT pairs FROM *"), ["a = 2", "b = 1", "d = 4"]);
}

#[test]
fn a_savepoint_stays() {
    let folder = Folder::new();
    let commands = "BEGIN\nINCR n\nsavepoint s\nINCR n\nrollback to s\nINCR n 10\nROLLBACK TO s\nGET n\nCOMMIT\nGET n";
    assert_eq!(good(&folder.0, commands), ["OK", "1", "OK", "2", "OK", "11", "OK", "1", "OK", "1"]);
}

#[test]
fn the_ones_that_came_after_are_gone() {
    let folder = Folder::new();
    let commands = "BEGIN\nSAVEPOINT one\nSET a 1\nSAVEPOINT two\nSET a 2\nROLLBACK TO one\nROLLBACK TO two\nGET a\n\
                    SET b 1\nROLLBACK TO one\nGET b\nCOMMIT";
    let (lines, code) = run(&folder.0, commands);
    assert!(lines[6].starts_with("error: "), "{lines:?}");
    assert_eq!((&lines[7..], code), (&["(nil)", "OK", "OK", "(nil)", "OK"].map(str::to_owned)[..], 1));
}

#[test]
fn of_two_with_the_same_name_the_newest_counts() {
    let folder = Folder::new();
    let commands = "BEGIN\nSET a 1\nSAVEPOINT s\nSET a 2\nSAVEPOINT s\nSET a 3\nROLLBACK TO s\nGET a\nROLLBACK TO s\nGET a\nCOMMIT";
    let lines = good(&folder.0, commands);
    assert_eq!((&lines[7][..], &lines[9][..]), ("2", "2"));
}

#[test]
fn one_that_does_not_exist_changes_nothing() {
    let folder = Folder::new();
    let (lines, code) = run(&folder.0, "BEGIN\nSET a 1\nROLLBACK TO nowhere\nSET b 1\nCOMMIT");
    assert!(lines[2].starts_with("error: "), "{lines:?}");
    assert_eq!((&lines[4][..], code), ("OK", 1));
    assert_eq!(good(&folder.0, "SELECT pairs FROM *"), ["a = 1", "b = 1"]);
}

#[test]
fn they_do_not_live_longer_than_their_transaction() {
    let folder = Folder::new();
    for end in ["COMMIT", "ROLLBACK"] {
        let (lines, code) =
            run(&folder.0, &format!("BEGIN\nSAVEPOINT s\n{end}\nBEGIN\nSET a 1\nROLLBACK TO s\nGET a\nROLLBACK"));
        assert!(lines[5].starts_with("error: "), "{lines:?}");
        assert_eq!((&lines[6][..], code), ("1", 1), "{end}");
    }
}
