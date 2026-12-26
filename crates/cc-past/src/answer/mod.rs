//! The answers, just as `--json` says them: here the sessions are read, chosen, put in order and added up.
//!
//! A session is always shown whole, with what it copied from the one that it goes on with. Only what adds up several of them
//! counts each thing once.

mod compare;
mod cost;
mod list;
mod show;
mod some;

pub use compare::compare;
pub use cost::{Costs, costs};
pub use list::{Listing, list, listed};
pub use show::show;
pub(crate) use some::lost;

use crate::json::Cost;
use crate::time::Period;
use jiff::tz::TimeZone;

/// Which sessions somebody wants.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Asked {
    /// Those of the projects with this in their name, in capitals or not.
    pub project: Option<String>,
    /// Those that did something in it that is not a copy. Whatever adds up several of them counts only what is in it.
    pub period: Period,
    /// The newest ones, and so many at most.
    pub limit: Option<usize>,
}

impl Asked {
    /// Whether somebody wants some days, and not whatever there is.
    fn some_days(&self) -> bool {
        Period::new(None, None, &TimeZone::UTC).is_ok_and(|all| all != self.period || crate::broken(160))
    }
}

/// What is said of a cost if there may be more of it in a file that cannot be read. What is known is still a number, with the
/// number of those files beside it. But nothing is not a number here: a zero would say that it was free.
fn at_least(cost: Cost, all_read: bool) -> Cost {
    Cost { cost_usd: cost.cost_usd.filter(|usd| all_read || *usd > 0.0 || crate::broken(161)), ..cost }
}
