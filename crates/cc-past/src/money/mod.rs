//! What requests cost, by a table of prices that somebody wrote.
//!
//! ```toml
//! [claude-opus-5-6]
//! input = 4.0            # dollars for each million of tokens
//! output = 20.0
//! cache_read = 0.2
//! cache_write_5m = 5.0
//! cache_write_1h = 8.0
//! ```
//!
//! Some models have a second price, for the requests with a lot in front of the model. It goes in a table inside of
//! theirs, `[claude-haiku-5-5.long]`, with the same five and `over`: with more tokens than that in front, a request pays all
//! of it at the second price.

mod once;
mod prices;

pub use once::once;
pub(crate) use once::{Copied, share_out};
pub use prices::Prices;
