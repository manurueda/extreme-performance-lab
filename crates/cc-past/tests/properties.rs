//! What is true of every session, also of those that make no sense.

mod common;

use cc_past::Filter;
use cc_past::answer::{By, Show, Tokens};
use cc_past::names::Numbers;
use cc_past::prices::Prices;
use common::*;
use jiff::tz::TimeZone;
use proptest::prelude::*;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// What can be in a file. Ids come from a few numbers, so that calls, agents and sessions often have the same ones.
#[derive(Debug, Clone)]
enum Step {
    /// A message of whoever is above: a person, or another agent.
    Asked,
    Notice,
    Peer,
    Request(u8, u64),
    Uses(Vec<(u8, &'static str)>),
    Result(u8, bool),
    Error,
    Broken,
}

/// Steps, each one so many half seconds after the one before. The clock can jump back.
type Steps = Vec<(i64, Step)>;

/// What its meta file says: the call that launched it, and its parent.
type Says = Option<(Option<u8>, Option<u8>)>;

#[derive(Debug, Clone)]
struct Plan {
    main: Option<Steps>,
    agents: Vec<(Steps, Says)>,
}

const PLACES: [&str; 3] = ["/home/SECRET-ana/garden", "/home/SECRET-ana/kitchen", "/home/SECRET-ana/kitchen"];

fn steps() -> impl Strategy<Value = Steps> {
    let tool = prop::sample::select(vec!["Agent", "Task", "Bash", "mcp__cellar__find"]);
    let step = prop_oneof![
        3 => Just(Step::Asked),
        1 => Just(Step::Notice),
        1 => Just(Step::Peer),
        4 => (0..20_u8, 0..1000_u64).prop_map(|(id, tokens)| Step::Request(id, tokens)),
        3 => prop::collection::vec((0..8_u8, tool), 1..3).prop_map(Step::Uses),
        3 => (0..8_u8, any::<bool>()).prop_map(|(id, failed)| Step::Result(id, failed)),
        1 => Just(Step::Error),
        1 => Just(Step::Broken),
    ];
    let after = prop_oneof![9 => 0..12_i64, 1 => -20..0_i64];
    prop::collection::vec((after, step), 0..16)
}

fn plan() -> impl Strategy<Value = Plan> {
    let says = prop::option::of((prop::option::of(0..8_u8), prop::option::of(0..6_u8)));
    (prop::option::weighted(0.9, steps()), prop::collection::vec((steps(), says), 0..5))
        .prop_map(|(main, agents)| Plan { main, agents })
}

fn play(mut lines: Lines, steps: &Steps) -> Lines {
    let mut ms = 0;
    for (after, step) in steps {
        ms += after * 500;
        match step {
            Step::Asked if lines.is_main() => lines.person(ms),
            Step::Asked => lines.errand(ms),
            Step::Notice => lines.notice(ms),
            Step::Peer => lines.peer(ms),
            Step::Request(id, tokens) => {
                let model = ["model-a", "model-b", OPUS][usize::from(id % 3)];
                lines.request(ms, &format!("msg_{id}"), model, [*tokens; 5])
            }
            Step::Uses(tools) => {
                let ids: Vec<String> = tools.iter().map(|(id, _)| format!("toolu_{id}")).collect();
                let tools: Vec<(&str, &str)> =
                    ids.iter().zip(tools).map(|(id, (_, name))| (id.as_str(), *name)).collect();
                lines.uses(ms, &tools)
            }
            Step::Result(id, failed) => lines.results(ms, &[(&format!("toolu_{id}"), *failed)]),
            Step::Error => lines.error(ms),
            Step::Broken => lines.raw("{\"SECRET\": "),
        };
    }
    lines
}

fn write(plans: &[Plan]) -> Folder {
    let folder = Folder::new();
    for (nth, plan) in plans.iter().enumerate() {
        let session = format!("s{nth}");
        if let Some(steps) = &plan.main {
            folder.write(&play(Lines::main(&session).working_in(PLACES[nth]), steps));
        }
        for (nth_agent, (steps, says)) in plan.agents.iter().enumerate() {
            let lines = play(Lines::agent(&session, &format!("a{nth_agent}")).working_in(PLACES[nth]), steps);
            folder.write(&lines);
            if let Some((call, parent)) = says {
                let mut says = json!({"agentType": "gardener", "description": "Water the lemon tree"});
                call.iter().for_each(|call| says["toolUseId"] = format!("toolu_{call}").into());
                parent.iter().for_each(|parent| says["parentAgentId"] = format!("a{parent}").into());
                folder.meta(&lines, &says.to_string());
            }
        }
    }
    folder
}

/// That the parts of a session add up to all of it.
fn adds_up(show: &Show) -> Result<(), TestCaseError> {
    let whole = &show.summary;
    prop_assert_eq!(whole.waiting_ms + whole.working_ms, whole.elapsed_ms);
    prop_assert_eq!(since_begin(whole.ended) - since_begin(whole.started), whole.elapsed_ms as i64);
    prop_assert_eq!(show.at_once.ms.values().sum::<u64>(), whole.elapsed_ms);
    prop_assert!(show.at_once.ms.keys().copied().eq(0..=show.at_once.most));

    prop_assert_eq!(show.path.iter().map(|piece| piece.ms).sum::<u64>(), whole.working_ms);
    let stretches: BTreeMap<&str, Vec<(i64, i64)>> =
        show.by_agent.iter().map(|agent| (agent.agent.as_str(), stretches(agent))).collect();
    let mut last = i64::MIN;
    for piece in &show.path {
        let from = since_begin(piece.started);
        let to = from + piece.ms as i64;
        prop_assert!(from >= last && to > from, "{:?}", piece);
        let inside = stretches[piece.agent.as_str()].iter().any(|(begin, end)| *begin <= from && to <= *end);
        prop_assert!(inside, "{:?} in {:?}", piece, stretches);
        last = to;
    }

    prop_assert_eq!(show.by_agent.len() as u64, whole.agents + 1);
    prop_assert_eq!(show.by_agent.iter().map(|agent| agent.requests).sum::<u64>(), whole.requests);
    let mut tokens = Tokens::default();
    show.by_agent.iter().for_each(|agent| tokens.add(&agent.tokens));
    prop_assert_eq!(tokens, whole.tokens);
    let calls: u64 = show.by_tool.iter().map(|tool| tool.calls).sum();
    prop_assert_eq!(show.by_agent.iter().map(|agent| agent.tools).sum::<u64>(), calls);
    for agent in &show.by_agent {
        prop_assert_eq!(agent.spans.len() as u64, agent.stretches);
        prop_assert!(agent.spans.is_sorted_by_key(|span| span.started));
    }

    prop_assert_eq!(show.by_round.len() as u64, whole.rounds);
    prop_assert!(show.by_round.iter().map(|round| round.working_ms).sum::<u64>() <= whole.working_ms);
    prop_assert!(show.by_round.iter().map(|round| round.requests).sum::<u64>() <= whole.requests);
    prop_assert!(show.by_round.is_sorted_by(|one, next| one.ended == next.started && one.started <= one.ended));
    Ok(())
}

/// That nothing in this was said, and with numbers in place of names, that no name is left.
fn says_nothing(answer: Value, without_names: bool) -> Result<(), TestCaseError> {
    let text = answer.to_string();
    let names: &[&str] = if without_names { &["garden", "kitchen", "lemon", "cellar"] } else { &[] };
    for word in names.iter().chain([&SECRET, &"home", &"question"]) {
        prop_assert!(!text.contains(word), "{} in {}", word, text);
    }
    Ok(())
}

proptest! {
    #[test]
    fn the_parts_of_a_session_add_up_to_all_of_it(plan in plan()) {
        // In some of them nobody works, and there is nothing to add up.
        let folder = write(&[plan]);
        if let Ok(told) = folder.past().show("s0", &Prices::default()) {
            adds_up(&told.answer)?;
        }
    }

    #[test]
    fn what_was_spent_is_the_same_whoever_adds_it_up(plans in prop::collection::vec(plan(), 1..4)) {
        let folder = write(&plans);
        let past = folder.past();
        let prices = folder.prices("[model-a]\ninput = 1\noutput = 1\ncache_read = 1\ncache_write_5m = 1\ncache_write_1h = 1\n");
        let mut all = Vec::new();
        for by in [By::Day, By::Project, By::Model, By::Agent] {
            let told = past.cost(by, &Filter::default(), &prices, &TimeZone::UTC).unwrap();
            let mut tokens = Tokens::default();
            told.answer.iter().for_each(|group| tokens.add(&group.tokens));
            let known: f64 = told.answer.iter().map(|group| group.money.cost_known_usd).sum();
            all.push((told.answer.iter().map(|group| group.requests).sum::<u64>(), tokens, (known * 1e9).round()));
        }
        prop_assert!(all.iter().all(|one| *one == all[0]), "{:?}", all);
        // Each session has whole what it copied of another one.
        let list = past.list(&Filter::default(), &prices).unwrap().answer;
        prop_assert!(all[0].0 <= list.iter().map(|one| one.requests).sum::<u64>());
    }

    #[test]
    fn nothing_that_was_said_comes_out(plans in prop::collection::vec(plan(), 1..4)) {
        let folder = write(&plans);
        let past = folder.past();
        let (none, filter) = (Prices::default(), Filter::default());
        let mut list = past.list(&filter, &none).unwrap();
        says_nothing(json!([list.answer, list.remarks]), false)?;
        Numbers::default().list(&mut list.answer);
        says_nothing(json!(list.answer), true)?;
        for by in [By::Day, By::Project, By::Model, By::Agent] {
            let mut cost = past.cost(by, &filter, &none, &TimeZone::UTC).unwrap();
            says_nothing(json!([cost.answer, cost.remarks]), false)?;
            Numbers::default().cost(&mut cost.answer);
            says_nothing(json!(cost.answer), true)?;
        }
        for nth in 0..plans.len() {
            let id = format!("s{nth}");
            match past.show(&id, &none) {
                Ok(mut show) => {
                    says_nothing(json!([show.answer, show.remarks]), false)?;
                    Numbers::default().show(&mut show.answer);
                    says_nothing(json!(show.answer), true)?;
                }
                Err(trouble) => says_nothing(json!([trouble.to_string(), format!("{trouble:?}")]), false)?,
            }
            if let Ok(mut both) = past.compare("s0", &id, &none) {
                says_nothing(json!([both.answer, both.remarks]), false)?;
                Numbers::default().compare(&mut both.answer);
                says_nothing(json!(both.answer), true)?;
            }
        }
    }
}
