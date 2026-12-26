//! What `cc-past list` says in a terminal.

use crate::answer::Listing;
use crate::say::Voice;
use cc_report::Doc;

/// The sessions, a row for each one.
pub fn doc(_answer: &Listing, _voice: &Voice) -> Doc {
    Doc::new()
}
