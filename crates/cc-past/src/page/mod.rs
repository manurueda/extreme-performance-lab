//! The page of one session. This is only its place: the drawing and the tables are still to come.

use crate::answer::Show;
use jiff::tz::TimeZone;

/// The page of one session. The hours are those of this zone.
pub fn html(show: &Show, zone: &TimeZone) -> String {
    let began = zone.to_datetime(show.summary.started).strftime("%Y-%m-%d %H:%M");
    format!(
        "<!doctype html>\n<html lang=\"en\">\n<meta charset=\"utf-8\">\n<title>Session {id}</title>\n\
         <p>Session {id}, of {began}. This page is still to be drawn.</p>\n</html>\n",
        id = show.summary.session
    )
}
