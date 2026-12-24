//! What Claude Code says while it goes on, kept for whoever waits for the end of a piece.

use super::state::Used;
use lab_core::Stamp;
use lab_core::event::{Body, Event, Source};
use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

/// After its last word Claude Code can begin another turn by itself, when an agent of the background has ended. It does so
/// at once, so with this much silence it has finished.
pub const QUIET: Duration = Duration::from_millis(800);

/// One end of a turn.
#[derive(Debug, Clone, PartialEq)]
pub struct End {
    /// When.
    pub at: Stamp,
    /// Whether it says that it went well.
    pub ok: bool,
    /// Why not.
    pub reason: Option<String>,
    /// Whether it is of what somebody asked, and not of something that Claude Code told itself.
    pub is_ours: bool,
}

/// What was heard since somebody last asked for something.
#[derive(Debug)]
pub struct Heard {
    ends: Vec<End>,
    asking: bool,
    agents: BTreeSet<String>,
    last: Instant,
    /// Whether anything came at all.
    pub anything: bool,
    /// When the first request of the main agent left.
    pub asked: Option<Stamp>,
    /// When the first event of an answer came.
    pub first: Option<Stamp>,
    /// Requests of the main agent that were answered.
    pub requests: u32,
    /// Summaries.
    pub compactions: u32,
    /// What was in front of the model in the last request of the main agent.
    pub context_tokens: Option<u64>,
    /// The last look at the program and all that it has started.
    pub rss_bytes: Option<u64>,
    /// The processor time of the program and all that it has started, since it began.
    pub cpu_ms: Option<f64>,
    /// What each session last said that it had used.
    pub said: BTreeMap<String, Used>,
}

impl Default for Heard {
    fn default() -> Self {
        Self {
            ends: Vec::new(),
            asking: false,
            agents: BTreeSet::new(),
            last: Instant::now(),
            anything: false,
            asked: None,
            first: None,
            requests: 0,
            compactions: 0,
            context_tokens: None,
            rss_bytes: None,
            cpu_ms: None,
            said: BTreeMap::new(),
        }
    }
}

impl Heard {
    /// Somebody asks for something else now. What the sessions and the process have used is not of one question.
    pub fn again(&mut self) {
        let (said, rss_bytes, cpu_ms) = (std::mem::take(&mut self.said), self.rss_bytes, self.cpu_ms);
        *self = Self { said, rss_bytes, cpu_ms, ..Self::default() };
    }

    /// Takes note of an event.
    pub fn hear(&mut self, event: &Event) {
        if let Body::ProcessSample(sample) = &event.body {
            self.rss_bytes = sample.rss_bytes;
            // One that somebody left without waiting for it takes its time away with it.
            self.cpu_ms = self.cpu_ms.into_iter().chain(sample.cpu_ms).reduce(f64::max);
        }
        if event.source != Source::Cli {
            return;
        }
        self.last = Instant::now();
        self.anything = true;
        match &event.body {
            Body::RequestStarted { .. } if event.main_agent() => {
                self.asking = true;
                self.asked.get_or_insert(event.at);
            }
            Body::RequestFirstEvent if event.main_agent() => _ = self.first.get_or_insert(event.at),
            Body::RequestFinished(request) if event.main_agent() => {
                self.asking = false;
                self.requests += 1;
                self.context_tokens = Some(request.usage.all_input()).filter(|all| *all > 0).or(self.context_tokens);
            }
            Body::RequestFailed(failed) if event.main_agent() && failed.last => self.asking = false,
            Body::AgentStarted { .. } => {
                self.agents.extend(event.agent_id.as_ref().map(|agent| agent.as_str().to_owned()));
            }
            Body::AgentFinished { .. } => {
                if let Some(agent) = &event.agent_id {
                    self.agents.remove(agent.as_str());
                }
            }
            Body::CompactionFinished { ok, .. } if *ok != Some(false) => self.compactions += 1,
            Body::SessionFinished(session) => {
                // A turn that ended with a request on its way has given it up.
                self.asking = false;
                let ok = session.ok.unwrap_or(false);
                self.ends.push(End { at: event.at, ok, reason: session.reason.clone(), is_ours: !session.by_itself });
                let name = event.session_id.as_ref().map(|id| id.as_str().to_owned()).unwrap_or_default();
                let before = self.said.entry(name).or_default();
                // It says all that the session has used. One that says less has forgotten what there was.
                if let Some(usage) = session.usage {
                    before.usage = usage;
                }
                if let Some(cost) = session.cost_usd {
                    before.cost_usd = cost;
                }
            }
            _ => {}
        }
    }

    /// Whether it has ended a turn, nothing seems to go on, and only the silence is missing to be sure.
    pub fn may_have_delivered(&self) -> bool {
        !self.asking && self.agents.is_empty() && self.last_end().is_some()
    }

    /// The end of the last turn, whatever goes on. Nothing until there was one for what somebody asked: a turn that
    /// Claude Code began by itself after the piece before can end late, on a machine that is full.
    pub fn last_end(&self) -> Option<&End> {
        self.ends.last().filter(|_| self.ends.iter().any(|end| end.is_ours))
    }

    /// The end of the last turn, once nothing goes on any more.
    pub fn delivered(&self) -> Option<&End> {
        self.last_end().filter(|_| self.may_have_delivered() && self.last.elapsed() >= QUIET)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lab_core::clock::{Clock, ManualClock};
    use lab_core::event::{ProcessSample, SessionFinished};

    #[test]
    fn what_ends_late_of_the_piece_before_is_not_the_end_of_this_one() {
        let end = |by_itself| {
            let session = SessionFinished { ok: Some(true), by_itself, ..SessionFinished::default() };
            Event::new(ManualClock::new().now(), Source::Cli, Body::SessionFinished(session))
        };
        let mut heard = Heard::default();
        heard.hear(&end(true));
        heard.last -= QUIET;
        assert_eq!((heard.delivered(), heard.last_end()), (None, None));
        heard.hear(&end(false));
        heard.hear(&end(true));
        heard.last -= QUIET;
        assert!(heard.delivered().is_some_and(|end| !end.is_ours));
    }

    #[test]
    fn it_has_delivered_when_nothing_goes_on() {
        let clock = ManualClock::new();
        let say = |body| Event::new(clock.now(), Source::Cli, body);
        let end = || say(Body::SessionFinished(SessionFinished { ok: Some(true), ..SessionFinished::default() }));
        let mut heard = Heard::default();
        heard.hear(&say(Body::RequestStarted { model: None }));
        assert_eq!(heard.delivered(), None);
        heard.hear(&end());
        assert_eq!(heard.delivered(), None, "it may begin again at once");
        heard.last -= QUIET;
        assert!(heard.delivered().is_some_and(|end| end.ok));
        // An agent of the background goes on, and Claude Code will say something else when it ends.
        let mut agent = say(Body::AgentStarted { agent_type: None, background: Some(true) });
        agent.agent_id = Some("a1".into());
        heard.hear(&agent);
        heard.last -= QUIET;
        assert_eq!(heard.delivered(), None);
        agent.body =
            Body::AgentFinished { agent_type: None, ok: None, duration_ms: None, tool_uses: None, tokens: None };
        heard.hear(&agent);
        heard.last -= QUIET;
        assert!(heard.delivered().is_some());
        assert_eq!(heard.asked, Some(clock.now()));
        for cpu_ms in [30.0, 20.0] {
            let sample = ProcessSample { cpu_ms: Some(cpu_ms), rss_bytes: Some(7), ..ProcessSample::default() };
            heard.hear(&Event::new(clock.now(), Source::Harness, Body::ProcessSample(sample)));
        }
        heard.again();
        assert_eq!((heard.asked, heard.cpu_ms, heard.rss_bytes), (None, Some(30.0), Some(7)));
        heard.last -= QUIET;
        assert_eq!(heard.delivered(), None);
    }
}
