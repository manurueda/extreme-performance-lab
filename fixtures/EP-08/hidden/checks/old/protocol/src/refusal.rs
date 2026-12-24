// As it is in the beginning.
use std::fmt;

/// Why something could not be done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// There is no such request.
    Unknown,
    /// The request is not well written, or there would be too much.
    Bad,
    /// Nobody has ever put any of it.
    Missing,
    /// There is not enough.
    Short,
}

/// The server says no.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    /// For programs.
    pub why: Why,
    /// For people.
    pub explanation: String,
}

impl Refusal {
    /// With an explanation in one line.
    pub fn new(why: Why, explanation: impl Into<String>) -> Self {
        Self { why, explanation: explanation.into() }
    }

    /// What comes after `ERR `.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let (code, explanation) = text.split_once(' ').unwrap_or((text, ""));
        let why = match code {
            "unknown" => Why::Unknown,
            "bad" => Why::Bad,
            "missing" => Why::Missing,
            "short" => Why::Short,
            _ => return None,
        };
        Some(Self::new(why, explanation))
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        let code = match self.why {
            Why::Unknown => "unknown",
            Why::Bad => "bad",
            Why::Missing => "missing",
            Why::Short => "short",
        };
        write!(to, "{code} {}", self.explanation)
    }
}
