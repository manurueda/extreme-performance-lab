//! Which rule answers, and what has been asked until now.

use crate::limits::{Spent, Window};
use crate::plan::Plan;
use crate::random::Random;
use crate::request::Asked;
use crate::scenario::{Block, Fail, Rule, Scenario, When, Who};
use serde::Serialize;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

/// How many requests that nobody expected we describe. The rest are only counted.
const DESCRIBED: usize = 100;

/// What to do with a request.
#[derive(Debug)]
pub enum Move {
    /// Say this.
    Say(Box<Plan>),
    /// Fail like this.
    Fail(Fail),
    /// There is no room in this limit until then.
    Limited {
        /// Its name in the scenario.
        limit: String,
        /// How long until there is.
        wait: Duration,
        /// How much of it is used, from 0 to 1.
        used: f64,
    },
}

/// A decision, with what goes around it.
#[derive(Debug)]
pub struct Decision {
    /// What to do.
    pub what: Move,
    /// The name of this request.
    pub request: String,
    /// Headers for the answer.
    pub headers: BTreeMap<String, String>,
    /// What to say to whoever watches, if no rule fits.
    pub unexpected: Option<String>,
}

/// What has happened until now.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Report {
    /// Requests to the model.
    pub requests: u64,
    /// How many each rule answered. All the rules are here, also with a zero.
    pub rules: BTreeMap<String, u64>,
    /// How many found a limit full.
    pub limited: u64,
    /// How many no rule expected.
    pub unexpected: u64,
    /// What the first ones of those were like.
    pub what: Vec<String>,
    /// The rules that had to answer something and did not.
    pub missing: Vec<String>,
    /// How many times somebody came with a key that looks real.
    pub real_keys: u64,
}

impl Report {
    /// Whether everything went as the scenario says.
    pub fn good(&self) -> bool {
        self.unexpected == 0 && self.missing.is_empty() && self.real_keys == 0
    }
}

/// A scenario that is being played.
#[derive(Debug)]
pub struct Script {
    scenario: Scenario,
    windows: Vec<Window>,
    /// How many requests each rule has answered.
    used: Vec<u64>,
    report: Report,
}

impl Script {
    /// From the beginning.
    pub fn new(scenario: Scenario) -> Self {
        let windows = scenario.limits.iter().cloned().map(Window::new).collect();
        let used = vec![0; scenario.rules.len()];
        Self { scenario, windows, used, report: Report::default() }
    }

    /// What to do with this request, that has come now.
    pub fn decide(&mut self, asked: &Asked, now: Instant) -> Decision {
        self.report.requests += 1;
        let mut names = Random::of(&[self.scenario.seed, u64::MAX, self.report.requests]);
        let request = names.name("req");
        let mut headers = self.scenario.defaults.headers.clone();

        let found = self
            .scenario
            .rules
            .iter()
            .zip(&self.used)
            .position(|(rule, used)| rule.times.is_none_or(|times| *used < times) && rule.when.fits(asked));
        let Some(at) = found else {
            let what = describe(asked);
            self.report.unexpected += 1;
            if self.report.what.len() < DESCRIBED {
                self.report.what.push(what.clone());
            }
            let rule = nobody_expects_this();
            let plan = Plan::new(&rule, &self.scenario.defaults, asked, names);
            return Decision { what: Move::Say(Box::new(plan)), request, headers, unexpected: Some(what) };
        };

        let rule = &self.scenario.rules[at];
        let plan = (!rule.answer.is_empty()).then(|| {
            // Not from the number of the request: agents that go at the same time come in any order.
            let random = Random::of(&[self.scenario.seed, at as u64, self.used[at]]);
            Plan::new(rule, &self.scenario.defaults, asked, random)
        });
        let spent = plan.as_ref().map_or(Spent { input: 0, output: 0 }, |plan| Spent {
            input: plan.usage.input.saturating_add(plan.usage.cache_write),
            output: plan.usage.output,
        });
        let full = self
            .windows
            .iter_mut()
            .filter_map(|window| Some((window.wait(now, spent)?, window)))
            .max_by_key(|(wait, _)| *wait);
        if let Some((wait, window)) = full {
            self.report.limited += 1;
            let what = Move::Limited { limit: window.name().to_owned(), wait, used: window.used() };
            return Decision { what, request, headers, unexpected: None };
        }
        self.windows.iter_mut().for_each(|window| window.spend(now, spent));
        self.used[at] += 1;
        headers.extend(rule.headers.clone());
        let what = match (&rule.fail, plan) {
            (Some(fail @ (Fail::Http { .. } | Fail::Refuse)), _) => Move::Fail(fail.clone()),
            (_, Some(plan)) => Move::Say(Box::new(plan)),
            // `Rule::check` does not let one without an answer through. If it did, this is what would be seen.
            (_, None) => Move::Fail(Fail::Refuse),
        };
        Decision { what, request, headers, unexpected: None }
    }

    /// Somebody came with a key that looks real.
    pub fn real_key(&mut self) {
        self.report.real_keys += 1;
    }

    /// What has happened until now.
    pub fn report(&self) -> Report {
        let mut report = self.report.clone();
        for (rule, used) in self.scenario.rules.iter().zip(&self.used) {
            *report.rules.entry(rule.name.clone()).or_default() += used;
            if rule.expected && *used == 0 {
                report.missing.push(rule.name.clone());
            }
        }
        report
    }
}

/// What to say to a request that no rule expects: something that ends the work there.
fn nobody_expects_this() -> Rule {
    Rule {
        name: String::new(),
        when: When::default(),
        times: None,
        expected: false,
        answer: vec![Block { text: Some("cc-sim: no rule expects this request.".into()), ..Default::default() }],
        stop_reason: None,
        stop_details: None,
        fail: None,
        usage: Default::default(),
        first_event_ms: None,
        tokens_per_second: None,
        headers: BTreeMap::new(),
    }
}

/// What a request is like, without anything that it says.
fn describe(asked: &Asked) -> String {
    let who = if asked.agent.is_some() { "a subagent" } else { "the main agent" };
    let mut text = format!("{who}, turn {}, {} tools", asked.turn, asked.tools.len());
    if let Some(class) = &asked.class {
        text.push_str(&format!(", {class}"));
    }
    for result in &asked.results {
        let tool = result.tool.as_deref().unwrap_or("a tool that nobody used");
        text.push_str(&format!(", after {tool}{}", if result.failed { " (failed)" } else { "" }));
    }
    text
}

impl When {
    /// Whether everything that it says is true of this request.
    pub fn fits(&self, asked: &Asked) -> bool {
        fn or_any<T>(wanted: &Option<T>, is: impl FnOnce(&T) -> bool) -> bool {
            wanted.as_ref().is_none_or(is)
        }
        or_any(&self.agent, |who| asked.agent.is_some() == (*who == Who::Sub))
            && or_any(&self.agent_type, |name| asked.agent_type.as_ref() == Some(name))
            && or_any(&self.class, |name| asked.class.as_ref() == Some(name))
            && or_any(&self.turn, |turn| asked.turn == *turn)
            && or_any(&self.turn_from, |turn| asked.turn >= *turn)
            && or_any(&self.prompt, |pattern| pattern.is_in(&asked.prompt))
            && or_any(&self.text, |pattern| pattern.is_in(&asked.text))
            && or_any(&self.tool_result, |pattern| asked.results.iter().any(|result| pattern.is_in(&result.text)))
            && or_any(&self.after_tool, |tool| asked.results.iter().any(|result| result.tool.as_ref() == Some(tool)))
            && or_any(&self.tool_failed, |failed| asked.results.iter().any(|result| result.failed) == *failed)
            && or_any(&self.has_tool, |tool| asked.tools.contains(tool))
            && or_any(&self.model, |pattern| pattern.is_in(&asked.model))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::request::ToolResult;

    fn script(text: &str) -> Script {
        Script::new(Scenario::parse(text, &Default::default()).unwrap())
    }

    fn asked(agent: Option<&str>, turn: u64) -> Asked {
        Asked { agent: agent.map(str::to_owned), turn, model: "m".into(), tokens: 10, ..Default::default() }
    }

    fn says(decision: &Decision) -> &str {
        match &decision.what {
            Move::Say(plan) => plan.message["content"][0]["text"].as_str().unwrap(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_first_rule_that_fits_answers() {
        let mut script = script(
            r#"
            [[rule]]
            name = "once"
            times = 1
            when = { agent = "sub" }
            answer = [{ text = "one" }]
            [[rule]]
            name = "after a failure"
            when = { after_tool = "Bash", tool_failed = true, tool_result = "exit code \\d" }
            answer = [{ text = "two" }]
            [[rule]]
            name = "sub"
            when = { agent = "sub", turn_from = 1 }
            answer = [{ text = "three" }]
            [[rule]]
            name = "never"
            expected = true
            when = { turn = 9 }
            answer = [{ text = "four" }]
            "#,
        );
        let now = Instant::now();
        assert_eq!(says(&script.decide(&asked(Some("a"), 1), now)), "one");
        assert_eq!(says(&script.decide(&asked(Some("a"), 1), now)), "three");
        let mut failed = asked(None, 2);
        failed.results = vec![ToolResult { tool: Some("Bash".into()), text: "exit code 3".into(), failed: true }];
        assert_eq!(says(&script.decide(&failed, now)), "two");
        let decision = script.decide(&asked(None, 2), now);
        assert_eq!(decision.unexpected.as_deref(), Some("the main agent, turn 2, 0 tools"));
        let report = script.report();
        assert_eq!((report.requests, report.unexpected, report.good()), (4, 1, false));
        assert_eq!(report.missing, ["never"]);
        assert_eq!(report.rules["sub"], 1);
    }

    #[test]
    fn who_finds_a_limit_full_does_not_use_up_a_rule() {
        let mut script = script(
            r#"
            [[limit]]
            name = "requests"
            window_ms = 1000
            requests = 1
            [[rule]]
            name = "first"
            times = 1
            answer = [{ text = "one" }]
            [[rule]]
            name = "second"
            answer = [{ text = "two" }]
            "#,
        );
        let start = Instant::now();
        assert_eq!(says(&script.decide(&asked(None, 1), start)), "one");
        let decision = script.decide(&asked(None, 2), start + Duration::from_millis(400));
        assert!(matches!(&decision.what, Move::Limited { wait, .. } if *wait == Duration::from_millis(600)));
        assert_eq!(says(&script.decide(&asked(None, 2), start + Duration::from_millis(1000))), "two");
        assert_eq!((script.report().limited, script.report().good()), (1, true));
    }

    #[test]
    fn the_same_scenario_says_the_same_whoever_comes_first() {
        let text = "seed = 5\n[[rule]]\nname = \"a\"\nwhen = { agent = \"main\" }\nanswer = [{ tokens = 50 }]\n\
                    [[rule]]\nname = \"b\"\nanswer = [{ tokens = 50 }]";
        let now = Instant::now();
        let (mut one, mut two) = (script(text), script(text));
        let first = (one.decide(&asked(None, 1), now), one.decide(&asked(Some("x"), 1), now));
        let second = (two.decide(&asked(Some("y"), 1), now), two.decide(&asked(None, 1), now));
        assert_eq!(says(&first.0), says(&second.1));
        assert_eq!(says(&first.1), says(&second.0));
        assert_ne!(says(&first.0), says(&first.1));
    }
}
