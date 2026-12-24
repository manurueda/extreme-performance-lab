//! What the bookings of a day say about rooms, machines and people.
#![forbid(unsafe_code)]

mod busy;
mod gaps;
mod input;
mod labels;
mod lengths;
mod moment;
mod render;
mod report;

pub use input::{Problem, parse};
pub use moment::{Minute, Moment};
pub use render::render;
pub use report::{Booking, Busiest, Gap, Report, report};
