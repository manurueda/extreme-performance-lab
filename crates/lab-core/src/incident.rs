//! When something was wrong that no arm of an experiment has to do with: the service, the network or the machine.
//!
//! A person writes them down, with `cc-lab incident add` or by hand, in `incidents.toml` of the lab:
//!
//! ```toml
//! [[incident]]
//! from = "2026-12-24T10:00:00Z"
//! to = "2026-12-24T11:30:00Z"
//! about = "service"
//! what = "many answers said that it was overloaded"
//! ```
//!
//! The reports say which runs were in one. Nobody leaves a run out because of that: a person decides it.

use crate::lab::Lab;
use crate::run::RunRecord;
use crate::{Error, jsonl};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use std::io::ErrorKind;
use std::time::Duration;

/// How long what happened can be, in characters.
const LONGEST: usize = 500;

/// What was wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum About {
    /// The service that answers the requests.
    #[default]
    Service,
    /// What is between this computer and the service.
    Network,
    /// This computer.
    Machine,
}

impl About {
    /// In one word.
    pub fn word(self) -> &'static str {
        match self {
            Self::Service => "service",
            Self::Network => "network",
            Self::Machine => "machine",
        }
    }
}

/// Something that was wrong for a while.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Incident {
    /// Since when.
    pub from: Timestamp,
    /// Until when.
    pub to: Timestamp,
    /// What was wrong.
    #[serde(default)]
    pub about: About,
    /// What happened, in one line.
    pub what: String,
}

impl std::fmt::Display for Incident {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} from {} to {}: {}", self.about.word(), self.from, self.to, self.what)
    }
}

/// Whether a run was in an incident.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Touch {
    /// It was.
    Yes,
    /// It could have been: it began before, and its record does not say how long it took.
    Perhaps,
}

impl Incident {
    /// What is wrong with it, if something is.
    fn problem(&self) -> Option<String> {
        let long = self.what.chars().count();
        if self.to < self.from {
            Some(format!("it ends at {}, before it begins at {}", self.to, self.from))
        } else if self.what.trim().is_empty() {
            Some("it does not say what happened".to_owned())
        } else if long > LONGEST {
            Some(format!("what happened has {long} characters, and {LONGEST} are enough"))
        } else if self.what.chars().any(char::is_control) {
            Some("what happened is one line of text".to_owned())
        } else {
            None
        }
    }

    /// Whether this run was in it. Nothing if it surely was not.
    pub fn touches(&self, run: &RunRecord) -> Option<Touch> {
        let began = run.started.utc;
        if began > self.to {
            return None;
        }
        if began >= self.from {
            return Some(Touch::Yes);
        }
        let after = |ms: f64| began.checked_add(Duration::try_from_secs_f64(ms / 1e3).ok()?).ok();
        let (took, touch) = match run.took_ms() {
            Some(took) => (took, Touch::Yes),
            None => (run.horizon_ms, Touch::Perhaps),
        };
        // A time that no calendar has is after everything.
        after(took).is_none_or(|ended| ended >= self.from).then_some(touch)
    }
}

/// All those of a lab.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct All {
    #[serde(default)]
    incident: Vec<Incident>,
}

/// The incidents of a lab, by when they began. A file that does not say what it should is an error.
pub fn read(lab: &Lab) -> Result<Vec<Incident>, Error> {
    parse(lab, &text(lab)?)
}

/// What the file has now. Nothing if nobody has written one.
fn text(lab: &Lab) -> Result<String, Error> {
    let path = lab.incidents();
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok(text),
        Err(problem) if problem.kind() == ErrorKind::NotFound => Ok(String::new()),
        Err(problem) => Err(Error::file(path, problem)),
    }
}

fn parse(lab: &Lab, text: &str) -> Result<Vec<Incident>, Error> {
    let wrong = |problem: String| Error::content(lab.incidents(), problem);
    let mut all = toml::from_str::<All>(text).map_err(|problem| wrong(problem.to_string()))?.incident;
    for (at, one) in all.iter().enumerate() {
        if let Some(problem) = one.problem() {
            return Err(wrong(format!("the incident number {} is wrong: {problem}", at + 1)));
        }
    }
    all.sort_by_key(|one| (one.from, one.to));
    Ok(all)
}

/// Writes one more at the end of the file. What a person wrote there, also their comments, stays as it is.
pub fn add(lab: &Lab, one: &Incident) -> Result<(), Error> {
    let path = lab.incidents();
    if let Some(problem) = one.problem() {
        return Err(Error::content(path, problem));
    }
    let mut text = text(lab)?;
    // Nothing goes after something that nobody can read.
    let before = parse(lab, &text)?.len();
    if text.is_empty() {
        text.push_str(
            "# When something was wrong with the service, the network or the machine. The reports say which runs were in\n\
             # one, and leave none out. Anybody can correct this file.\n",
        );
    } else if !text.ends_with('\n') {
        text.push('\n');
    }
    let words = |text: &str| toml::Value::from(text).to_string();
    text.push_str(&format!(
        "\n[[incident]]\nfrom = \"{}\"\nto = \"{}\"\nabout = \"{}\"\nwhat = {}\n",
        one.from,
        one.to,
        one.about.word(),
        words(&one.what)
    ));
    if parse(lab, &text)?.len() != before + 1 {
        return Err(Error::content(path, "one more cannot be written at its end: write it by hand"));
    }
    jsonl::replace(&path, text.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::{Outcome, example};

    fn at(text: &str) -> Timestamp {
        format!("2026-12-24T{text}Z").parse().unwrap()
    }

    fn incident(from: &str, to: &str) -> Incident {
        Incident { from: at(from), to: at(to), about: About::Network, what: "a \"cable\" # was out".into() }
    }

    #[test]
    fn what_a_person_wrote_stays_when_there_is_one_more() {
        let folder = tempfile::tempdir().unwrap();
        let lab = Lab::open(folder.path()).unwrap();
        assert_eq!(read(&lab).unwrap(), []);
        let (late, early) = (incident("12:00:00", "13:00:00"), incident("08:00:00", "08:00:00"));
        add(&lab, &late).unwrap();
        let mut text = std::fs::read_to_string(lab.incidents()).unwrap();
        text.push_str("# somebody was here");
        std::fs::write(lab.incidents(), text).unwrap();
        add(&lab, &early).unwrap();
        assert_eq!(read(&lab).unwrap(), [early, late]);
        assert!(std::fs::read_to_string(lab.incidents()).unwrap().contains("# somebody was here\n"));
    }

    #[test]
    fn what_makes_no_sense_is_said_and_nothing_is_written_after_it() {
        let folder = tempfile::tempdir().unwrap();
        let lab = Lab::open(folder.path()).unwrap();
        let good = incident("12:00:00", "13:00:00");
        for (bad, why) in [
            (incident("13:00:00", "12:00:00"), "before it begins"),
            (Incident { what: "  ".into(), ..good.clone() }, "does not say what"),
            (Incident { what: "x".repeat(501), ..good.clone() }, "501 characters"),
            (Incident { what: "two\nlines".into(), ..good.clone() }, "one line"),
        ] {
            assert!(add(&lab, &bad).unwrap_err().to_string().contains(why), "{why}");
        }
        assert!(!lab.incidents().exists());
        let line = "[[incident]]\nfrom = \"2026-12-24T10:00:00Z\"\nto = \"2026-12-24T09:00:00Z\"\nwhat = \"x\"\n";
        for (text, why) in
            [(line, "number 1 is wrong"), ("[[incident]]\nform = 1\n", "form"), ("[[incident\n", "incidents.toml")]
        {
            std::fs::write(lab.incidents(), text).unwrap();
            assert!(read(&lab).unwrap_err().to_string().contains(why), "{why}");
            assert!(add(&lab, &good).is_err());
            assert_eq!(std::fs::read_to_string(lab.incidents()).unwrap(), text);
        }
    }

    #[test]
    fn a_run_is_in_what_it_overlaps() {
        // It begins at noon and takes ten minutes.
        let mut run = example("A", 600_000.0);
        run.started.utc = at("12:00:00");
        let touch = |from: &str, to: &str, run: &RunRecord| incident(from, to).touches(run);
        assert_eq!(touch("11:00:00", "11:59:59", &run), None);
        assert_eq!(touch("11:00:00", "12:00:00", &run), Some(Touch::Yes));
        assert_eq!(touch("12:05:00", "12:06:00", &run), Some(Touch::Yes));
        assert_eq!(touch("12:10:01", "13:00:00", &run), None);
        // Of one that failed nobody knows when it ended. It had one hour.
        (run.tvc_ms, run.outcome) = (None, Outcome::Failed { why: "x".into() });
        assert_eq!(touch("12:30:00", "13:30:00", &run), Some(Touch::Perhaps));
        assert_eq!(touch("13:00:01", "13:30:00", &run), None);
        assert_eq!(touch("11:00:00", "12:00:00", &run), Some(Touch::Yes));
        run.outcome = Outcome::TimedOut;
        assert_eq!(touch("12:30:00", "13:30:00", &run), Some(Touch::Yes));
    }
}
