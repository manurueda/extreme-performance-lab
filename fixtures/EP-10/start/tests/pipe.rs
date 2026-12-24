//! How a format is tested: what it writes, what it reads, and what it refuses.

use reshape::formats::pipe::FORMAT;
use reshape::{Table, convert};

fn table(rows: &[&[&str]]) -> Table {
    let mut rows = rows.iter().map(|row| row.iter().map(|value| value.to_string()).collect());
    Table::new(rows.next().unwrap(), rows.collect()).unwrap()
}

#[test]
fn pipe() {
    let odd = table(&[&["a|b", "c"], &["one\ntwo", "\\n"], &["", "\t"]]);
    let text = "a\\|b|c\none\\ntwo|\\\\n\n|\\t\n";
    assert_eq!((FORMAT.write)(&odd).unwrap(), text);
    assert_eq!((FORMAT.read)(text).unwrap(), odd);
    assert_eq!(convert(&FORMAT, &FORMAT, "a|b\r\n1|2").unwrap(), "a|b\n1|2\n");
    for wrong in ["", "a|b\n1\n", "a\\x\n", "a|a\n"] {
        assert!((FORMAT.read)(wrong).is_err(), "{wrong:?}");
    }
}
