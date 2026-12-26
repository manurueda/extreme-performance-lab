//! Whom the end of a session was waiting for.

use super::{Span, Times};
use crate::model::Session;

/// Some time of an agent that the end was waiting for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piece {
    /// A place in [`Session::agents`].
    pub agent: usize,
    /// From when until when.
    pub span: Span,
}

/// Whom the end was waiting for: all the time that somebody worked, in order, without holes and with nothing twice.
pub fn path(_session: &Session, _times: &Times) -> Vec<Piece> {
    Vec::new()
}

/// Whether nobody waited for this agent, by its place in [`Session::agents`]. Nothing: that is not known.
pub fn background(_session: &Session, _times: &Times, _agent: usize) -> Option<bool> {
    None
}
