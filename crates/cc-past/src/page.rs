//! One session to look at: a single file, that asks nobody for anything and has no script.

use crate::answer::Shown;
use jiff::tz::TimeZone;

/// The whole page, with the times of this zone. What it shows is in `shown` and nowhere else, so whoever wants it
/// without names takes them away before.
pub fn page(shown: &Shown, zone: &TimeZone) -> String {
    let _ = (shown, zone);
    "<!doctype html>\n<title>cc-past</title>\n".to_owned()
}
