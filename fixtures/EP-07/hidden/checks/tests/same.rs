//! It says the same as before, about thousands of days.

use checks::{Chance, Shape, bookings, slow};
use dayplan::{Booking, Minute, parse, render, report};
use std::io::Write;
use std::process::{Command, Stdio};

/// It does not print two whole reports.
#[track_caller]
fn same(bookings: &[Booking<Minute>], window: usize) {
    let (new, old) = (report(bookings, window), slow::report(bookings, window));
    let what = format!("with {} bookings and a window of {window}", bookings.len());
    assert!(new.conflicts == old.conflicts, "other conflicts {what}");
    assert!(new.busiest == old.busiest, "another busiest moment {what}");
    assert!(new.gaps == old.gaps, "other gaps {what}");
    assert!(new.previous == old.previous, "other previous bookings {what}");
    assert!(new.twins == old.twins, "other twins {what}");
    assert!(new.typical == old.typical, "other typical lengths {what}");
}

#[test]
fn small_days_where_everything_coincides() {
    let mut chance = Chance(1);
    for _ in 0..6000 {
        let shape = Shape {
            bookings: chance.below(14) as usize,
            resources: 1 + chance.below(3),
            day: 1 + chance.below(40),
            longest: 1 + chance.below(12),
            words: 1 + chance.below(6),
        };
        let window = chance.below(8) as usize;
        same(&bookings(&mut chance, shape), window);
    }
}

#[test]
fn larger_days() {
    let mut chance = Chance(2);
    for (longest, window) in [(5, 1), (60, 2), (600, 50), (5000, 333)] {
        same(&bookings(&mut chance, Shape { bookings: 700, resources: 4, day: 9000, longest, words: 300 }), window);
    }
}

#[test]
fn a_window_that_is_too_long_has_no_median() {
    let few = bookings(&mut Chance(3), Shape { bookings: 5, resources: 1, day: 50, longest: 9, words: 2 });
    for window in [0, 5, 6, usize::MAX] {
        same(&few, window);
    }
}

#[test]
fn the_command_prints_the_same() {
    let build = Command::new(env!("CARGO"))
        .args(["build", "--release", "--offline", "--quiet", "--manifest-path", "../Cargo.toml", "--target-dir"])
        .arg("../target")
        .status()
        .unwrap();
    assert!(build.success(), "it does not compile");
    let mut chance = Chance(4);
    let some = bookings(&mut chance, Shape { bookings: 400, resources: 5, day: 3000, longest: 90, words: 100 });
    let text: String = some
        .iter()
        .map(|one| format!("{} {} {} {} {}\n", one.resource, one.start.0, one.end.0, one.load, one.label))
        .collect();
    let some = parse(&text).unwrap();
    for window in [5, 60] {
        let mut child = Command::new("../target/release/dayplan")
            .args(["--window", &window.to_string(), "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
        let said = child.wait_with_output().unwrap();
        assert!(said.status.success());
        assert!(String::from_utf8(said.stdout).unwrap() == written(&some, window), "it prints something else");
    }
}

/// The format of the beginning, written again, so that `render` cannot change either.
fn written(bookings: &[Booking<Minute>], window: usize) -> String {
    let report = slow::report(bookings, window);
    let mut lines = vec![format!("bookings {}", bookings.len())];
    lines.extend(report.conflicts.iter().map(|(resource, pairs)| format!("conflicts {resource} {pairs}")));
    lines.extend(report.busiest.map(|busiest| format!("busiest {} {}", busiest.at.0, busiest.load)));
    lines.extend(report.gaps.iter().map(|(resource, gap)| match gap {
        Some(gap) => format!("gap {resource} {} {}", gap.from.0, gap.to.0),
        None => format!("gap {resource} none"),
    }));
    let previous = report.previous.iter().enumerate();
    lines.extend(previous.filter_map(|(at, previous)| previous.map(|previous| format!("previous {at} {previous}"))));
    lines.extend(report.twins.iter().map(|group| {
        let group: Vec<_> = group.iter().map(usize::to_string).collect();
        format!("twins {}", group.join(" "))
    }));
    lines.extend(report.typical.iter().enumerate().map(|(at, length)| format!("typical {at} {length}")));
    let text = lines.join("\n") + "\n";
    assert!(render(bookings, &report) == text, "`render` writes something else");
    text
}
