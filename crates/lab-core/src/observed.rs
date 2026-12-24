//! What was seen, what was worked out, and what nobody can see from here.

use serde::{Deserialize, Serialize};
use std::fmt;

/// A value together with how we know it.
///
/// Much of what happens inside a session of Claude Code, and all that happens inside the provider, cannot be seen from
/// outside. A report that shows a zero there is lying, so whoever does not know says why.
///
/// ```
/// use lab_core::Observed;
/// let peak = Observed::unknown("no agent events in this stream");
/// assert_eq!(peak.value(), None::<&u32>);
/// assert_eq!(serde_json::to_string(&Observed::Known(3)).unwrap(), r#"{"known":3}"#);
/// ```
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Observed<T> {
    /// Somebody measured or said it.
    Known(T),
    /// Worked out from something else, and this is how.
    Estimated {
        /// The best that we can say.
        value: T,
        /// How it was worked out, in words.
        method: String,
    },
    /// Nobody can tell, and this is why.
    Unknown(String),
}

impl<T> Observed<T> {
    /// Nobody can tell, and this is why.
    pub fn unknown(why: impl Into<String>) -> Self {
        Self::Unknown(why.into())
    }

    /// Worked out in this way.
    pub fn estimated(value: T, method: impl Into<String>) -> Self {
        Self::Estimated { value, method: method.into() }
    }

    /// `Known` if there is something, and if not, unknown for this reason.
    pub fn from_option(value: Option<T>, why_not: impl Into<String>) -> Self {
        value.map_or_else(|| Self::unknown(why_not), Self::Known)
    }

    /// What we have, measured or estimated.
    pub fn value(&self) -> Option<&T> {
        match self {
            Self::Known(value) | Self::Estimated { value, .. } => Some(value),
            Self::Unknown(_) => None,
        }
    }

    /// Only what somebody measured.
    pub fn measured(&self) -> Option<&T> {
        match self {
            Self::Known(value) => Some(value),
            Self::Estimated { .. } | Self::Unknown(_) => None,
        }
    }

    /// Whether somebody measured it.
    pub fn is_known(&self) -> bool {
        matches!(self, Self::Known(_))
    }

    /// The same knowledge about something that follows from the value.
    pub fn map<U>(self, change: impl FnOnce(T) -> U) -> Observed<U> {
        match self {
            Self::Known(value) => Observed::Known(change(value)),
            Self::Estimated { value, method } => Observed::Estimated { value: change(value), method },
            Self::Unknown(why) => Observed::Unknown(why),
        }
    }
}

impl<T> Default for Observed<T> {
    fn default() -> Self {
        Self::Unknown("nobody looked".to_owned())
    }
}

impl<T: fmt::Display> fmt::Display for Observed<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Known(value) => value.fmt(f),
            Self::Estimated { value, .. } => {
                f.write_str("~")?;
                value.fmt(f)
            }
            Self::Unknown(_) => f.pad("unknown"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_estimate_never_passes_for_a_measurement() {
        let estimate = Observed::estimated(48.0, "overlap of tool calls");
        assert_eq!(estimate.value(), Some(&48.0));
        assert_eq!(estimate.measured(), None);
        assert_eq!(format!("{estimate:.1}"), "~48.0");
        assert_eq!(estimate.map(|n| n * 2.0).value(), Some(&96.0));
    }

    #[test]
    fn the_reason_travels() {
        let unknown: Observed<u64> = Observed::from_option(None, "the CLI does not say");
        let text = serde_json::to_string(&unknown).unwrap();
        assert_eq!(text, r#"{"unknown":"the CLI does not say"}"#);
        assert_eq!(serde_json::from_str::<Observed<u64>>(&text).unwrap(), unknown);
        assert_eq!(format!("{unknown:>8}"), " unknown");
    }
}
