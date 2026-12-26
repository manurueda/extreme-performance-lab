//! What `cc-past show` says in a terminal.

use crate::json::Shown;
use crate::say::Voice;
use cc_report::Doc;

/// A session from the inside.
pub fn doc(_answer: &Shown, _voice: &Voice) -> Doc {
    Doc::new()
}
