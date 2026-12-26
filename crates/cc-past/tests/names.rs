//! A number in the place of each name.

mod common;

use cc_past::json::{AtOnce, By, ByAgent, ByRound, ByTool, Cost, Group, Listed, PathPiece, Shown, Utc};
use cc_past::model::{Tokens, Unread, Which};
use cc_past::names::Numbers;
use common::{shown, tells};
use std::io::ErrorKind;

/// What nobody may see, with something behind to tell one from another. It is not one of the numbers that anybody gets.
fn secret(what: &str) -> String {
    format!("zq7-{what}")
}

fn cost(model: &str) -> Cost {
    Cost { cost_usd: None, cost_known_usd: 1.5, no_price: vec![model.to_owned()], no_tokens: 0 }
}

fn files() -> Vec<Unread> {
    let file = |what| Unread { session: secret("session"), what, why: ErrorKind::PermissionDenied };
    vec![
        file(Which::Main),
        file(Which::Agent(secret("agent"))),
        file(Which::Agents),
        file(Which::NameOf(secret("another agent"))),
    ]
}

/// Every text of it is a name. No field is left to its default: whoever adds one has to say here what becomes of it.
fn listed(project: &str) -> Listed {
    Listed {
        session: secret("session"),
        project: Some(secret(project)),
        started: Utc(0),
        ended: Utc(10),
        elapsed_ms: 10,
        working_ms: 10,
        waiting_ms: 0,
        rounds: 1,
        agents: 1,
        most_at_once: 2,
        requests: 3,
        tokens: Tokens::default(),
        cost: cost(&secret("model")),
        broken_lines: 0,
        unread: files(),
    }
}

fn inside() -> Shown {
    let agent = |number: usize, id: String, parent: Option<String>| ByAgent {
        agent: id,
        number,
        name: Some(secret("name")),
        kind: Some(secret("type")),
        parent,
        background: None,
        effort: Some(secret("effort")),
        models: vec![secret("model"), secret("another model")],
        started: None,
        ended: None,
        stretches: 1,
        working_ms: 5,
        path_ms: 5,
        requests: 1,
        tokens: Tokens::default(),
        cost: cost(&secret("another model")),
        unread: false,
        tools: 1,
        spans: vec![(0, 5)],
    };
    let tool = |tool: String| ByTool { tool, calls: 1, failed: 0, unfinished: 0, total_ms: 1, longest_ms: 1 };
    let piece = |agent: String| PathPiece { agent, started: Utc(0), ms: 5 };
    Shown {
        whole: listed("project"),
        by_round: vec![ByRound {
            n: 1,
            started: Utc(0),
            ended: Utc(10),
            working_ms: 10,
            waiting_ms: 0,
            requests: 3,
            cost: cost(&secret("model of a round")),
        }],
        by_agent: vec![
            agent(0, "main".to_owned(), None),
            agent(1, secret("agent"), Some("main".to_owned())),
            agent(2, "a1b2c3".to_owned(), Some(secret("agent"))),
            agent(3, secret("another agent"), Some(secret("one without a file"))),
        ],
        by_tool: ["", "mcp__", "Tool "].map(|kind| tool(kind.to_owned() + &secret("tool"))).into(),
        at_once: AtOnce { most: 1, ms: [(0, 0), (1, 10)].into() },
        path: ["main".to_owned(), secret("agent"), "a1b2c3".to_owned(), secret("another agent")].map(piece).into(),
    }
}

fn group(by: By, key: Option<&str>) -> Group {
    Group {
        by,
        key: key.map(str::to_owned),
        sessions: 1,
        requests: 1,
        tokens: Tokens::default(),
        cost: Cost::default(),
        unread: Vec::new(),
    }
}

/// The keys of some groups, when their names are gone.
fn keys(numbers: &mut Numbers, by: By, some: &[Option<&str>]) -> Vec<Option<String>> {
    let mut groups: Vec<Group> = some.iter().map(|key| group(by, *key)).collect();
    numbers.groups(&mut groups);
    groups.into_iter().map(|one| one.key).collect()
}

fn said(some: &[&str]) -> Vec<Option<String>> {
    some.iter().map(|one| Some((*one).to_owned())).collect()
}

#[test]
fn without_names_each_one_is_a_number() {
    let before = shown();
    let mut one = before.clone();
    Numbers::of(vec!["garden".to_owned(), "shop".to_owned()]).shown(&mut one);
    assert_eq!(one.whole.project.as_deref(), Some("2"));
    // The number is the one that they have in the drawing. One without a name has it too, and the main one is `main`.
    let names: Vec<Option<&str>> = one.by_agent.iter().map(|one| one.name.as_deref()).collect();
    assert_eq!(names, [None, Some("1"), Some("2"), Some("3"), Some("4")]);
    let kinds: Vec<Option<&str>> = one.by_agent.iter().map(|one| one.kind.as_deref()).collect();
    assert_eq!(kinds, [Some("main"), Some("Explore"), Some("own type 1"), Some("general-purpose"), None]);
    let tools: Vec<&str> = one.by_tool.iter().map(|one| one.tool.as_str()).collect();
    assert_eq!(tools, ["Agent", "Bash", "MCP tool 1", "Read"]);

    // The rest is as it was: ids that are only an id, efforts, models and every number.
    let mut again = one.clone();
    again.whole.project.clone_from(&before.whole.project);
    for (after, before) in again.by_agent.iter_mut().zip(&before.by_agent) {
        after.name.clone_from(&before.name);
        after.kind.clone_from(&before.kind);
    }
    again.by_tool[2].tool.clone_from(&before.by_tool[2].tool);
    assert_eq!(again, before);
}

#[test]
fn without_names_nothing_says_them() {
    // Everything that they have, also what JSON leaves out.
    let all = |one: &dyn std::fmt::Debug| format!("{one:?}");
    assert!(tells(&all(&inside())));

    let mut numbers = Numbers::of(vec![secret("project")]);
    let mut one = inside();
    numbers.shown(&mut one);
    assert!(!tells(&all(&one)), "{one:#?}");
    assert!(!tells(&serde_json::to_string(&one).unwrap()));

    let mut one = listed("a project that nobody knew");
    numbers.listed(&mut one);
    assert!(!tells(&all(&one)), "{one:#?}");

    let mut groups: Vec<Group> = [By::Project, By::Model, By::Agent]
        .map(|by| Group { cost: cost(&secret("model")), unread: files(), ..group(by, Some(&secret("key"))) })
        .into();
    numbers.groups(&mut groups);
    assert!(!tells(&all(&groups)), "{groups:#?}");

    let mut total = cost(&secret("model"));
    numbers.cost(&mut total);
    assert!(!tells(&all(&total)), "{total:?}");
    let mut files = files();
    numbers.unread(&mut files);
    assert!(!tells(&all(&files)), "{files:?}");
}

#[test]
fn a_number_stays_whatever_the_filters_say() {
    let mut numbers = Numbers::of(["garden", "shop", "weather"].map(str::to_owned).into());
    let mut of = |project: &str| {
        let mut one = Listed { session: "5f3c".to_owned(), project: Some(project.to_owned()), ..Listed::default() };
        numbers.listed(&mut one);
        one.project.unwrap()
    };
    // In a list that has only the last one, it is still the third.
    assert_eq!([of("weather"), of("garden"), of("weather"), of("shop")], ["3", "1", "3", "2"]);
    // And in the money too, where they go by what they cost.
    assert_eq!(
        keys(&mut numbers, By::Project, &[Some("shop"), None, Some("garden")]),
        [Some("2".to_owned()), None, Some("1".to_owned())]
    );
    // One that is twice among them does not take two numbers.
    let mut twice = Numbers::of(["shop", "shop", "garden"].map(str::to_owned).into());
    assert_eq!(keys(&mut twice, By::Project, &[Some("garden"), Some("new"), Some("shop")]), said(&["2", "3", "1"]));
}

#[test]
fn a_name_that_nobody_knew_gets_a_number_too() {
    let mut numbers = Numbers::of(vec!["shop".to_owned()]);
    assert_eq!(keys(&mut numbers, By::Project, &[Some("new"), Some("shop"), Some("newer")]), said(&["2", "1", "3"]));
    // And keeps it.
    assert_eq!(keys(&mut numbers, By::Project, &[Some("newer"), Some("new")]), said(&["3", "2"]));
    // One without a project has none here either.
    let mut one = Listed::default();
    numbers.listed(&mut one);
    assert_eq!(one.project, None);
}

#[test]
fn an_id_with_a_name_in_it_is_the_number_of_its_agent_everywhere() {
    let mut one = inside();
    Numbers::default().shown(&mut one);
    let ids: Vec<&str> = one.by_agent.iter().map(|one| one.agent.as_str()).collect();
    assert_eq!(ids, ["main", "agent-1", "a1b2c3", "agent-3"]);
    // Who launched whom and whom the end waited for can still be followed. One that is not among them gets a new number.
    let parents: Vec<Option<&str>> = one.by_agent.iter().map(|one| one.parent.as_deref()).collect();
    assert_eq!(parents, [None, Some("main"), Some("agent-1"), Some("agent-4")]);
    let path: Vec<&str> = one.path.iter().map(|one| one.agent.as_str()).collect();
    assert_eq!(path, ["main", "agent-1", "a1b2c3", "agent-3"]);

    // Of a file that cannot be read it is enough to know that there is one. An id that is only an id can be said.
    let file = |what| Unread { session: "5f3c2a1b-7c1d".to_owned(), what, why: ErrorKind::PermissionDenied };
    let named = |id: &str| [file(Which::Agent(id.to_owned())), file(Which::NameOf(id.to_owned()))];
    let mut files = [named("a1b2c3"), named("checkout-fixer-0123abcd")].concat();
    Numbers::default().unread(&mut files);
    assert_eq!(files, [named("a1b2c3"), named("")].concat());
}

#[test]
fn a_session_called_by_somebody_is_a_number_too() {
    let mut numbers = Numbers::default();
    let mut of = |id: &str| {
        let mut one = Listed { session: id.to_owned(), ..Listed::default() };
        numbers.listed(&mut one);
        one.session
    };
    let own = "5f3c2a1b-7c1d-4e0a-9b1e-2d3c4b5a6f70";
    assert_eq!([of(own), of("shop-before"), of("shop-after"), of("shop-before")], [own, "own-1", "own-2", "own-1"]);
}

#[test]
fn what_claude_code_brings_keeps_its_name() {
    let mut numbers = Numbers::default();
    let kinds = ["main", "general-purpose", "Explore", "Plan", "claude-code-guide", "statusline-setup", "fork"];
    assert_eq!(keys(&mut numbers, By::Agent, &kinds.map(Some)), said(&kinds));
    assert_eq!(
        keys(&mut numbers, By::Agent, &[Some("shop-tester"), None, Some("explore"), Some("shop-tester")]),
        [Some("own type 1".to_owned()), None, Some("own type 2".to_owned()), Some("own type 1".to_owned())]
    );
    let models = [
        "claude-opus-5-6",
        "claude-sonnet-4-5-20250929",
        "claude-opus-5-6[1m]",
        "claude-haiku-4-5@20251001",
        "us.anthropic.claude-opus-5-6-v1:0",
        "anthropic.claude-opus-5-6-v1:0",
        "unknown",
    ];
    assert_eq!(keys(&mut numbers, By::Model, &models.map(Some)), said(&models));
    // Whoever has a model of their own, or one behind an address of their own, has called it something.
    let own =
        ["shop-llm-7b", "arn:aws:bedrock:us-east-1:012345678901:shop", "shop.anthropic.claude-opus-5-6", "shop-llm-7b"];
    let numbered = said(&["own model 1", "own model 2", "own model 3", "own model 1"]);
    assert_eq!(keys(&mut numbers, By::Model, &own.map(Some)), numbered);
    assert_eq!(keys(&mut numbers, By::Day, &[Some("2026-12-01")]), said(&["2026-12-01"]));

    // Each tool by what it is, in the order in which it comes, and one number for each name.
    let tool = |tool: &str| ByTool { tool: tool.to_owned(), ..ByTool::default() };
    let some = ["Bash", "mcp__shop__pay", "ListMcpResourcesTool", "mcp__shop__send", "shop_deploy", "unknown"];
    let mut one = Shown { by_tool: some.map(tool).into(), ..Shown::default() };
    numbers.shown(&mut one);
    let tools: Vec<&str> = one.by_tool.iter().map(|one| one.tool.as_str()).collect();
    assert_eq!(tools, ["Bash", "MCP tool 1", "ListMcpResourcesTool", "MCP tool 2", "own tool 1", "unknown"]);

    let agent = |effort: &str| ByAgent { effort: Some(effort.to_owned()), ..ByAgent::default() };
    let mut one = Shown { by_agent: ["low", "xhigh", "shop"].map(agent).into(), ..Shown::default() };
    numbers.shown(&mut one);
    let efforts: Vec<&str> = one.by_agent.iter().map(|one| one.effort.as_deref().unwrap()).collect();
    assert_eq!(efforts, ["low", "xhigh", "own effort 1"]);
}
