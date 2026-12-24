// As it is in the beginning.
use dayplan::{Busiest, Gap, Minute, parse, report};

#[test]
fn a_monday() {
    let bookings = parse(include_str!("../samples/monday.txt")).unwrap();
    let report = report(&bookings, 3);
    assert_eq!(report.conflicts, [(1, 1), (2, 0), (3, 0)]);
    assert_eq!(report.busiest, Some(Busiest { at: Minute(570), load: 4000 }));
    assert_eq!(report.gaps, [(1, Some(Gap { from: Minute(630), to: Minute(660) })), (2, None), (3, None)]);
    assert_eq!(report.previous, [None, None, None, Some(1), Some(2), None, Some(3)]);
    assert_eq!(report.twins, [vec![0, 3], vec![2, 4]]);
    assert_eq!(report.typical, [60, 60, 60, 30, 60]);
}

#[test]
fn a_line_that_is_not_a_booking_is_said() {
    assert_eq!(parse("1 5 9 0 a\n\n1 9 9 0 b").unwrap_err().to_string(), "line 3: it ends before it begins");
}
