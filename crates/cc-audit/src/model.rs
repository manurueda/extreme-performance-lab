//! Which model, with how much effort, and whether something turns fast mode on.

use crate::clean;
use crate::places::Origin;
use crate::settings::{Settings, effort_rank};
use lab_core::Observed;
use serde::{Deserialize, Serialize};

/// The model and how it is asked to work.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mind {
    /// The model of a new session.
    pub model: Observed<String>,
    /// Who says so.
    pub model_from: Option<Origin>,
    /// Whether the name is a whole one. A short one can be another model tomorrow.
    pub model_pinned: bool,
    /// The effort of a new session.
    pub effort: Observed<String>,
    /// Who says so.
    pub effort_from: Option<Origin>,
    /// Fast mode.
    pub fast: Fast,
}

/// Whether sessions would run in fast mode. In this lab they never do.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Fast {
    /// Whether a new session would have it on.
    pub on: bool,
    /// Why.
    pub why: String,
    /// Everybody who asks for it, even if it does not count in the end.
    pub asked_by: Vec<Origin>,
}

/// A text of the settings, and who says it.
type Said = Option<(String, Origin)>;

/// A name of a model, if it looks like one. It can come from a variable, and there anything can be written.
fn model_name(text: &str) -> Option<&str> {
    let name = text.strip_suffix("[1m]").unwrap_or(text);
    let short = ["sonnet", "opus", "haiku", "fable", "default", "best", "opusplan"].contains(&name);
    // Letters, digits and dashes, none of them long: nothing that somebody could use as a key.
    let whole = name.contains("claude-")
        && name.len() <= 80
        && name.split(['-', '.', ':', '/', '@']).all(|part| {
            let digits = part.bytes().all(|one| one.is_ascii_digit());
            part.len() <= 12 && (digits || part.bytes().all(|one| one.is_ascii_lowercase() || one.is_ascii_digit()))
        });
    (short || whole).then_some(text)
}

fn whole(model: &str) -> bool {
    model.contains("claude-") && model.bytes().any(|one| one.is_ascii_digit())
}

/// What the model takes if nobody says anything, as the documentation of 2.1.358 has it.
fn usual_effort(model: &str) -> Option<&'static str> {
    let name = model.strip_suffix("[1m]").unwrap_or(model);
    let is = |family: &str| name.contains(&format!("claude-{family}"));
    if is("fable-5-2") || is("opus-5-5") || is("opus-5-6") || is("sonnet-5-5") || is("sonnet-5-6") || is("haiku-5-5") {
        Some("medium")
    } else if is("opus-4-7") {
        Some("xhigh")
    } else {
        whole(model).then_some("high")
    }
}

/// How many tokens fit in front of it, if the documentation says it.
pub(crate) fn window(model: &str) -> Option<u64> {
    let native = ["fable-", "sonnet-5", "haiku-5-5", "opus-4-7", "opus-4-8", "opus-5"];
    if model.ends_with("[1m]") || native.iter().any(|name| model.contains(&format!("claude-{name}"))) {
        Some(1_000_000)
    } else {
        whole(model).then_some(200_000)
    }
}

impl Mind {
    pub(crate) fn of(settings: &Settings) -> Self {
        let text = |path: &[&str]| {
            let answer = settings.answer(path)?;
            Some((answer.value.as_str()?.to_owned(), answer.from.into_iter().next()?))
        };
        let first = |name: &str| settings.variable(name).filter(|(value, _)| !value.is_empty());
        let said = first("ANTHROPIC_MODEL").or_else(|| text(&["model"])).or_else(|| first("ANTHROPIC_DEFAULT_MODEL"));
        let (model, model_from) = match said {
            Some((name, from)) => match model_name(&name) {
                Some(name) => (Observed::Known(name.to_owned()), Some(from)),
                None => (Observed::unknown("what is written there does not look like the name of a model"), Some(from)),
            },
            None => (Observed::unknown("nobody says it, so it is the one of the account"), None),
        };
        let name = model.value().cloned();
        let (effort, effort_from) = Self::effort(name.as_deref(), &first, &text);
        Self {
            model_pinned: name.as_deref().is_some_and(whole),
            model,
            model_from,
            effort,
            effort_from,
            fast: Fast::of(settings),
        }
    }

    fn effort(
        model: Option<&str>,
        variable: &dyn Fn(&str) -> Said,
        text: &dyn Fn(&[&str]) -> Said,
    ) -> (Observed<String>, Option<Origin>) {
        // The variable wins over everything, and no limit is said to hold it back.
        if let Some((value, from)) = variable("CLAUDE_CODE_EFFORT_LEVEL") {
            let known = effort_rank(&value).is_some();
            let effort = match value.as_str() {
                "auto" | "unset" => Observed::unknown("the variable says to ask for none, so the provider decides"),
                _ if known => Observed::Known(value),
                _ => Observed::unknown("the variable says something that is not an effort"),
            };
            return (effort, Some(from));
        }
        let of_model = model.and_then(|model| {
            text(&["modelSettings", model, "effortLevel"]).or_else(|| text(&["modelSettings", model, "effort"]))
        });
        let general = text(&["effortLevel"]);
        let both = of_model.is_some() && general.is_some();
        let said = of_model.or(general).filter(|(value, _)| effort_rank(value).is_some());
        let limit = text(&["maxEffortLevel"]).filter(|(value, _)| effort_rank(value).is_some());
        let over = |effort: &str| limit.as_ref().filter(|(most, _)| effort_rank(most) < effort_rank(effort)).cloned();
        match said {
            Some((effort, from)) => {
                if let Some((most, who)) = over(&effort) {
                    return (Observed::Known(most), Some(who));
                }
                if both {
                    let method = "that of the model, which the documentation puts together with `effortLevel` without \
                                  saying which one wins";
                    return (Observed::estimated(effort, method), Some(from));
                }
                (Observed::Known(effort), Some(from))
            }
            None => match model.and_then(usual_effort) {
                Some(usual) => {
                    let (effort, from) = over(usual).map_or((usual.to_owned(), None), |(most, who)| (most, Some(who)));
                    (Observed::estimated(effort, "nobody says it, and this is what the model takes by itself"), from)
                }
                None => (Observed::unknown("nobody says it, and it depends on the model"), None),
            },
        }
    }
}

impl Fast {
    fn of(settings: &Settings) -> Self {
        let asked_by: Vec<_> = settings
            .each(&["fastMode"])
            .into_iter()
            .filter(|(_, value)| *value != false && !value.is_null())
            .map(|(from, _)| from)
            .collect();
        let (on, why) = match settings.answer(&["fastMode"]) {
            None => (false, "nobody turns it on".to_owned()),
            Some(answer) if answer.value == false => (false, format!("{} turns it off", names(&answer.from))),
            Some(answer) => {
                let who = names(&answer.from);
                if settings.switched("CLAUDE_CODE_DISABLE_FAST_MODE") {
                    (false, format!("{who} turns it on, and CLAUDE_CODE_DISABLE_FAST_MODE off"))
                } else if settings.flag(&["fastModePerSessionOptIn"]) == Some(true) {
                    (false, format!("{who} turns it on, but every session begins without it"))
                } else {
                    (true, format!("{who} turns it on with `fastMode`"))
                }
            }
        };
        Self { on, why, asked_by }
    }
}

fn names(all: &[Origin]) -> String {
    all.iter().map(|one| clean::text(&one.to_string())).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_of_a_model_is_not_whatever_somebody_writes() {
        for fine in ["claude-opus-5-6", "claude-sonnet-4-6[1m]", "opus", "us.anthropic.claude-opus-4-7-v1:0"] {
            assert_eq!(model_name(fine), Some(fine));
        }
        for wrong in ["hunter2", "claude-A1b2C3d4", "claude-0123456789abcdef0123", ""] {
            assert_eq!(model_name(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn each_model_has_its_effort_and_its_window() {
        assert_eq!(usual_effort("claude-opus-5-6"), Some("medium"));
        assert_eq!(usual_effort("claude-opus-4-7"), Some("xhigh"));
        assert_eq!(usual_effort("claude-sonnet-4-6"), Some("high"));
        assert_eq!(usual_effort("opus"), None);
        assert_eq!(window("claude-opus-5-6"), Some(1_000_000));
        assert_eq!(window("claude-opus-4-6"), Some(200_000));
        assert_eq!(window("claude-opus-4-6[1m]"), Some(1_000_000));
        assert_eq!(window("opus"), None);
    }
}
