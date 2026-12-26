//! What `compare` says: two sessions, and what goes from one to the other.

use crate::json::{Compared, Difference, Listed};

/// Two sessions, one beside the other.
pub fn compare(a: Listed, b: Listed) -> Compared {
    Compared { a, b, difference: Difference::default() }
}
