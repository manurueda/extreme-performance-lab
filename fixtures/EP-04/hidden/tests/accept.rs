//! One test for each requirement, with its number.

mod accept_common;

use accept_common::{Json, Server, Shed, code_of, quote, request, run};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

fn json(text: &str) -> Json {
    Json::parse(text)
}

fn ids(list: &[Json]) -> Vec<&str> {
    list.iter().map(|one| one.at("id").text()).collect()
}

/// A loan that has not been returned.
fn loan(item: &str, member: &str, from: &str, due: &str, renewed: u8) -> Json {
    json(&format!(
        r#"{{"item":"{item}","member":"{member}","from":"{from}","due":"{due}","renewed":{renewed},"returned":null,"late":null}}"#
    ))
}

/// And one that has.
fn returned(item: &str, member: &str, from: &str, due: &str, returned: &str, late: u32) -> Json {
    json(&format!(
        r#"{{"item":"{item}","member":"{member}","from":"{from}","due":"{due}","renewed":0,"returned":"{returned}","late":{late}}}"#
    ))
}

/// Checks how an item is: its state, whose it is, until when, and how many wait.
#[track_caller]
fn is(found: &Json, state: &str, whose: Option<(&str, &str)>, waiting: u32) {
    let text = |text: Option<&str>| text.map_or(Json::Null, |text| Json::Text(text.to_owned()));
    let expected = [
        ("state", text(Some(state))),
        ("member", text(whose.map(|whose| whose.0))),
        ("until", text(whose.map(|whose| whose.1))),
        ("waiting", Json::Number(waiting.into())),
    ];
    for (name, value) in expected {
        assert_eq!(*found.at(name), value, "{name} of {found:?}");
    }
}

/// How answers and errors are said.
#[test]
fn r01() {
    let shed = Shed::new();
    let added = shed.run(&["member", "add", "ana", "--name", "Ana Ruiz"]);
    assert_eq!((added.code, added.err.as_str(), added.out.lines().count()), (Some(0), "", 1), "{}", added.out);
    assert_eq!(json(&added.out), json(r#"{"id":"ana","name":"Ana Ruiz","loans":0}"#));
    shed.good("member add bo --name Bo");
    assert_eq!(shed.good("member list").len(), 2);
    let empty = shed.run(&["item", "list", "--on", "2026-03-02"]);
    assert_eq!((empty.code, empty.out.as_str(), empty.err.as_str()), (Some(0), "", ""));
    // `wrong` looks at the form of each one, and at what the program ends with.
    assert_eq!(shed.bad("member add ANA --name Ana"), "invalid");
    assert_eq!(shed.bad("member add ana --name Ana"), "exists");
    assert_eq!(shed.bad("item show drill --on 2026-03-02"), "unknown");
}

/// Command lines that make no sense.
#[test]
fn r02() {
    let shed = Shed::with_members(1);
    for command in [
        "",
        "dance",
        "item",
        "item dance",
        "member",
        "item add x",
        "item add --name X",
        "item add x --name",
        "item add x --name X --name Y",
        "item add x --name X --colour red",
        "item add x y --name X",
        "item list",
        "item list b --on 2026-03-02",
        "item list --on 2026-03-02 --state broken",
        "item show a",
        "item remove a",
        "member add x",
        "member list x",
        "member list --on 2026-03-02",
        "lend a --on 2026-03-02",
        "lend a m1",
        "lend a m1 --on 2026-03-02 --on 2026-03-03",
        "lend a m1 --on 2026-03-02 --days",
        "lend a m1 --on 2026-03-02 --days two",
        "lend a m1 m1 --on 2026-03-02",
        "return a",
        "return a m1 --on 2026-03-02",
        "renew --on 2026-03-02",
        "wait a --on 2026-03-02",
        "history",
        "history a --on 2026-03-02",
        "overdue",
        "serve",
        "serve --port 70000",
        "serve --port http",
    ] {
        assert_eq!(shed.bad(command), "invalid", "{command}");
    }
    let program = || Command::new(env!("CARGO_BIN_EXE_shed"));
    assert_eq!(code_of(&run(&mut program())).as_deref(), Some("invalid"));
    assert_eq!(code_of(&run(program().args(["member", "list"]))).as_deref(), Some("invalid"));
    // Nothing of that has done anything, and the order of the options does not matter.
    assert_eq!(ids(&shed.good("item list --on 2026-03-02")), ["a", "b"]);
    assert_eq!(shed.good("member list").len(), 1);
    shed.good("item add x --category c --name X");
    assert_eq!(shed.one("lend a m1 --days 3 --on 2026-03-02"), loan("a", "m1", "2026-03-02", "2026-03-05", 0));
}

/// Ids and names.
#[test]
fn r03() {
    let shed = Shed::new();
    let longest = "a".repeat(32);
    for id in ["a", "0", "drill-1", "-", longest.as_str()] {
        assert_eq!(shed.well(&["item", "add", id, "--name", "X"])[0].at("id").text(), id);
        shed.well(&["member", "add", id, "--name", "X"]);
    }
    for id in ["", "A", "a b", "a_b", "ñ", "a/b", "a\n", "a".repeat(33).as_str()] {
        assert_eq!(shed.wrong(&["item", "add", id, "--name", "X"]), "invalid", "{id:?}");
        assert_eq!(shed.wrong(&["member", "add", id, "--name", "X"]), "invalid", "{id:?}");
    }
    for name in ["", "a\nb", "a\tb", "\u{7}", "\u{7f}", "\u{85}", "x".repeat(201).as_str(), "ñ".repeat(201).as_str()] {
        assert_eq!(shed.wrong(&["item", "add", "bad", "--name", name]), "invalid", "{name:?}");
        assert_eq!(shed.wrong(&["item", "add", "bad", "--name", "X", "--category", name]), "invalid", "{name:?}");
        assert_eq!(shed.wrong(&["member", "add", "bad", "--name", name]), "invalid", "{name:?}");
    }
    let names = [
        "ñ".repeat(200),
        "🪚".repeat(200),
        "  \"Saw\" \\ 1/2'' {a} ".to_owned(),
        "电钻 و مثقاب".to_owned(),
        "\u{2028}".to_owned(),
    ];
    for (number, name) in names.iter().enumerate() {
        let id = format!("n{number}");
        let expected = Json::Text(name.clone());
        let added = shed.well(&["item", "add", &id, "--name", name, "--category", name]);
        assert_eq!((added[0].at("name"), added[0].at("category")), (&expected, &expected));
        let shown = shed.state(&id, "2026-03-02");
        assert_eq!((shown.at("name"), shown.at("category")), (&expected, &expected));
        assert_eq!(shed.well(&["item", "list", "--on", "2026-03-02", "--category", name]), [shown]);
        shed.well(&["member", "add", &id, "--name", name]);
        assert!(shed.good("member list").iter().any(|member| member.at("name") == &expected));
    }
}

/// Dates.
#[test]
fn r04() {
    let shed = Shed::with_members(1);
    for date in [
        "2026-02-29",
        "1900-02-29",
        "2100-02-29",
        "2026-04-31",
        "2026-13-01",
        "2026-00-01",
        "2026-01-00",
        "2026-01-32",
        "0000-01-01",
        "2026-1-01",
        "26-01-01",
        "2026/01/01",
        "20260101",
        "02026-01-01",
        "+026-01-01",
        "2026-01-01T00:00",
        "today",
        "",
        "2026-01-0１",
    ] {
        assert_eq!(shed.wrong(&["overdue", "--on", date]), "invalid", "{date}");
        assert_eq!(shed.wrong(&["lend", "a", "m1", "--on", date]), "invalid", "{date}");
    }
    for date in ["0001-01-01", "2000-02-29", "2028-02-29", "2400-02-29", "9999-12-31"] {
        shed.good(&format!("overdue --on {date}"));
    }
    for (from, days, due) in [
        ("0001-01-01", 31, "0001-02-01"),
        ("1900-02-20", 14, "1900-03-06"),
        ("2000-02-20", 14, "2000-03-05"),
        ("2026-12-25", 14, "2027-01-08"),
        ("2027-02-20", 14, "2027-03-06"),
        ("2028-02-20", 14, "2028-03-05"),
        ("2028-12-31", 60, "2029-03-01"),
        ("2099-12-31", 60, "2100-03-01"),
    ] {
        let lent = shed.one(&format!("lend a m1 --on {from} --days {days}"));
        assert_eq!(lent.at("due").text(), due, "{from} and {days} days");
        // And how many days there are between two dates.
        shed.good(&format!("return a --on {due}"));
    }
    shed.good("lend a m1 --on 2199-12-31 --days 1");
    assert_eq!(*shed.one("return a --on 2201-01-01").at("late"), Json::Number(365.0));
}

/// Adding items.
#[test]
fn r05() {
    let shed = Shed::new();
    let plain = r#"{"id":"saw","name":"Saw","category":null,"state":"free","member":null,"until":null,"waiting":0}"#;
    assert_eq!(shed.one("item add saw --name Saw"), json(plain));
    let drill = r#"{"id":"drill-1","name":"Big drill","category":"power","state":"free","member":null,"until":null,"waiting":0}"#;
    assert_eq!(shed.well(&["item", "add", "drill-1", "--name", "Big drill", "--category", "power"]), [json(drill)]);
    assert_eq!(shed.bad("item add saw --name Other"), "exists");
    assert_eq!(shed.state("saw", "2026-03-02"), json(plain));
}

/// Listing and showing items.
#[test]
fn r06() {
    let shed = Shed::with_members(2);
    for (id, category) in [("z", "power"), ("c", "hand"), ("a-1", "power"), ("0", "power")] {
        shed.good(&format!("item add {id} --name N --category {category}"));
    }
    shed.good("lend c m1 --on 2026-03-02");
    shed.good("lend z m1 --on 2026-03-02");
    shed.good("wait z m2 --on 2026-03-03");
    shed.good("return z --on 2026-03-04");
    let list = |options: &str| {
        let items = shed.good(&format!("item list --on 2026-03-04 {options}"));
        ids(&items).into_iter().map(str::to_owned).collect::<Vec<_>>()
    };
    assert_eq!(list(""), ["0", "a", "a-1", "b", "c", "z"]);
    assert_eq!(list("--category power"), ["0", "a-1", "z"]);
    assert_eq!(list("--category Power"), [""; 0]);
    assert_eq!(list("--state free"), ["0", "a", "a-1", "b"]);
    assert_eq!(list("--state lent"), ["c"]);
    assert_eq!(list("--state held"), ["z"]);
    assert_eq!(list("--state free --category power"), ["0", "a-1"]);
    let all = shed.good("item list --on 2026-03-04");
    assert_eq!(all[5], shed.state("z", "2026-03-04"));
    is(&all[4], "lent", Some(("m1", "2026-03-16")), 0);
    is(&all[5], "held", Some(("m2", "2026-03-07")), 1);
    assert_eq!(shed.bad("item show nobody --on 2026-03-04"), "unknown");
}

/// Members.
#[test]
fn r07() {
    let shed = Shed::with_members(0);
    assert!(shed.good("member list").is_empty());
    for id in ["bo", "ana", "0-9"] {
        assert_eq!(
            shed.one(&format!("member add {id} --name N")),
            json(&format!(r#"{{"id":"{id}","name":"N","loans":0}}"#))
        );
    }
    assert_eq!(shed.bad("member add bo --name Other"), "exists");
    let loans = |expected: [f64; 3]| {
        let members = shed.good("member list");
        assert_eq!(ids(&members), ["0-9", "ana", "bo"]);
        members.iter().zip(expected).for_each(|(member, loans)| assert_eq!(*member.at("loans"), Json::Number(loans)));
    };
    shed.good("lend a ana --on 2026-03-02");
    shed.good("lend b ana --on 2026-03-02");
    loans([0.0, 2.0, 0.0]);
    shed.good("return a --on 2026-03-03");
    shed.good("lend a bo --on 2026-03-03");
    loans([0.0, 1.0, 1.0]);
}

/// Removing items.
#[test]
fn r08() {
    let shed = Shed::with_members(2);
    shed.good("lend a m1 --on 2026-03-02");
    assert_eq!(shed.bad("item remove a --on 2026-03-03"), "conflict");
    shed.good("wait a m2 --on 2026-03-03");
    shed.good("return a --on 2026-03-04");
    assert_eq!(shed.bad("item remove a --on 2026-03-07"), "conflict");
    // On the 8 nobody is waiting any more.
    assert!(shed.good("item remove a --on 2026-03-08").is_empty());
    assert_eq!(shed.bad("item show a --on 2026-03-08"), "unknown");
    assert_eq!(shed.bad("item remove a --on 2026-03-08"), "unknown");
    assert_eq!(shed.bad("lend a m1 --on 2026-03-08"), "unknown");
    assert_eq!(ids(&shed.good("item list --on 2026-03-08")), ["b"]);
    let first = returned("a", "m1", "2026-03-02", "2026-03-16", "2026-03-04", 0);
    assert_eq!(shed.good("history a"), [first]);
    is(&shed.one("item add a --name Another"), "free", None, 0);
    shed.good("lend a m2 --on 2026-03-09");
    assert_eq!(shed.good("history a").last(), Some(&loan("a", "m2", "2026-03-09", "2026-03-23", 0)));
}

/// Lending.
#[test]
fn r09() {
    let shed = Shed::with_members(2);
    assert_eq!(shed.one("lend a m1 --on 2026-03-02"), loan("a", "m1", "2026-03-02", "2026-03-16", 0));
    is(&shed.state("a", "2026-03-02"), "lent", Some(("m1", "2026-03-16")), 0);
    // It is lent until somebody brings it back, however late that is.
    is(&shed.state("a", "2026-06-01"), "lent", Some(("m1", "2026-03-16")), 0);
    assert_eq!(shed.bad("lend a m2 --on 2026-03-03"), "conflict");
    assert_eq!(shed.bad("lend a m1 --on 2026-03-03"), "conflict");
    for days in ["0", "61", "-1", "1.5", "1000000000000"] {
        assert_eq!(shed.bad(&format!("lend b m2 --on 2026-03-02 --days {days}")), "invalid", "{days}");
    }
    assert_eq!(shed.bad("lend nothing m2 --on 2026-03-02"), "unknown");
    assert_eq!(shed.bad("lend b nobody --on 2026-03-02"), "unknown");
    assert_eq!(shed.one("lend b m2 --on 2026-03-02 --days 60"), loan("b", "m2", "2026-03-02", "2026-05-01", 0));
}

/// Three at once.
#[test]
fn r10() {
    let shed = Shed::with_members(2);
    shed.good("item add c --name C");
    shed.good("item add d --name D");
    for item in ["a", "b", "c"] {
        shed.good(&format!("lend {item} m1 --on 2026-03-02"));
    }
    assert_eq!(shed.bad("lend d m1 --on 2026-03-02"), "limit");
    shed.good("return b --on 2026-03-03");
    shed.good("lend d m1 --on 2026-03-03");
    assert_eq!(shed.bad("lend b m1 --on 2026-03-03"), "limit");
    shed.good("lend b m2 --on 2026-03-03");
}

/// Nothing else while something is late.
#[test]
fn r11() {
    let shed = Shed::with_members(2);
    shed.good("item add c --name C");
    shed.good("lend a m1 --on 2026-03-02 --days 5");
    // On its last day it is not late.
    shed.good("lend b m1 --on 2026-03-07");
    assert_eq!(shed.bad("lend c m1 --on 2026-03-08"), "overdue");
    shed.good("lend c m2 --on 2026-03-08");
    shed.good("return c --on 2026-03-08");
    // What was late and is back does not count.
    shed.good("return a --on 2026-03-08");
    shed.good("lend c m1 --on 2026-03-08");
}

/// Returning.
#[test]
fn r12() {
    let shed = Shed::with_members(2);
    assert_eq!(shed.bad("return a --on 2026-03-02"), "conflict");
    assert_eq!(shed.bad("return nothing --on 2026-03-02"), "unknown");
    for (on, late) in [("2026-03-02", 0), ("2026-03-07", 0), ("2026-03-08", 1), ("2026-04-07", 31)] {
        let shed = Shed::with_members(1);
        shed.good("lend a m1 --on 2026-03-02 --days 5");
        assert_eq!(shed.one(&format!("return a --on {on}")), returned("a", "m1", "2026-03-02", "2026-03-07", on, late));
        is(&shed.state("a", on), "free", None, 0);
        assert_eq!(shed.bad(&format!("return a --on {on}")), "conflict");
        shed.good(&format!("lend a m1 --on {on}"));
    }
}

/// Renewing.
#[test]
fn r13() {
    let shed = Shed::with_members(2);
    assert_eq!(shed.bad("renew a --on 2026-03-02"), "conflict");
    shed.good("lend a m1 --on 2026-03-02 --days 5");
    assert_eq!(shed.one("renew a --on 2026-03-07"), loan("a", "m1", "2026-03-02", "2026-03-12", 1));
    // As many days after that date, not after the day when it was due.
    assert_eq!(shed.one("renew a --on 2026-03-08"), loan("a", "m1", "2026-03-02", "2026-03-13", 2));
    assert_eq!(shed.bad("renew a --on 2026-03-09"), "limit");
    is(&shed.state("a", "2026-03-09"), "lent", Some(("m1", "2026-03-13")), 0);
    shed.good("lend b m2 --on 2026-03-02 --days 5");
    assert_eq!(shed.bad("renew b --on 2026-03-08"), "overdue");
    // Another loan of the same item begins to count again.
    shed.good("return a --on 2026-03-09");
    shed.good("lend a m1 --on 2026-03-09 --days 2");
    assert_eq!(shed.one("renew a --on 2026-03-10"), loan("a", "m1", "2026-03-09", "2026-03-12", 1));
    shed.good("wait a m2 --on 2026-03-10");
    assert_eq!(shed.bad("renew a --on 2026-03-10"), "conflict");
}

/// Waiting.
#[test]
fn r14() {
    let shed = Shed::with_members(4);
    assert_eq!(shed.bad("wait a m1 --on 2026-03-02"), "conflict");
    shed.good("lend a m1 --on 2026-03-02");
    assert_eq!(shed.bad("wait a m1 --on 2026-03-02"), "conflict");
    assert_eq!(shed.one("wait a m2 --on 2026-03-02"), json(r#"{"item":"a","member":"m2","position":1}"#));
    assert_eq!(shed.one("wait a m3 --on 2026-03-02"), json(r#"{"item":"a","member":"m3","position":2}"#));
    assert_eq!(shed.bad("wait a m2 --on 2026-03-03"), "exists");
    assert_eq!(shed.bad("wait a nobody --on 2026-03-03"), "unknown");
    assert_eq!(shed.bad("wait nothing m2 --on 2026-03-03"), "unknown");
    is(&shed.state("a", "2026-03-03"), "lent", Some(("m1", "2026-03-16")), 2);
    shed.good("return a --on 2026-03-04");
    // While it is held one can wait too, also who had it, and not who it is held for.
    assert_eq!(shed.bad("wait a m2 --on 2026-03-04"), "exists");
    assert_eq!(shed.one("wait a m1 --on 2026-03-04"), json(r#"{"item":"a","member":"m1","position":3}"#));
}

/// Held for the first one.
#[test]
fn r15() {
    let shed = Shed::with_members(4);
    shed.good("lend a m1 --on 2026-03-02");
    shed.good("wait a m2 --on 2026-03-02");
    shed.good("wait a m3 --on 2026-03-02");
    shed.good("return a --on 2026-03-10");
    for on in ["2026-03-10", "2026-03-13"] {
        is(&shed.state("a", on), "held", Some(("m2", "2026-03-13")), 2);
        assert_eq!(shed.bad(&format!("lend a m3 --on {on}")), "conflict");
        assert_eq!(shed.bad(&format!("lend a m4 --on {on}")), "conflict");
    }
    assert_eq!(shed.one("lend a m2 --on 2026-03-13"), loan("a", "m2", "2026-03-13", "2026-03-27", 0));
    is(&shed.state("a", "2026-03-13"), "lent", Some(("m2", "2026-03-27")), 1);
    shed.good("return a --on 2026-03-20");
    is(&shed.state("a", "2026-03-20"), "held", Some(("m3", "2026-03-23")), 1);
    shed.good("lend a m3 --on 2026-03-20");
    shed.good("return a --on 2026-03-21");
    is(&shed.state("a", "2026-03-21"), "free", None, 0);
}

/// Who does not come loses the place.
#[test]
fn r16() {
    let shed = Shed::with_members(4);
    shed.good("lend a m1 --on 2026-03-02");
    for member in ["m2", "m3", "m4"] {
        shed.good(&format!("wait a {member} --on 2026-03-02"));
    }
    shed.good("return a --on 2026-03-10");
    // Looking does not change anything, so the order of the questions does not matter.
    is(&shed.state("a", "2026-03-22"), "free", None, 0);
    is(&shed.state("a", "2026-03-21"), "held", Some(("m4", "2026-03-21")), 1);
    is(&shed.state("a", "2026-03-18"), "held", Some(("m4", "2026-03-21")), 1);
    is(&shed.state("a", "2026-03-17"), "held", Some(("m3", "2026-03-17")), 2);
    is(&shed.state("a", "2026-03-14"), "held", Some(("m3", "2026-03-17")), 2);
    is(&shed.state("a", "2026-03-13"), "held", Some(("m2", "2026-03-13")), 3);
    assert_eq!(ids(&shed.good("item list --on 2026-03-22 --state free")), ["a", "b"]);
    assert_eq!(shed.bad("lend a m2 --on 2026-03-14"), "conflict");
    // The one who lost the place can wait again, at the end.
    assert_eq!(shed.one("wait a m2 --on 2026-03-14"), json(r#"{"item":"a","member":"m2","position":3}"#));
    is(&shed.state("a", "2026-03-22"), "held", Some(("m2", "2026-03-25")), 1);
    shed.good("lend a m4 --on 2026-03-19");
    is(&shed.state("a", "2026-03-19"), "lent", Some(("m4", "2026-04-02")), 1);
    shed.good("return a --on 2026-03-30");
    // When nobody is left it is for anybody, and nobody can wait for it.
    assert_eq!(shed.bad("wait a m1 --on 2026-04-03"), "conflict");
    shed.good("lend a m1 --on 2026-04-03");
    is(&shed.state("a", "2026-04-03"), "lent", Some(("m1", "2026-04-17")), 0);
}

/// What happened with an item.
#[test]
fn r17() {
    let shed = Shed::with_members(2);
    assert!(shed.good("history a").is_empty());
    assert_eq!(shed.bad("history nothing"), "unknown");
    shed.good("lend a m2 --on 2026-03-02 --days 3");
    shed.good("lend b m1 --on 2026-03-02");
    shed.good("return a --on 2026-03-07");
    shed.good("lend a m1 --on 2026-03-07 --days 1");
    shed.good("return a --on 2026-03-07");
    shed.good("lend a m2 --on 2026-03-07 --days 2");
    shed.good("renew a --on 2026-03-08");
    let expected = [
        returned("a", "m2", "2026-03-02", "2026-03-05", "2026-03-07", 2),
        returned("a", "m1", "2026-03-07", "2026-03-08", "2026-03-07", 0),
        loan("a", "m2", "2026-03-07", "2026-03-10", 1),
    ];
    assert_eq!(shed.good("history a"), expected);
}

/// What is late.
#[test]
fn r18() {
    let shed = Shed::with_members(2);
    for (item, member, on, days) in [
        ("a", "m1", "2026-03-02", 5),
        ("b", "m2", "2026-02-20", 5),
        ("d", "m2", "2026-02-21", 14),
        ("c", "m1", "2026-03-06", 1),
    ] {
        if item > "b" {
            shed.good(&format!("item add {item} --name N"));
        }
        shed.good(&format!("lend {item} {member} --on {on} --days {days}"));
    }
    let late = |on: &str| {
        let line = |one: &Json| {
            format!(
                "{} {} {} {:?}",
                one.at("item").text(),
                one.at("member").text(),
                one.at("due").text(),
                one.at("late")
            )
        };
        shed.good(&format!("overdue --on {on}")).iter().map(line).collect::<Vec<_>>()
    };
    assert_eq!(late("2026-02-25"), [""; 0]);
    let first = "b m2 2026-02-25";
    assert_eq!(late("2026-03-07"), [format!("{first} Number(10.0)")]);
    let all = [
        format!("{first} Number(11.0)"),
        "a m1 2026-03-07 Number(1.0)".to_owned(),
        "c m1 2026-03-07 Number(1.0)".to_owned(),
        "d m2 2026-03-07 Number(1.0)".to_owned(),
    ];
    assert_eq!(late("2026-03-08"), all);
    let Json::Object(fields) = &shed.good("overdue --on 2026-03-08")[0] else { panic!("no object") };
    assert_eq!(fields.len(), 4);
    shed.good("return b --on 2026-03-08");
    assert_eq!(late("2026-03-08"), all[1..]);
}

/// Days go forward.
#[test]
fn r19() {
    let shed = Shed::with_members(3);
    shed.good("lend a m1 --on 2026-03-10");
    for command in ["return a", "renew a", "wait a m2"] {
        assert_eq!(shed.bad(&format!("{command} --on 2026-03-09")), "invalid", "{command}");
    }
    shed.good("wait a m2 --on 2026-03-12");
    assert_eq!(shed.bad("return a --on 2026-03-11"), "invalid");
    shed.good("return a --on 2026-03-12");
    assert_eq!(shed.bad("lend a m2 --on 2026-03-11"), "invalid");
    assert_eq!(shed.bad("wait a m3 --on 2026-03-11"), "invalid");
    shed.good("lend a m2 --on 2026-03-12");
    shed.good("renew a --on 2026-03-14");
    assert_eq!(shed.bad("return a --on 2026-03-13"), "invalid");
    shed.good("return a --on 2026-03-14");
    assert_eq!(shed.bad("item remove a --on 2026-03-13"), "invalid");
    // What did not go well is not something that was done, and each item has its own days.
    assert_eq!(shed.bad("return a --on 2026-05-01"), "conflict");
    shed.good("lend a m3 --on 2026-03-14");
    shed.good("lend b m3 --on 2026-03-01");
}

/// Everything that was answered is there.
#[test]
fn r20() {
    let shed = Shed::new();
    assert!(!shed.data().exists());
    for number in 0..10 {
        // Another server each time, killed as soon as it has answered.
        let server = Server::start(&shed.data(), 0);
        let answer = server.post("/items", &format!(r#"{{"id":"i{number}","name":"N"}}"#));
        drop(server);
        assert_eq!(answer.status, 201, "{}", answer.body);
        assert_eq!(shed.good("item list --on 2026-03-02").len(), number + 1);
    }
    // And one that has more to do when it is killed.
    let server = Server::start(&shed.data(), 0);
    let mut client = server.connect();
    let mut many = String::new();
    for number in 0..200 {
        many.push_str(&request("POST", "/members", &format!(r#"{{"id":"m{number}","name":"N"}}"#), ""));
    }
    client.send(many.as_bytes());
    let answered = (0..20).filter(|_| client.answer().status == 201).count();
    drop(server);
    assert_eq!(answered, 20);
    let members = shed.good("member list");
    let ids = ids(&members);
    assert!((0..answered).all(|number| ids.contains(&format!("m{number}").as_str())), "{ids:?}");
    shed.good("item add last --name Last");
}

/// All the files under a folder.
fn files(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            found.extend(files(&entry.path()));
        } else {
            found.push(entry.path());
        }
    }
    found
}

/// Damage is said, and not made worse.
#[test]
fn r21() {
    let shed = Shed::with_members(3);
    shed.good("lend a m1 --on 2026-03-02");
    shed.good("wait a m2 --on 2026-03-02");
    shed.good("lend b m1 --on 2026-03-02");
    shed.good("return b --on 2026-03-03");
    let whole: Vec<_> =
        files(&shed.data()).into_iter().map(|path| (path.clone(), std::fs::read(path).unwrap())).collect();
    type Damage = fn(&[u8]) -> Vec<u8>;
    let damages: [(&str, Damage); 4] = [
        ("cut at a third", |bytes| bytes[..bytes.len() / 3].to_vec()),
        ("cut at the middle", |bytes| bytes[..bytes.len() / 2].to_vec()),
        ("cut at two thirds", |bytes| bytes[..bytes.len() * 2 / 3].to_vec()),
        ("something else", |_| b"\x00\xff this is not what was here\n".to_vec()),
    ];
    for (what, damage) in damages {
        for (path, bytes) in &whole {
            std::fs::write(path, damage(bytes)).unwrap();
        }
        for command in [
            "item list --on 2026-03-04",
            "member add new --name N",
            "lend b m2 --on 2026-03-04",
            "item show a --on 2026-03-04",
        ] {
            assert_eq!(shed.bad(command), "damaged", "{command}, {what}");
        }
        for (path, bytes) in &whole {
            assert_eq!(std::fs::read(path).unwrap(), damage(bytes), "{} has changed, {what}", path.display());
        }
    }
    for (path, bytes) in &whole {
        std::fs::write(path, bytes).unwrap();
    }
    is(&shed.state("a", "2026-03-04"), "lent", Some(("m1", "2026-03-16")), 1);
    assert_eq!(shed.good("member list").len(), 3);
}

/// Many at once.
#[test]
fn r22() {
    let shed = Shed::with_members(20);
    let lent = std::thread::scope(|scope| {
        let threads: Vec<_> = (1..=20)
            .map(|number| {
                let shed = &shed;
                scope.spawn(move || {
                    shed.good(&format!("member add n{number} --name N"));
                    let on = "2026-03-02";
                    let ended = shed.run(&["lend", "a", &format!("m{number}"), "--on", on]);
                    let lent = code_of(&ended);
                    shed.good(&format!("item add i{number} --name I"));
                    lent
                })
            })
            .collect();
        threads.into_iter().map(|thread| thread.join().unwrap()).collect::<Vec<_>>()
    });
    assert_eq!(lent.iter().filter(|code| code.is_none()).count(), 1, "{lent:?}");
    assert_eq!(lent.iter().filter(|code| code.as_deref() == Some("conflict")).count(), 19, "{lent:?}");
    assert_eq!(shed.good("member list").len(), 40);
    assert_eq!(shed.good("item list --on 2026-03-02").len(), 22);
    assert_eq!(shed.good("history a").len(), 1);
}

/// Where the server listens.
#[test]
fn r23() {
    let shed = Shed::new();
    // `start` looks at the line that it prints.
    let mut server = Server::start(&shed.data(), 0);
    assert_ne!(server.address.port(), 0);
    assert_eq!(server.get("/members"), json("[]"));
    // Whoever listens everywhere is on these too.
    for other in ["127.0.0.2", "[::1]"] {
        let address = format!("{other}:{}", server.address.port()).parse().unwrap();
        assert!(TcpStream::connect_timeout(&address, Duration::from_secs(1)).is_err(), "it listens on {other}");
    }
    assert!(server.is_running());
    let port = server.address.port();
    drop(server);
    // The same one again, now by its number.
    assert_eq!(Server::start(&shed.data(), port).address.port(), port);
}

/// Each address.
#[test]
fn r24() {
    let shed = Shed::new();
    let server = Server::start(&shed.data(), 0);
    let created = |address: &str, body: &str, expected: &str| {
        let answer = server.post(address, body);
        assert_eq!((answer.status, answer.json()), (201, json(expected)), "{address} {body}");
    };
    let done = |address: &str, body: &str, expected: Json| {
        let answer = server.post(address, body);
        assert_eq!((answer.status, answer.json()), (200, expected), "{address} {body}");
    };
    let item = |id: &str, rest: &str| format!(r#"{{"id":"{id}","name":"N",{rest}}}"#);
    let free = r#""state":"free","member":null,"until":null,"waiting":0"#;
    created("/items", r#"{"id":"a","name":"N"}"#, &item("a", &format!(r#""category":null,{free}"#)));
    created(
        "/items",
        r#"{"id":"b","name":"N","category":"hand"}"#,
        &item("b", &format!(r#""category":"hand",{free}"#)),
    );
    created("/members", r#"{"id":"m1","name":"Ana"}"#, r#"{"id":"m1","name":"Ana","loans":0}"#);
    server.post("/members", r#"{"id":"m2","name":"Bo"}"#);
    let lent = |from: &str, due: &str| {
        format!(r#"{{"item":"a","member":"m1","from":"{from}","due":"{due}","renewed":0,"returned":null,"late":null}}"#)
    };
    created("/items/a/lend", r#"{"member":"m1","on":"2026-03-02"}"#, &lent("2026-03-02", "2026-03-16"));
    done("/items/a/return", r#"{"on":"2026-03-03"}"#, returned("a", "m1", "2026-03-02", "2026-03-16", "2026-03-03", 0));
    created("/items/a/lend", r#"{"member":"m1","on":"2026-03-03","days":2}"#, &lent("2026-03-03", "2026-03-05"));
    done("/items/a/renew", r#"{"on":"2026-03-04"}"#, loan("a", "m1", "2026-03-03", "2026-03-06", 1));
    created("/items/a/wait", r#"{"member":"m2","on":"2026-03-04"}"#, r#"{"item":"a","member":"m2","position":1}"#);

    let shown = item("a", r#""category":null,"state":"lent","member":"m1","until":"2026-03-06","waiting":1"#);
    assert_eq!(server.get("/items/a?on=2026-03-08"), json(&shown));
    let list = |query: &str| ids(server.get(&format!("/items?on=2026-03-08{query}")).list()).join(" ");
    assert_eq!(list(""), "a b");
    assert_eq!(list("&state=lent"), "a");
    assert_eq!(list("&category=hand&state=free"), "b");
    assert_eq!(list("&category=nothing"), "");
    assert_eq!(server.get("/members").list().len(), 2);
    assert_eq!(server.get("/items/a/history").list().len(), 2);
    assert_eq!(
        server.get("/overdue?on=2026-03-08"),
        json(r#"[{"item":"a","member":"m1","due":"2026-03-06","late":2}]"#)
    );
    let gone = server.ask("DELETE", "/items/b?on=2026-03-08", "");
    assert_eq!((gone.status, gone.body.as_str()), (204, ""));
    assert_eq!(list(""), "a");
}

/// What goes wrong, with its status.
#[test]
fn r25() {
    let shed = Shed::with_members(4);
    let server = Server::start(&shed.data(), 0);
    let wrong = |method: &str, address: &str, body: &str, status: u16, code: &str| {
        assert_eq!(server.refuses(method, address, body), (status, code.to_owned()), "{method} {address} {body}");
    };
    server.post("/items/a/lend", r#"{"member":"m1","on":"2026-03-02","days":1}"#);
    wrong("POST", "/items", r#"{"id":"A","name":"N"}"#, 400, "invalid");
    wrong("POST", "/items", r#"{"id":"a","name":"N"}"#, 409, "exists");
    wrong("POST", "/items/a/lend", r#"{"member":"m2","on":"2026-03-02"}"#, 409, "conflict");
    wrong("POST", "/items/b/lend", r#"{"member":"m1","on":"2026-03-04"}"#, 409, "overdue");
    wrong("POST", "/items/b/lend", r#"{"member":"m1","on":"2026-03-02","days":61}"#, 400, "invalid");
    wrong("POST", "/items/a/return", r#"{"on":"2026-03-01"}"#, 400, "invalid");
    wrong("GET", "/items/nothing?on=2026-03-02", "", 404, "unknown");
    wrong("GET", "/items/nothing/history", "", 404, "unknown");
    wrong("DELETE", "/items/a?on=2026-03-02", "", 409, "conflict");
    for address in ["/", "/nothing", "/items/a/dance", "/items/a/history/b", "/members/m1/dance"] {
        wrong("GET", address, "", 404, "unknown");
    }
    for (method, address, allowed) in [
        ("DELETE", "/items", &["GET", "POST"][..]),
        ("PUT", "/items/a", &["DELETE", "GET"]),
        ("GET", "/items/a/lend", &["POST"]),
        ("POST", "/overdue", &["GET"]),
        ("DELETE", "/members", &["GET", "POST"]),
    ] {
        let answer = server.ask(method, address, "");
        assert_eq!(answer.status, 405, "{method} {address}");
        answer.json();
        let mut allow: Vec<_> = answer.headers["allow"].split(',').map(str::trim).collect();
        // Whoever has these two everywhere says so, and that is fine.
        allow.retain(|method| !["HEAD", "OPTIONS"].contains(method));
        allow.sort_unstable();
        assert_eq!(allow, allowed, "{method} {address}");
    }
    for (path, bytes) in files(&shed.data()).into_iter().map(|path| (path.clone(), std::fs::read(path).unwrap())) {
        std::fs::write(path, &bytes[..bytes.len() / 2]).unwrap();
    }
    drop(server);
    let server = Server::start(&shed.data(), 0);
    assert_eq!(server.refuses("GET", "/members", ""), (500, "damaged".to_owned()));
}

/// Bodies and parameters.
#[test]
fn r26() {
    let shed = Shed::with_members(1);
    let server = Server::start(&shed.data(), 0);
    let invalid = (400, "invalid".to_owned());
    for body in [
        "",
        "{",
        "[]",
        "null",
        "\"id\"",
        r#"{"id":"x"}"#,
        r#"{"name":"N"}"#,
        r#"{"id":"x","name":null}"#,
        r#"{"id":1,"name":"N"}"#,
        r#"{"id":"x","name":["N"]}"#,
        r#"{"id":"x","name":"N","colour":"red"}"#,
        r#"{"id":"x","name":"N","category":false}"#,
        r#"{"id":"x","name":"N"} {}"#,
        r#"{"id":"x","name":"N",}"#,
        r#"{'id':'x','name':'N'}"#,
        r#"{"id":"x","name":"\ud83e"}"#,
        r#"{"id":"x","name":"\x41"}"#,
        r#"{"id":"x","name":"a\nb"}"#,
        "{\"id\":\"x\",\"name\":\"a\nb\"}",
    ] {
        assert_eq!(server.refuses("POST", "/items", body), invalid, "{body}");
    }
    for body in [
        r#"{"member":"m1","on":"2026-03-02","days":"3"}"#,
        r#"{"member":"m1","on":"2026-03-02","days":1.5}"#,
        r#"{"member":"m1","on":20260302}"#,
    ] {
        assert_eq!(server.refuses("POST", "/items/a/lend", body), invalid, "{body}");
    }
    for address in [
        "/items",
        "/items?on=",
        "/items?on=2026-02-30",
        "/items?on=2026-03-02&on=2026-03-02",
        "/items?on=2026-03-02&colour=red",
        "/items?on=2026-03-02&state=broken",
        "/items/a",
        "/overdue",
        "/items?on=2026-03-02&category=%ff",
    ] {
        assert_eq!(server.refuses("GET", address, ""), invalid, "{address}");
    }

    let body =
        " {\"id\" : \"saw\",\r\n\t\"name\":\"\\u00f1\\ud83e\\ude9a\\/\\\"\\\\ñ🪚\", \"category\":\"\\u00f1 + 1&\"} ";
    let answer = server.post("/items", body);
    assert_eq!(answer.status, 201, "{}", answer.body);
    assert_eq!(answer.json().at("name").text(), "ñ🪚/\"\\ñ🪚");
    let nothing = server.post("/items", r#"{"id":"z","name":"N","category":null}"#);
    assert_eq!((nothing.status, nothing.json().at("category")), (201, &Json::Null));
    for category in ["%C3%B1+%2B+1%26", "%c3%b1%20%2B%201%26"] {
        let found = server.get(&format!("/items?category={category}&on=2026%2D03-02"));
        assert_eq!(ids(found.list()), ["saw"], "{category}");
    }
    assert_eq!(server.get("/items/%73aw?on=2026-03-02").at("id").text(), "saw");
    let lent = server.post("/items/a/lend", r#"{"days":null,"on":"2026-03-02","member":"m1"}"#);
    assert_eq!((lent.status, lent.json().at("due").text()), (201, "2026-03-16"));
}

/// Connections.
#[test]
fn r27() {
    let shed = Shed::new();
    let server = Server::start(&shed.data(), 0);
    let mut client = server.connect();
    for number in 0..5 {
        client.send(request("POST", "/members", &format!(r#"{{"id":"m{number}","name":"N"}}"#), "").as_bytes());
        assert_eq!(client.answer().status, 201);
        client.send(request("GET", "/nothing", "", "").as_bytes());
        assert_eq!(client.answer().status, 404, "an error does not end the connection");
    }
    // Three that arrive together, the last one with a header in other letters.
    let three = request("POST", "/items", r#"{"id":"a","name":"ñ"}"#, "")
        + &request("GET", "/items/a?on=2026-03-02", "", "")
        + "POST /members HTTP/1.1\r\nhost: localhost\r\nCONTENT-LENGTH:24\r\n\r\n{\"id\":\"last\",\"name\":\"N\"}";
    client.send(three.as_bytes());
    assert_eq!(client.answer().status, 201);
    assert_eq!(client.answer().json().at("name").text(), "ñ");
    let last = client.answer();
    assert_eq!((last.status, last.json().at("id").text()), (201, "last"));
    // Byte by byte, also in the middle of a letter.
    for byte in request("POST", "/items", r#"{"id":"b","name":"ñ"}"#, "").as_bytes() {
        client.send(&[*byte]);
        std::thread::sleep(Duration::from_micros(200));
    }
    assert_eq!(client.answer().json().at("name").text(), "ñ");
    client.send(request("GET", "/members", "", "connection: Close\r\n").as_bytes());
    assert_eq!(client.answer().json().list().len(), 6);
    assert!(client.is_closed());
}

/// Whoever sends too much, or nonsense, or nothing.
#[test]
fn r28() {
    let shed = Shed::new();
    let mut server = Server::start(&shed.data(), 0);
    // Exactly as much as there can be, and a byte more.
    let body = |size: usize| {
        let body = format!(r#"{{"id":"i{size}","name":"N"}}"#);
        format!("{}{body}", " ".repeat(size - body.len()))
    };
    assert_eq!(server.post("/items", &body(65_536)).status, 201);
    let mut client = server.connect();
    client.send(b"POST /items HTTP/1.1\r\nHost: localhost\r\nContent-Length: 65537\r\n\r\n");
    assert_eq!(client.answer().status, 413);
    let mut client = server.connect();
    client.send(b"POST /items HTTP/1.1\r\nHost: localhost\r\nContent-Length: 99999999999999999999999999\r\n\r\n");
    assert!([400, 413].contains(&client.answer().status));

    // They begin and do not go on, and nobody else has to wait for them.
    let mut silent = Vec::new();
    for number in 0..40 {
        let mut client = server.connect();
        client.send(
            [
                &b""[..],
                b"GET /mem",
                b"GET /members HTTP/1.1\r\nHost:",
                b"POST /items HTTP/1.1\r\nContent-Length: 50\r\n\r\n{",
            ][number % 4],
        );
        silent.push(client);
    }
    let deep = "[".repeat(60_000);
    let deeper = format!("{{\"id\":{}", "{\"a\":".repeat(12_000));
    for body in [deep.as_str(), &deeper, &quote(&"x".repeat(60_000)), "\u{0}\u{1}"] {
        assert_eq!(server.refuses("POST", "/items", body), (400, "invalid".to_owned()));
    }
    let nonsense: [&[u8]; 8] = [
        b"\r\n\r\n\r\n",
        b"hello\r\n\r\n",
        b"\x16\x03\x01\x02\x00\x01\x00\x01\xfc\x03\x03\r\n\r\n",
        b"GET\r\n\r\n",
        b"GET /items/%zz%f HTTP/1.1\r\n\r\n",
        b"GET /items?on=%E2%28%A1 HTTP/1.1\r\n\r\n",
        b"POST /items HTTP/1.1\r\nContent-Length: -5\r\n\r\n",
        b"POST /items HTTP/1.1\r\nContent-Length: 9\r\n\r\n\xff\xfe\xfd\xfc\xfb\xfa\xf9\xf8\xf7",
    ];
    for bytes in nonsense {
        let mut client = server.connect();
        client.send(bytes);
        // Whatever it answers, if it does. The client goes away without listening.
        drop(client);
        assert_eq!(server.get("/members"), json("[]"), "after {bytes:?}");
    }
    assert!(server.is_running());
    // One of the silent ones goes on at last.
    silent[1].send(b"bers HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert_eq!(silent[1].answer().json(), json("[]"));
}

/// The command line and the server together.
#[test]
fn r29() {
    let shed = Shed::new();
    let server = Server::start(&shed.data(), 0);
    for number in 0..10 {
        shed.good(&format!("member add c{number} --name N"));
        assert_eq!(server.get("/members").list().len(), 2 * number + 1);
        assert_eq!(server.post("/members", &format!(r#"{{"id":"s{number}","name":"N"}}"#)).status, 201);
        assert_eq!(shed.good("member list").len(), 2 * number + 2);
    }
    assert_eq!(server.post("/items", r#"{"id":"a","name":"A"}"#).status, 201);
    // All of them want the same item, half through each door.
    let lent = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..20)
            .map(|number| {
                let (shed, server) = (&shed, &server);
                scope.spawn(move || {
                    if number % 2 == 0 {
                        let member = format!("c{}", number / 2);
                        shed.run(&["lend", "a", &member, "--on", "2026-03-02"]).code == Some(0)
                    } else {
                        let body = format!(r#"{{"member":"s{}","on":"2026-03-02"}}"#, number / 2);
                        server.post("/items/a/lend", &body).status == 201
                    }
                })
            })
            .collect();
        threads.into_iter().map(|thread| thread.join().unwrap()).filter(|lent| *lent).count()
    });
    assert_eq!(lent, 1);
    assert_eq!(server.get("/items/a/history").list(), shed.good("history a"));
}
