//! What a transaction does while the program runs.

mod accept_common;

use accept_common::{Folder, good, run};

const STOCK: &str = "SET s:apple 12\nSET s:fig 7\nSET s:kiwi 100\nSET t:nut 5";

fn is_error(line: &str) -> bool {
    line.starts_with("error: ") && line.len() > "error: ".len()
}

#[test]
fn commit_keeps_everything() {
    let folder = Folder::new();
    good(&folder.0, STOCK);
    let lines = good(
        &folder.0,
        "begin\nINCR s:apple -2\nINCR s:fig 2\nDEL t:nut\nSET new \"a b\"\nCommit\nSELECT pairs FROM *",
    );
    assert_eq!(lines, ["OK", "10", "9", "1", "OK", "OK", "new = a b", "s:apple = 10", "s:fig = 9", "s:kiwi = 100"]);
    assert_eq!(good(&folder.0, "SELECT pairs FROM *"), lines[6..]);
}

#[test]
fn rollback_keeps_nothing() {
    let folder = Folder::new();
    good(&folder.0, STOCK);
    let before = good(&folder.0, "SELECT pairs FROM *");
    let lines = good(&folder.0, "BEGIN\nSET s:apple 0\nDEL s:fig\nSET zzz 1\nROLLBACK\nSELECT pairs FROM *");
    assert_eq!(lines[..5], ["OK", "OK", "1", "OK", "OK"]);
    assert_eq!(lines[5..], before);
    assert_eq!(good(&folder.0, "SELECT pairs FROM *"), before);
    // And the next one begins from nothing.
    assert_eq!(good(&folder.0, "BEGIN\nSET a 1\nROLLBACK\nBEGIN\nSET b 2\nCOMMIT\nGET a\nGET b")[6..], ["(nil)", "2"]);
}

#[test]
fn every_command_sees_the_changes() {
    let folder = Folder::new();
    good(&folder.0, STOCK);
    let commands = "BEGIN\nDEL s:fig\nDEL s:fig\nGET s:fig\nINCR s:fig\nINCR s:fig 4\nGET s:fig\nDEL s:kiwi\nINCR s:kiwi -1\n\
                    DEL never\nSET never 1\nDEL never\nGET never\nCOMMIT";
    let expected = ["OK", "1", "0", "(nil)", "1", "5", "5", "1", "-1", "0", "OK", "1", "(nil)", "OK"];
    assert_eq!(good(&folder.0, commands), expected);
    assert_eq!(good(&folder.0, "SELECT pairs FROM *"), ["s:apple = 12", "s:fig = 5", "s:kiwi = -1", "t:nut = 5"]);
}

#[test]
fn selects_see_the_changes() {
    let folder = Folder::new();
    good(&folder.0, STOCK);
    let changes =
        "BEGIN\nDEL s:fig\nSET s:lime 3\nSET s:apple 40\nSET s:a 41\nDEL s:kiwi\nSET s:zebra x\nDEL s:zebra\n";
    for (select, expected) in [
        ("SELECT pairs FROM s:*", &["s:a = 41", "s:apple = 40", "s:lime = 3"][..]),
        ("SELECT keys FROM *", &["s:a", "s:apple", "s:lime", "t:nut"]),
        ("SELECT values FROM s:* ORDER BY value", &["3", "40", "41"]),
        ("SELECT keys FROM s:* ORDER BY key DESC LIMIT 2", &["s:lime", "s:apple"]),
        ("SELECT count FROM s:* WHERE value > 12", &["2"]),
        ("SELECT sum FROM *", &["89"]),
        ("SELECT values FROM s:apple", &["40"]),
        ("SELECT values FROM s:fig", &["(empty)"]),
        ("SELECT keys FROM s:k*", &["(empty)"]),
    ] {
        let lines = good(&folder.0, &format!("{changes}{select}\nROLLBACK"));
        assert_eq!(&lines[8..lines.len() - 1], expected, "{select}");
        // The same after it is kept, in a copy.
        let copy = folder.copy();
        assert_eq!(&good(&copy.0, &format!("{changes}COMMIT\n{select}"))[9..], expected, "{select}");
        assert_eq!(good(&copy.0, select), expected, "{select}");
    }
}

#[test]
fn what_is_out_of_place_is_an_error_and_changes_nothing() {
    let folder = Folder::new();
    for alone in ["COMMIT", "ROLLBACK", "SAVEPOINT a", "ROLLBACK TO a"] {
        let (lines, code) = run(&folder.0, &format!("{alone}\nSET a 1\nGET a"));
        assert!(is_error(&lines[0]), "{alone}: {lines:?}");
        assert_eq!((&lines[1..], code), (&["OK".to_owned(), "1".to_owned()][..], 1), "{alone}");
    }
    // The second BEGIN does not end the first one, nor begin it again.
    let (lines, code) =
        run(&folder.0, "BEGIN\nSET a 2\nBEGIN\nSNAPSHOT\nGET a\nSET b 2\nROLLBACK\nSELECT pairs FROM *");
    assert!(is_error(&lines[2]) && is_error(&lines[3]), "{lines:?}");
    assert_eq!((&lines[4][..], &lines[7..], code), ("2", &["a = 1".to_owned()][..], 1));
    // And it can still be kept.
    let (lines, _) = run(&folder.0, "BEGIN\nSET a 3\nBEGIN\nSNAPSHOT\nCOMMIT\nCOMMIT\nGET a");
    assert_eq!((&lines[4][..], &lines[6][..]), ("OK", "3"), "{lines:?}");
    assert!(is_error(&lines[5]), "{lines:?}");
    assert_eq!(good(&folder.0, "GET a\nSNAPSHOT\nGET a"), ["3", "OK", "3"]);
}

#[test]
fn a_command_that_fails_does_not_end_the_transaction() {
    let folder = Folder::new();
    good(&folder.0, "SET text hello\nSET big 9223372036854775807");
    let commands = "BEGIN\nSET a 1\nINCR text\nSTE b 2\nINCR big\nSELECT sum FROM *\nGET a\nSET b 2\nCOMMIT";
    let (lines, code) = run(&folder.0, commands);
    assert!(lines[2..6].iter().all(|line| is_error(line)), "{lines:?}");
    assert_eq!(lines[6..], ["1", "OK", "OK"]);
    assert_eq!(code, 1);
    assert_eq!(good(&folder.0, "SELECT values FROM *"), ["1", "2", "9223372036854775807", "hello"]);
}

#[test]
fn what_nobody_commits_is_not_kept() {
    let folder = Folder::new();
    good(&folder.0, "SET a 1");
    assert_eq!(run(&folder.0, "BEGIN\nSET a 2\nSET b 2\nDEL a").1, 1);
    assert_eq!(good(&folder.0, "SELECT pairs FROM *"), ["a = 1"]);
    assert_eq!(
        good(&folder.0, "BEGIN\nCOMMIT\nBEGIN\nROLLBACK\nBEGIN\nDEL nobody\nCOMMIT"),
        ["OK", "OK", "OK", "OK", "OK", "0", "OK"]
    );
    assert_eq!(good(&folder.0, "SELECT pairs FROM *"), ["a = 1"]);
}
