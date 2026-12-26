//! What is true of every session, whatever it has: agents that nobody launched, circles, and a clock that goes back.

use cc_past::answer::{By, Days, Shown};
use cc_past::count::{self, Prices, Spent};
use cc_past::example::{self, HAIKU, NEXT, OPUS};
use cc_past::facts::{Agent, Call, Mark, Moment, Parent, Request, Session, Span, Tokens, What, above, union};
use jiff::tz::TimeZone;
use proptest::prelude::*;
use std::cmp::Reverse;
use std::collections::HashSet;

/// What an agent does next.
#[derive(Debug, Clone, Copy)]
enum Step {
    Message(bool),
    Write,
    /// It asks the model for something, with this id.
    Ask(u8),
    /// It uses a tool, and writes a line for it.
    Use(usize),
    /// The result of one of its tools comes.
    Answer(usize),
}

const TOOLS: [&str; 4] = ["Agent", "Agent", "Task", "Bash"];

/// Steps, and how long after the one before. Now and then the clock goes back.
fn steps() -> impl Strategy<Value = Vec<(i64, Step)>> {
    let step = prop_oneof![
        2 => any::<bool>().prop_map(Step::Message),
        2 => Just(Step::Write),
        2 => (0..40_u8).prop_map(Step::Ask),
        4 => (0..TOOLS.len()).prop_map(Step::Use),
        4 => (0..4_usize).prop_map(Step::Answer),
    ];
    let later = prop_oneof![12 => 0..8_i64, 1 => -15..0_i64];
    prop::collection::vec((later, step), 0..24)
}

/// Who launched an agent, with which of its calls, and what it does.
type Plan = (usize, Option<usize>, i64, Vec<(i64, Step)>);

fn session() -> impl Strategy<Value = Session> {
    // The numbers beyond the last agent are somebody that is not there, and nobody.
    let agent = (0..9_usize, prop::option::weighted(0.8, 0..6_usize), 0..30_i64, steps());
    let id = prop::sample::select(vec!["s1", "s2", "s3"]);
    let project = prop::option::of(prop::sample::select(vec!["shop", "bank"]));
    (id, project, prop::collection::vec(agent, 1..7)).prop_map(|(id, project, plans)| Session {
        id: id.to_owned(),
        project: project.map(str::to_owned),
        agents: agents(&plans),
        broken_lines: 0,
        unread_files: 0,
    })
}

fn agents(plans: &[Plan]) -> Vec<Agent> {
    let mut seen = HashSet::new();
    let mut agents: Vec<Agent> = Vec::new();
    for (n, (parent, _, start, steps)) in plans.iter().enumerate() {
        let mut agent = Agent::default();
        if n > 0 {
            agent.id = Some(format!("a{n}"));
            agent.kind = (n % 3 > 0).then(|| format!("type {}", n % 3));
            agent.parent = match parent {
                0 | 7 => Parent::Main,
                8 => Parent::Nobody,
                other => Parent::Agent(format!("a{other}")),
            };
            agent.marks.push(Mark { at: Moment(*start), what: What::Message { person: false } });
        }
        let mut now = *start;
        for &(later, step) in steps {
            now += later;
            let at = Moment(now);
            let what = match step {
                Step::Message(person) => What::Message { person: person && n == 0 },
                Step::Write => What::Wrote,
                Step::Ask(id) => {
                    // A request is only in one agent.
                    if seen.insert(id) {
                        let model = [OPUS, HAIKU, NEXT][usize::from(id) % 3].into();
                        let tokens = Tokens { input: now.abs() + 1, output: i64::from(id), ..Tokens::default() };
                        agent.requests.push(Request { id: format!("r{id}"), at, model, tokens });
                    }
                    What::Wrote
                }
                Step::Use(tool) => {
                    let id = format!("t{n}-{}", agent.calls.len());
                    agent.calls.push(Call { id, tool: TOOLS[tool].into(), at, ended: None, failed: false });
                    What::Wrote
                }
                Step::Answer(which) => {
                    let mut open = agent.calls.iter_mut().rev().filter(|call| call.ended.is_none());
                    let Some(call) = open.nth(which) else { continue };
                    (call.ended, call.failed) = (Some(at), which == 1);
                    What::Answered
                }
            };
            agent.marks.push(Mark { at, what });
        }
        agents.push(agent);
    }
    // Only now is it known what each one used.
    for (n, (_, launched, ..)) in plans.iter().enumerate().skip(1) {
        let place = match &agents[n].parent {
            Parent::Agent(id) => agents.iter().position(|agent| agent.called() == id).unwrap_or(0),
            _ => 0,
        };
        let call =
            launched.map(|which| agents[place].calls.get(which).map_or("gone".to_owned(), |call| call.id.clone()));
        agents[n].launched_by = call;
    }
    agents
}

/// The rule of who has each moment, as somebody would say it: looking at everything, every time.
struct Rule<'a> {
    agents: &'a [Agent],
    stretches: Vec<Vec<Span>>,
    above: Vec<usize>,
    /// When each one waits for others, and who is the last of them, by when they start.
    waits: Vec<Vec<(Span, usize)>>,
}

fn has(span: &Span, moment: Moment) -> bool {
    span.start() <= moment && moment < span.end()
}

impl<'a> Rule<'a> {
    fn of(agents: &'a [Agent], shown: &Shown) -> Self {
        let row = |agent: &Agent| shown.by_agent.iter().find(|row| row.agent == agent.called()).unwrap();
        let stretches = agents.iter().map(|agent| row(agent).spans.clone()).collect();
        let above = above(agents.iter().map(|agent| (agent.called(), agent.parent.called())));
        let mut rule = Self { agents, stretches, above, waits: Vec::new() };
        rule.waits = (0..agents.len()).map(|agent| rule.waits_of(agent)).collect();
        rule
    }

    fn children(&self, agent: usize) -> impl Iterator<Item = usize> {
        (1..self.agents.len()).filter(move |&child| self.above[child] == agent)
    }

    fn waits_of(&self, agent: usize) -> Vec<(Span, usize)> {
        let marks = &self.agents[agent].marks;
        let wrote = marks.iter().enumerate().filter(|(_, mark)| mark.what == What::Wrote);
        let mut waits = Vec::new();
        for (place, from) in wrote {
            let after = marks[place + 1..].iter().take_while(|mark| mark.what != What::Wrote);
            let results: Vec<Moment> = after.filter(|mark| mark.what == What::Answered).map(|mark| mark.at).collect();
            let Some(&to) = results.iter().max().filter(|to| **to > from.at) else { continue };
            if let Some(last) = self.last(agent, Span::new(from.at, to), &results) {
                waits.push((Span::new(from.at, to), last));
            }
        }
        waits.sort_by_key(|(span, _)| span.start());
        waits
    }

    fn last(&self, agent: usize, wait: Span, results: &[Moment]) -> Option<usize> {
        let calls = self.agents[agent].calls.iter();
        let awaited: Vec<&Call> = calls
            .filter(|call| call.ended.is_some_and(|ended| results.contains(&ended)) && call.at < wait.end())
            .collect();
        let launched =
            |call: &Call| self.children(agent).any(|child| self.agents[child].launched_by.as_ref() == Some(&call.id));
        let own = awaited.iter().filter(|call| !["Agent", "Task"].contains(&&*call.tool) && !launched(call));
        // When each one finished, whether it is an agent, and the first of them if all of that is the same.
        let mut all: Vec<_> = own.map(|call| (call.ended.unwrap(), false, Reverse(0))).collect();
        for child in self.children(agent) {
            let by = self.agents[child].launched_by.as_ref();
            if by.is_none_or(|by| awaited.iter().any(|call| call.id == *by)) {
                let touches =
                    |span: &&Span| span.start() < wait.end() && wait.start() < span.end() && span.end() <= wait.end();
                all.extend(self.stretches[child].iter().filter(touches).map(|span| (span.end(), true, Reverse(child))));
            }
        }
        all.into_iter().max().filter(|(_, agent, _)| *agent).map(|(_, _, child)| child.0)
    }

    /// Whether somebody of this branch is working.
    fn busy(&self, agent: usize, moment: Moment) -> bool {
        self.stretches[agent].iter().any(|span| has(span, moment))
            || self.children(agent).any(|child| self.busy(child, moment))
    }

    fn whose(&self, moment: Moment) -> usize {
        let until = |child: usize| (moment.0..).find(|&at| !self.busy(child, Moment(at))).unwrap();
        let mut agent = 0;
        loop {
            if let Some(&(_, last)) = self.waits[agent].iter().find(|(span, _)| has(span, moment)) {
                agent = last;
                continue;
            }
            if self.stretches[agent].iter().any(|span| has(span, moment)) {
                return agent;
            }
            let working = self.children(agent).filter(|&child| self.busy(child, moment));
            match working.max_by_key(|&child| (until(child), Reverse(child))) {
                Some(child) => agent = child,
                None => return agent,
            }
        }
    }
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn prices() -> Prices {
    Prices::parse(example::PRICES).unwrap()
}

proptest! {
    #[test]
    fn the_parts_of_any_session_add_up(session in session()) {
        let shown = count::show(&session, &prices());
        let (numbers, cost) = (shown.row.numbers, &shown.row.cost);
        prop_assert_eq!(&shown.row, &count::row(&session, &prices()));
        prop_assert_eq!(numbers.elapsed_ms, numbers.working_ms + numbers.waiting_ms);
        prop_assert!(numbers.working_ms >= 0 && numbers.waiting_ms >= 0);
        prop_assert!((0..=numbers.requests).contains(&numbers.untimed_requests));

        let at_once = &shown.at_once;
        prop_assert_eq!(at_once.ms.values().sum::<i64>(), numbers.elapsed_ms);
        prop_assert_eq!(at_once.ms[&0], numbers.waiting_ms);
        prop_assert!(at_once.ms.keys().copied().eq(0..=at_once.most));
        // An agent is there once, also when the clock goes back into what it had already done.
        let long = |spans: Vec<Span>| spans.iter().map(|span| span.ms()).sum::<i64>();
        let worked: i64 = shown.by_agent.iter().map(|agent| long(union(agent.spans.clone()))).sum();
        prop_assert_eq!(at_once.ms.iter().map(|(&many, ms)| many as i64 * ms).sum::<i64>(), worked);
        prop_assert!(shown.by_agent.iter().all(|agent| agent.working_ms == long(agent.spans.clone())));

        prop_assert_eq!(shown.path.iter().map(|step| step.ms).sum::<i64>(), numbers.working_ms);
        prop_assert!(shown.path.iter().all(|step| step.ms > 0));
        for two in shown.path.windows(2) {
            let ended = two[0].started.0 + two[0].ms;
            prop_assert!(ended < two[1].started.0 || (ended == two[1].started.0 && two[0].agent != two[1].agent));
        }

        prop_assert_eq!(shown.by_agent.len(), session.agents.len());
        prop_assert_eq!(shown.by_agent.iter().map(|agent| agent.requests).sum::<i64>(), numbers.requests);
        prop_assert_eq!(shown.by_agent.iter().map(|agent| agent.tokens).sum::<Tokens>(), numbers.tokens);
        prop_assert!(near(shown.by_agent.iter().map(|agent| agent.cost.cost_known_usd).sum(), cost.cost_known_usd));
        prop_assert_eq!(cost.cost_usd.is_none(), !cost.no_price.is_empty());

        let uses: i64 = shown.by_agent.iter().map(|agent| agent.tools).sum();
        prop_assert_eq!(shown.by_tool.iter().map(|tool| tool.calls).sum::<i64>(), uses);
        for tool in &shown.by_tool {
            prop_assert!(0 <= tool.longest_ms && tool.longest_ms <= tool.busy_ms && tool.busy_ms <= tool.total_ms);
            prop_assert!(tool.failed + tool.unfinished <= tool.calls);
        }

        prop_assert_eq!(shown.by_round.len() as i64, numbers.rounds);
        for two in shown.by_round.windows(2) {
            prop_assert_eq!(two[0].ended, two[1].started);
        }
        let first = shown.by_round.first().map(|round| round.started);
        let in_rounds: i64 = shown.by_round.iter().map(|round| round.working_ms).sum();
        prop_assert!(shown.by_round.iter().all(|round| round.working_ms >= 0) && in_rounds <= numbers.working_ms);
        if first.is_some() && first <= shown.row.started {
            prop_assert_eq!(in_rounds, numbers.working_ms);
        }
        let asked = session.agents.iter().flat_map(|agent| &agent.requests);
        let after = asked.filter(|request| first.is_some_and(|first| first <= request.at)).count() as i64;
        prop_assert_eq!(shown.by_round.iter().map(|round| round.requests).sum::<i64>(), after);
    }

    #[test]
    fn each_moment_is_of_whoever_the_rule_says(session in session()) {
        let shown = count::show(&session, &prices());
        let rule = Rule::of(&session.agents, &shown);
        for step in &shown.path {
            for moment in step.started.0..step.started.0 + step.ms {
                let whose = rule.whose(Moment(moment));
                prop_assert_eq!(&step.agent, session.agents[whose].called(), "at {}", moment);
            }
        }
    }

    #[test]
    fn whatever_it_is_grouped_by_the_sum_is_the_same(sessions in prop::collection::vec(session(), 0..4)) {
        let sums = [By::Day, By::Project, By::Model, By::Agent].map(|by| {
            let all = sessions.iter().cloned().map(Spent::of).collect();
            let groups = count::cost(by, all, Days::default(), &prices(), &TimeZone::UTC);
            let requests: i64 = groups.iter().map(|group| group.requests).sum();
            let tokens: Tokens = groups.iter().map(|group| group.tokens).sum();
            (requests, tokens, groups.iter().map(|group| group.cost.cost_known_usd).sum::<f64>())
        });
        let asked = sessions.iter().flat_map(|session| &session.agents).flat_map(|agent| &agent.requests);
        let ids: HashSet<&str> = asked.map(|request| request.id.as_str()).collect();
        prop_assert_eq!(sums[0].0, ids.len() as i64);
        for (requests, tokens, usd) in &sums[1..] {
            prop_assert_eq!((requests, tokens), (&sums[0].0, &sums[0].1));
            prop_assert!(near(*usd, sums[0].2));
        }
    }
}
