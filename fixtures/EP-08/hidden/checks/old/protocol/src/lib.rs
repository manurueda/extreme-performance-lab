// As it is in the beginning.
//! What the stock server and those who use it say to each other. The README has the whole protocol.

mod answer;
mod refusal;
mod request;

pub use answer::Answer;
pub use refusal::{Refusal, Why};
pub use request::Request;

/// Whether something can be called like this.
pub fn is_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 100 && !name.chars().any(|one| one.is_whitespace() || one.is_control())
}
