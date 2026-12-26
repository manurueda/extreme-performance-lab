//! What `show` says: a session from the inside.

use super::listed;
use crate::json::Shown;
use crate::model::Session;
use crate::money::Prices;

/// A session from the inside. Nothing, if nobody said or did anything in it.
pub fn show(session: &Session, prices: &Prices) -> Option<Shown> {
    Some(Shown { whole: listed(session, prices)?, ..Shown::default() })
}
