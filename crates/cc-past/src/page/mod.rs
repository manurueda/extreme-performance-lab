//! A session as a page: a single file that asks nobody for anything.

use crate::json::Shown;
use crate::say::Voice;

/// The whole page.
pub fn page(shown: &Shown, voice: &Voice) -> String {
    format!("<!doctype html>\n<title>Session {}</title>\n", voice.id(&shown.whole.session))
}
