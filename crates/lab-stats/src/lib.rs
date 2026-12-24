//! The arithmetic of the lab, and nothing else: no files, no clock, no network. The same numbers in give the same
//! numbers out, for ever and on every machine, because whatever is drawn is drawn from a seed that somebody says.
//!
//! - [`rng`]: what is drawn, from a seed.
//! - [`describe`]: what some samples look like.
//! - [`interval`]: how sure we are of a number.
//! - [`mod@compare`]: one arm against another, task by task.
//! - [`mod@decide`]: whether to adopt, to reject, or to go on measuring, by what was written before measuring.
//! - [`mod@plans`]: whether both arms went about the work in the same way.
//! - [`design`]: what runs and in which order, the arms of a factorial, and how many blocks are needed.
//! - [`effects`]: what each factor does, and what they do together.
//! - [`model`]: the most that an improvement can give, and the most that a service lets through.
//! - [`mod@waiting`]: what the wait for the first event is made of, guessed from many requests.

pub mod compare;
pub mod decide;
pub mod describe;
pub mod design;
pub mod effects;
pub mod interval;
pub mod model;
pub mod plans;
pub mod rng;
pub mod waiting;

pub use compare::{Comparison, Restricted, Side, TaskKey, compare, restricted_mean};
pub use decide::{Answer, Verdict, decide};
pub use describe::{Summary, median, percentile, quantile};
pub use design::{Slot, schedule};
pub use interval::{Bootstrap, Interval, newcombe, wilson};
pub use plans::{Plans, plans};
pub use rng::Rng;
pub use waiting::{Waiting, waiting};

/// Why a number cannot be worked out.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// Real, simulated and demo numbers are never in the same table.
    #[error("these runs are {0} and {1}, and those are never compared with each other")]
    MixedDatasets(lab_core::run::Dataset, lab_core::run::Dataset),
    /// Nobody can tell from the name of a metric whether more of it is better.
    #[error("nobody says whether more of `{0}` is better: write `more_is_better` in the experiment")]
    Direction(String),
    /// Something that makes no sense was asked for.
    #[error("{0}")]
    Input(String),
}

/// Something that makes no sense was asked for.
pub(crate) fn input(what: impl Into<String>) -> Error {
    Error::Input(what.into())
}
