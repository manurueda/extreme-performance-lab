//! The permissions: the mode, and the rules with who wrote each one.

use crate::clean;
use crate::places::Origin;
use crate::settings::Settings;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What may be done without asking, and what may not be done.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Permissions {
    /// The mode of a new session.
    pub mode: String,
    /// Who says it. Nothing if nobody does.
    pub mode_from: Option<Origin>,
    /// The rules. Those that deny are looked at first, then those that ask, then those that allow.
    pub rules: Vec<Rule>,
    /// How many other folders it can work in.
    pub more_folders: usize,
}

/// One rule.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    /// `deny`, `ask` or `allow`.
    pub what: String,
    /// What it is about, such as `Bash(git *)`.
    pub rule: String,
    /// Everybody who wrote it.
    pub from: Vec<Origin>,
    /// What there is to say about it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

pub(crate) fn read(settings: &Settings) -> Permissions {
    let mode = settings.answer(&["permissions", "defaultMode"]);
    let mut rules: Vec<(Rule, String)> = Vec::new();
    for what in ["deny", "ask", "allow"] {
        for (from, value) in settings.each(&["permissions", what]) {
            for raw in value.as_array().into_iter().flatten().filter_map(Value::as_str) {
                if let Some((rule, _)) = rules.iter_mut().find(|(rule, other)| rule.what == what && other == raw) {
                    if !rule.from.contains(&from) {
                        rule.from.push(from.clone());
                    }
                    continue;
                }
                let mut notes = Vec::new();
                let before = rules.iter().find(|(rule, other)| rule.what != what && covers(other, raw));
                if let Some((stronger, _)) = before {
                    notes.push(format!(
                        "it never counts: `{}` in `{}` is looked at first",
                        stronger.rule, stronger.what
                    ));
                }
                let tool = raw.split('(').next().unwrap_or_default();
                if what == "deny" && (raw == tool || raw == format!("{tool}(*)")) {
                    notes.push("the model does not even see this tool".to_owned());
                }
                if what == "allow" && ["Bash", "Bash(*)", "Bash(**)"].contains(&raw) {
                    notes.push("it allows every command".to_owned());
                }
                let rule = Rule { what: what.to_owned(), rule: clean::text(raw), from: vec![from.clone()], notes };
                rules.push((rule, raw.to_owned()));
            }
        }
    }
    let more = settings.value(&["permissions", "additionalDirectories"]);
    Permissions {
        mode: mode.as_ref().and_then(|mode| mode.value.as_str()).unwrap_or("default").to_owned(),
        mode_from: mode.and_then(|mode| mode.from.into_iter().next()),
        rules: rules.into_iter().map(|(rule, _)| rule).collect(),
        more_folders: more.and_then(|more| more.as_array().map(Vec::len)).unwrap_or(0),
    }
}

/// Whether everything that `narrow` is about is in `wide`. Only the plain cases: when in doubt, no.
pub(crate) fn covers(wide: &str, narrow: &str) -> bool {
    if wide == narrow {
        return true;
    }
    let (tool, inside) = wide.split_once('(').map_or((wide, "*"), |(tool, rest)| (tool, rest.trim_end_matches(')')));
    let (other, its) = narrow.split_once('(').map_or((narrow, "*"), |(tool, rest)| (tool, rest.trim_end_matches(')')));
    let same = tool == other
        || tool.strip_suffix('*').is_some_and(|start| start.starts_with("mcp__") && other.starts_with(start));
    let inside = inside.strip_suffix(":*").map_or(inside.to_owned(), |start| format!("{start} *"));
    let its = its.strip_suffix(":*").map_or(its.to_owned(), |start| format!("{start} *"));
    same && (inside == "*"
        || inside == its
        || inside.strip_suffix(" *").is_some_and(|start| {
            !start.contains('*') && (its == start || its.strip_prefix(start).is_some_and(|rest| rest.starts_with(' ')))
        }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_rule_covers_the_narrow_ones() {
        for (wide, narrow) in [
            ("Bash", "Bash(ls)"),
            ("Bash(*)", "Bash(ls -l)"),
            ("Bash(git *)", "Bash(git push)"),
            ("Bash(git:*)", "Bash(git)"),
            ("mcp__a__*", "mcp__a__b"),
        ] {
            assert!(covers(wide, narrow), "{wide} {narrow}");
        }
        for (wide, narrow) in [
            ("Bash(git *)", "Bash(gitk)"),
            ("Bash(git push)", "Bash(git *)"),
            ("Read", "Edit"),
            ("Bash(git *)", "Bash"),
        ] {
            assert!(!covers(wide, narrow), "{wide} {narrow}");
        }
    }
}
