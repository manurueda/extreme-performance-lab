// As it was in 1.6.2, to compare with.
//! Takes a table in CSV through some stages and gives another one.

mod condition;
mod csv;
mod error;
mod formula;
mod pipeline;
mod stages;
mod table;

pub use condition::{Condition, contains, greater, is, less};
pub use error::Error;
pub use formula::{Formula, difference, joined, product, sum};
pub use pipeline::Pipeline;
pub use stages::{Aggregate, Order, Stage};
pub use table::Table;
