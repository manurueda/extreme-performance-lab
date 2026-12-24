//! What is there the next time, whatever happened before.

mod accept_common;

use accept_common::{Folder, good, run};
use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};

const ALL: &str = "SELECT pairs FROM *";

/// The CRC-32 that the README names, worked out here so that nobody checks the program with itself.
fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for byte in bytes {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn text(text: &str) -> Vec<u8> {
    [&(text.len() as u32).to_le_bytes(), text.as_bytes()].concat()
}

fn record(body: &[u8]) -> Vec<u8> {
    [&(body.len() as u32).to_le_bytes()[..], &crc32(body).to_le_bytes(), body].concat()
}

fn set(key: &str, value: &str) -> Vec<u8> {
    record(&[&[1], &text(key)[..], value.as_bytes()].concat())
}

fn delete(key: &str) -> Vec<u8> {
    record(&[&[2], key.as_bytes()].concat())
}

/// A log as 0.4.0 writes it.
fn log(generation: u64, records: &[Vec<u8>]) -> Vec<u8> {
    [&b"KVLOG001"[..], &generation.to_le_bytes(), &records.concat()].concat()
}

/// A snapshot as 0.4.0 writes it.
fn snapshot(generation: u64, keys: &[(&str, &str)]) -> Vec<u8> {
    let mut bytes = [&b"KVSNAP01"[..], &generation.to_le_bytes(), &(keys.len() as u64).to_le_bytes()].concat();
    keys.iter().for_each(|(key, value)| bytes.extend([text(key), text(value)].concat()));
    let crc = crc32(&bytes);
    [bytes, crc.to_le_bytes().to_vec()].concat()
}

/// Cuts the log everywhere from where it was before a transaction to its end. What is there afterwards has to be `before`
/// or `after`, and whatever is written then has to be there too. With a `step` it looks at one length of every so many.
fn cut_everywhere(folder: &Folder, transaction: &str, step: usize) {
    let from = std::fs::metadata(folder.file("log")).unwrap().len() as usize;
    let before = good(&folder.0, ALL);
    good(&folder.0, transaction);
    let after = good(&folder.0, ALL);
    assert_ne!(before, after);
    let whole = std::fs::read(folder.file("log")).unwrap();
    assert!(whole.len() > from, "what was committed is not in `log`");
    for end in (from..whole.len()).step_by(step).chain([whole.len()]) {
        let copy = folder.copy();
        std::fs::write(copy.file("log"), &whole[..end]).unwrap();
        let mut now = good(&copy.0, ALL);
        assert!(now == before || now == after, "with {end} bytes of {}: {now:?}", whole.len());
        assert!(end < whole.len() || now == after, "all of it was there");
        // A second time says the same, and so does a third one with more in it.
        assert_eq!(good(&copy.0, ALL), now, "with {end} bytes, the second time");
        good(&copy.0, "SET zz1 1");
        good(&copy.0, "BEGIN\nSET zz2 2\nSET zz3 3\nCOMMIT\nSET zz4 4");
        now.retain(|line| line != "(empty)");
        now.extend(["zz1 = 1", "zz2 = 2", "zz3 = 3", "zz4 = 4"].map(str::to_owned));
        assert_eq!(good(&copy.0, ALL), now, "with {end} bytes, after writing more");
    }
}

#[test]
fn all_or_nothing_wherever_it_stops() {
    let folder = Folder::new();
    good(&folder.0, "SET a 1\nSET b 1\nSET c 1");
    cut_everywhere(&folder, "BEGIN\nSET a 2\nDEL b\nSET d 2\nSAVEPOINT s\nSET e 2\nROLLBACK TO s\nINCR c 7\nCOMMIT", 1);
}

#[test]
fn all_or_nothing_in_an_empty_database() {
    let folder = Folder::new();
    good(&folder.0, "GET a");
    cut_everywhere(&folder, "BEGIN\nSET a 1\nSET b 2\nCOMMIT", 5);
}

#[test]
fn all_or_nothing_after_a_snapshot_and_other_transactions() {
    let folder = Folder::new();
    good(&folder.0, "SET a 1\nBEGIN\nSET b 1\nSET c 1\nCOMMIT\nSNAPSHOT\nBEGIN\nSET b 2\nDEL c\nCOMMIT\nSET d 1");
    cut_everywhere(&folder, "BEGIN\nDEL a\nDEL b\nCOMMIT", 5);
}

#[test]
fn damage_is_still_an_error() {
    let folder = Folder::new();
    good(&folder.0, "SET a 1\nBEGIN\nSET b 1\nSET c 1\nCOMMIT\nSET d 1\nSET e 1");
    let whole = std::fs::read(folder.file("log")).unwrap();
    // The body of the first record, whose place the README says.
    let mut damaged = whole.clone();
    damaged[24] ^= 0x40;
    std::fs::write(folder.file("log"), damaged).unwrap();
    assert_eq!(run(&folder.0, ALL).1, 2);
}

/// Starts the program, gives it commands, waits for that many answers, and kills it with no warning.
fn kill_after(folder: &Folder, commands: &str, answers: usize) -> Vec<String> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kv"))
        .arg(&folder.0)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(commands.as_bytes()).unwrap();
    stdin.flush().unwrap();
    let lines = BufReader::new(child.stdout.take().unwrap()).lines().take(answers).map(Result::unwrap).collect();
    child.kill().unwrap();
    child.wait().unwrap();
    lines
}

#[test]
fn what_was_answered_is_kept_and_what_was_open_is_not() {
    let folder = Folder::new();
    assert_eq!(kill_after(&folder, "BEGIN\nSET a 1\nSET b 1\nCOMMIT\n", 4), ["OK"; 4]);
    assert_eq!(good(&folder.0, ALL), ["a = 1", "b = 1"]);
    assert_eq!(kill_after(&folder, "BEGIN\nSET a 2\nSET c 2\n", 3), ["OK"; 3]);
    assert_eq!(good(&folder.0, ALL), ["a = 1", "b = 1"]);
}

#[test]
fn old_databases_open() {
    let folder = Folder::new();
    let mut records = vec![set("a", "1"), set("b \"x\"", "two\nlines"), set("a", "ñ"), set("c", ""), delete("c")];
    std::fs::write(folder.file("log"), log(0, &records)).unwrap();
    assert_eq!(good(&folder.0, ALL), ["a = ñ", "b \"x\" = two\\nlines"]);
    // One whose last record was cut.
    let torn = set("d", "1");
    records.push(torn[..torn.len() - 2].to_vec());
    std::fs::write(folder.file("log"), log(0, &records)).unwrap();
    assert_eq!(good(&folder.0, "SELECT keys FROM *\nBEGIN\nSET d 2\nCOMMIT"), ["a", "b \"x\"", "OK", "OK", "OK"]);
    assert_eq!(good(&folder.0, "SELECT keys FROM *"), ["a", "b \"x\"", "d"]);
}

#[test]
fn old_snapshots_open() {
    let folder = Folder::new();
    std::fs::write(folder.file("snapshot"), snapshot(3, &[("a", "1"), ("b", "2")])).unwrap();
    std::fs::write(folder.file("log"), log(3, &[set("c", "3"), delete("a")])).unwrap();
    assert_eq!(good(&folder.0, &format!("{ALL}\nBEGIN\nINCR b\nCOMMIT\nSNAPSHOT"))[..2], ["b = 2", "c = 3"]);
    assert_eq!(good(&folder.0, ALL), ["b = 3", "c = 3"]);
    // The machine stopped after the snapshot and before the new log.
    std::fs::write(folder.file("snapshot"), snapshot(4, &[("a", "9")])).unwrap();
    std::fs::write(folder.file("log"), log(3, &[set("a", "8")])).unwrap();
    assert_eq!(good(&folder.0, ALL), ["a = 9"]);
}

#[test]
fn without_transactions_the_files_are_the_same() {
    let folder = Folder::new();
    good(&folder.0, "SET a 1\nINCR a 2\nSET \"b c\" x\nDEL a\nDEL a");
    let expected = log(0, &[set("a", "1"), set("a", "3"), set("b c", "x"), delete("a")]);
    assert_eq!(std::fs::read(folder.file("log")).unwrap(), expected);
    good(&folder.0, "SNAPSHOT");
    assert_eq!(std::fs::read(folder.file("snapshot")).unwrap(), snapshot(1, &[("b c", "x")]));
    assert_eq!(std::fs::read(folder.file("log")).unwrap(), log(1, &[]));
}

#[test]
fn a_large_import() {
    let folder = Folder::new();
    good(&folder.0, "SET import:00007 old\nSET other 1");
    let mut commands = String::from("BEGIN\n");
    for number in 0..50_000 {
        commands.push_str(&format!(
            "SET import:{number:05} \"value {number} of the import on Monday, shelf {}\"\n",
            number % 97
        ));
    }
    commands.push_str("COMMIT\n");
    let lines = good(&folder.0, &commands);
    assert_eq!((lines.len(), lines.iter().all(|line| line == "OK")), (50_002, true));
    let questions = "SELECT count FROM import:*\nGET import:00007\nGET import:49999\nGET other";
    let expected =
        ["50000", "value 7 of the import on Monday, shelf 7", "value 49999 of the import on Monday, shelf 44", "1"];
    assert_eq!(good(&folder.0, questions), expected);
    good(&folder.0, "SNAPSHOT");
    assert_eq!(good(&folder.0, questions), expected);
}
