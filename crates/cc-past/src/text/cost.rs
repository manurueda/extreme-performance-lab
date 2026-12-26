//! What `cc-past cost` says in a terminal.

use crate::answer::Costs;
use crate::say::Voice;
use cc_report::Doc;

/// The money and the tokens, a row for each group.
pub fn doc(_answer: &Costs, _voice: &Voice) -> Doc {
    Doc::new()
}
