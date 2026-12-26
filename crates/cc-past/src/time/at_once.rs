//! How many agents worked at the same time.

use super::Times;
use crate::json::AtOnce;

/// For how long exactly so many agents worked at once.
pub fn at_once(_times: &Times) -> AtOnce {
    AtOnce::default()
}
