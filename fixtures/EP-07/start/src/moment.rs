//! What a moment is.

/// A point on somebody's clock. The library knows nothing else about it.
pub trait Moment: Copy + Ord {
    /// How long something is.
    type Span: Copy + Ord;

    /// From an earlier moment to this one.
    fn since(self, earlier: Self) -> Self::Span;
}

/// The clock of the command line: minutes from midnight.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Minute(pub i64);

impl Moment for Minute {
    type Span = i64;

    fn since(self, earlier: Self) -> i64 {
        self.0 - earlier.0
    }
}
