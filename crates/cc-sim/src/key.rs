//! Real keys do not belong here.
//!
//! Whoever points Claude Code at this program with their own key by mistake has to know at once. So a key that looks
//! like one is refused before anything else is read, and it is never written anywhere, not even a part of it.

/// The key that we recommend, because it cannot be taken for a real one.
pub const DUMMY: &str = "cc-sim";

/// The longest key that cannot be a real one.
const LONGEST: usize = 32;

/// Whether this could be the key or the token of somebody.
pub fn looks_real(key: &str) -> bool {
    let key = key.trim();
    key.len() > LONGEST
        || ["sk-", "sk_", "eyJ", "AKIA", "ASIA", "gh", "ya29."].iter().any(|start| key.starts_with(start))
}

/// What we say to whoever brings one.
pub const REFUSAL: &str = "cc-sim: this key looks real, and this is not a place for one. Nobody has written it down. \
     Set ANTHROPIC_API_KEY=cc-sim for a simulated run.";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_nobody_would_use_goes_through() {
        // Put together here, so that nobody who looks for keys in the code finds one.
        let long = "x".repeat(90);
        for real in [format!("sk-ant-api03-{long}"), format!("sk-ant-oat01-{long}"), "sk-ant-1".into(), long] {
            assert!(looks_real(&real));
            assert!(looks_real(&format!(" {real}")));
        }
        for dummy in [DUMMY, "dummy", "test-key", ""] {
            assert!(!looks_real(dummy), "{dummy}");
        }
    }
}
