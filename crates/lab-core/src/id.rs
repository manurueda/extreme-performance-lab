//! Names for things, each with a type of its own so that nobody passes a session where a run is expected.

use serde::{Deserialize, Serialize};
use std::fmt;

macro_rules! ids {
    ($($(#[$doc:meta])* $name:ident;)*) => {$(
        $(#[$doc])*
        #[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            /// The name as somebody else gave it.
            pub fn new(text: impl Into<String>) -> Self {
                Self(text.into())
            }

            /// The name as text.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.pad(&self.0)
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                &self.0
            }
        }

        impl From<&str> for $name {
            fn from(text: &str) -> Self {
                Self(text.to_owned())
            }
        }

        impl From<String> for $name {
            fn from(text: String) -> Self {
                Self(text)
            }
        }
    )*};
}

ids! {
    /// One run of one arm of an experiment, ours. See [`RunId::fresh`].
    RunId;
    /// A session of Claude Code, as Claude Code calls it.
    SessionId;
    /// An agent inside a session. The main one has none, because Claude Code gives it no name.
    AgentId;
    /// A request to the model, as the provider calls it.
    RequestId;
    /// A use of a tool, as the model calls it (`toolu_…`).
    ToolCallId;
    /// A computer. It is a fingerprint, and does not say whose it is.
    HostId;
    /// An experiment, such as `EXP-0001`.
    ExperimentId;
    /// A task, such as `EP-01`.
    TaskId;
}

impl RunId {
    /// A name that nobody has used. In a list by name, the oldest is first.
    pub fn fresh() -> Self {
        let now = jiff::Timestamp::now().strftime("%Y%m%dT%H%M%S");
        Self(format!("r-{now}-{:08x}", random() as u32))
    }
}

/// Something that nobody can guess, for names and not for keys.
fn random() -> u64 {
    use std::hash::{BuildHasher, Hasher};
    // The standard library seeds each of these from the system, and there is no other way to ask it for that.
    std::hash::RandomState::new().build_hasher().finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fresh_names_differ_and_sort_by_time() {
        let names: std::collections::BTreeSet<_> = (0..1000).map(|_| RunId::fresh()).collect();
        assert_eq!(names.len(), 1000);
        assert!(RunId::new("r-20261224T165443-ffffffff") < RunId::new("r-20261224T165444-00000000"));
    }

    #[test]
    fn a_name_is_plain_text_in_json() {
        let id = SessionId::from("abc");
        assert_eq!(serde_json::to_string(&id).unwrap(), "\"abc\"");
        assert_eq!(serde_json::from_str::<SessionId>("\"abc\"").unwrap(), id);
        assert_eq!(format!("[{id:>5}]"), "[  abc]");
    }
}
