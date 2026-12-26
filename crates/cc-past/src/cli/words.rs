//! How numbers, dates and money are said to a person. Those of the lab are in [`lab_core::say`].

use cc_past::answer::Money;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use lab_core::say::{self, UNKNOWN};
use std::collections::BTreeSet;

/// So many of something.
pub fn count(value: u64) -> String {
    say::count(value as f64)
}

/// So many of something, whose name takes an `s` when it is not one.
pub fn many(value: u64, what: &str) -> String {
    format!("{} {what}{}", count(value), if value == 1 { "" } else { "s" })
}

/// How long something was.
pub fn time(ms: u64) -> String {
    say::time(ms as f64)
}

/// Which part of the whole this is. Of nothing there is no part.
pub fn share(part: u64, whole: u64) -> String {
    if whole == 0 { String::new() } else { say::percent(part as f64 / whole as f64) }
}

/// A name, or that nobody knows it.
pub fn known(name: Option<&str>) -> String {
    name.unwrap_or(UNKNOWN).to_owned()
}

/// The moment when something began, to the minute.
pub fn minute(at: Timestamp, zone: &TimeZone) -> String {
    zone.to_datetime(at).strftime("%Y-%m-%d %H:%M").to_string()
}

/// A cost, whole or as far as anybody knows it. Without a price it is not known, and never a zero.
pub fn cost(money: &Money) -> String {
    match money.cost_usd {
        Some(all) => say::usd(all),
        None if money.cost_known_usd > 0.0 => format!("at least {}", say::usd(money.cost_known_usd)),
        None => UNKNOWN.to_owned(),
    }
}

/// What is missing in some costs, to be said below them. Nothing if they are whole.
pub fn no_price<'a>(all: impl IntoIterator<Item = &'a Money>) -> Option<String> {
    let (mut models, mut nameless) = (BTreeSet::new(), false);
    for money in all.into_iter().filter(|money| money.cost_usd.is_none()) {
        models.extend(money.no_price.iter().map(String::as_str));
        nameless |= money.no_price.is_empty();
    }
    let names = models.into_iter().collect::<Vec<_>>().join(", ");
    match (names.is_empty(), nameless) {
        (true, false) => None,
        (false, _) => Some(format!("without a price: {names}")),
        (true, true) => Some("without a price: requests that do not say their model".to_owned()),
    }
}

/// A difference with its sign. Without one there is none.
pub fn signed(more: i64, say: impl Fn(u64) -> String) -> String {
    let sign = match more {
        0 => "",
        1.. => "+",
        _ => "-",
    };
    format!("{sign}{}", say(more.unsigned_abs()))
}

/// The difference of two costs, with its sign.
pub fn signed_usd(more: Option<f64>) -> String {
    // Two sums of the same parts can differ in what no price can be.
    match more {
        None => UNKNOWN.to_owned(),
        Some(more) if more.abs() < 1e-9 => say::usd(0.0),
        Some(more) => format!("{}{}", if more < 0.0 { "-" } else { "+" }, say::usd(more.abs())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn money(cost_usd: Option<f64>, cost_known_usd: f64, no_price: &[&str]) -> Money {
        Money { cost_usd, cost_known_usd, no_price: no_price.iter().map(|one| (*one).to_owned()).collect() }
    }

    #[test]
    fn a_cost_that_is_not_whole_is_never_a_zero() {
        assert_eq!(cost(&money(Some(1.2), 1.2, &[])), "$1.20");
        assert_eq!(cost(&money(Some(0.0), 0.0, &[])), "$0.00");
        assert_eq!(cost(&money(None, 1.2, &["m"])), "at least $1.20");
        assert_eq!(cost(&money(None, 0.0, &["m"])), "unknown");
    }

    #[test]
    fn what_has_no_price_is_said_once() {
        let whole = money(Some(1.0), 1.0, &[]);
        let (one, two) = (money(None, 0.0, &["b", "c"]), money(None, 0.0, &["a", "b"]));
        assert_eq!(no_price([&whole]), None);
        assert_eq!(no_price([&one, &whole, &two]).as_deref(), Some("without a price: a, b, c"));
        let nameless = no_price([&money(None, 0.0, &[])]);
        assert_eq!(nameless.as_deref(), Some("without a price: requests that do not say their model"));
    }

    #[test]
    fn a_difference_has_its_sign() {
        assert_eq!([signed(27_000, time), signed(-1_250, count), signed(0, time)], ["+27 s", "-1,250", "0 ms"]);
        let usd = [Some(1.5), Some(-0.02), Some(1e-17), None].map(signed_usd);
        assert_eq!(usd, ["+$1.50", "-$0.0200", "$0.00", "unknown"]);
    }

    #[test]
    fn of_nothing_there_is_no_part() {
        assert_eq!((share(1, 4), share(0, 0)), ("25%".to_owned(), String::new()));
    }
}
