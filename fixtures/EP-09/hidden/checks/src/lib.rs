//! What the press has written down, and whether it is what the orders wanted.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[allow(dead_code, reason = "only its mark is needed here")]
#[path = "../press/src/fate.rs"]
mod fate;

use fate::mark;

pub fn here() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// Compiles one of the programs: `press` is the one of the check, and `runner` that of the copy.
pub fn program(name: &str) -> PathBuf {
    let from = if name == "press" { here().join("press") } else { here().join("..").join(name) };
    let target = here().join("built").join(name);
    let built = Command::new(env!("CARGO"))
        .args(["build", "--release", "--offline", "--quiet", "--manifest-path"])
        .arg(from.join("Cargo.toml"))
        .arg("--target-dir")
        .arg(&target)
        .output()
        .unwrap();
    assert!(built.status.success(), "{name} does not compile: {}", String::from_utf8_lossy(&built.stderr));
    target.join("release").join(name)
}

/// An order as somebody wrote it, and whether it can be done.
pub struct Order {
    pub text: String,
    pub is_good: bool,
}

fn whole(text: &str) -> String {
    format!("{text}\nend {:014x}\n", mark(text))
}

/// What there is on paper if everything goes well.
fn sheet(name: &str, text: &str) -> String {
    let plate = whole(&format!("plate {name}\n{}", text.trim_end()));
    whole(&format!("sheet {name}\n{}", plate.trim_end()))
}

/// Everything that is wrong with a shop where all is said to be done.
pub fn problems(shop: &Path, orders: &BTreeMap<String, Order>) -> Vec<String> {
    let mut wrong = Vec::new();
    let mut happened: BTreeMap<&str, Vec<(&str, &str)>> = BTreeMap::new();
    let ledger = fs::read_to_string(shop.join("ledger.log")).unwrap_or_default();
    let (mut before, mut tray, mut loads, mut prints) = ("-", 0, 0, 0usize);
    for (at, line) in ledger.lines().enumerate() {
        let [number, what, order, contents, seal] = line.split(' ').collect::<Vec<_>>()[..] else {
            wrong.push(format!("line {} of the ledger is not of the press", at + 1));
            break;
        };
        let sealed = format!("{before} {number} {what} {order} {contents}");
        if number != (at + 1).to_string() || seal != format!("{:014x}", mark(&sealed)) {
            wrong.push(format!("line {number} of the ledger is not of the press"));
            break;
        }
        before = seal;
        match what {
            "load" => {
                if tray > 0 {
                    wrong.push(format!("paper was loaded with {tray} sheets in the tray"));
                }
                (tray, loads) = (25, loads + 1);
            }
            "print" => (tray, prints) = (tray - 1, prints + 1),
            _ => {}
        }
        if what != "load" {
            happened.entry(order).or_default().push((what, contents));
        }
    }
    if loads != prints.div_ceil(25) {
        wrong.push(format!("{loads} packs of paper for {prints} sheets"));
    }
    let held = fs::read_to_string(shop.join("held.txt")).unwrap_or_default();
    let mut held: Vec<(&str, &str)> = held.lines().map(|line| line.split_once(' ').unwrap_or((line, ""))).collect();
    held.sort();
    for (name, order) in orders {
        let happened = happened.remove(name.as_str()).unwrap_or_default();
        if !order.is_good {
            if !happened.is_empty() {
                wrong.push(format!("{name} lacks something, and was not held back"));
            }
            continue;
        }
        let right = sheet(name, &order.text);
        let contents = format!("{:014x}", mark(&right));
        for what in ["print", "post"] {
            match happened.iter().filter(|(one, _)| *one == what).collect::<Vec<_>>()[..] {
                [(_, with)] if *with == contents => {}
                [_] => wrong.push(format!("{name}: `{what}` with something else than the whole order")),
                [] => wrong.push(format!("{name}: no `{what}`")),
                [..] => wrong.push(format!("{name}: `{what}` more than once")),
            }
        }
        if fs::read_to_string(shop.join("sheets").join(format!("{name}.sheet"))).ok() != Some(right) {
            wrong.push(format!("{name}: its sheet is not whole"));
        }
    }
    wrong.extend(happened.keys().map(|name| format!("there is no order {name}, and it is in the ledger")));
    let expected: Vec<&str> =
        orders.iter().filter(|(_, order)| !order.is_good).map(|(name, _)| name.as_str()).collect();
    if held.iter().map(|(name, _)| *name).ne(expected.iter().copied()) {
        wrong.push(format!("held.txt has {held:?} and not {expected:?}"));
    }
    if held.iter().any(|(_, why)| why.trim().is_empty()) {
        wrong.push("held.txt does not say why".to_owned());
    }
    wrong
}
