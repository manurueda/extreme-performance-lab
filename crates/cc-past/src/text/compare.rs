//! What `cc-past compare` says in a terminal.

use crate::json::Compared;
use crate::say::Voice;
use cc_report::Doc;

/// Two sessions, one beside the other.
pub fn doc(_answer: &Compared, _voice: &Voice) -> Doc {
    Doc::new()
}
