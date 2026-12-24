//! What is true of every run, whatever happened in it.

mod common;

use common::*;
use lab_core::event::{Body, ChunkOf, Event, RequestFailed, RequestFinished, SessionFinished, Source, Usage};
use lab_core::run::Outcome;
use lab_trace::{Edge, Trace};
use proptest::prelude::*;
use serde_json::json;

/// What an agent does, one after another.
#[derive(Debug, Clone)]
enum Step {
    /// Nothing that anybody sees.
    Pause(u64),
    /// A request: how long until its first event, and after it.
    Ask(u64, u64),
    /// Tools at the same time.
    Use(Vec<u64>),
    /// Subagents at the same time, and whether it waits for them inside of the tool.
    Launch(Vec<Vec<Step>>, bool),
}

fn step() -> impl Strategy<Value = Step> {
    let simple = prop_oneof![
        (0..500_u64).prop_map(Step::Pause),
        (100..2000_u64, 100..5000_u64).prop_map(|(wait, write)| Step::Ask(wait, write)),
        prop::collection::vec(100..5000_u64, 1..4).prop_map(Step::Use),
    ];
    simple.prop_recursive(2, 24, 4, |inner| {
        let agents = prop::collection::vec(prop::collection::vec(inner, 1..4), 1..4);
        (agents, any::<bool>()).prop_map(|(agents, waits)| Step::Launch(agents, waits))
    })
}

/// What two sources see of the same run.
#[derive(Default)]
struct Script {
    telemetry: Vec<Event>,
    /// The stream and the hooks, a bit later.
    others: Vec<Event>,
    names: u64,
    late: u64,
}

impl Script {
    fn name(&mut self) -> u64 {
        self.names += 1;
        self.names
    }

    fn put(&mut self, who: Option<&str>, telemetry: Vec<Event>, others: Vec<Event>) {
        let whose = |event: Event| match who {
            Some(id) if event.agent_id.is_none() => event.agent(id),
            _ => event,
        };
        self.telemetry.extend(telemetry.into_iter().map(whose));
        self.others.extend(others.into_iter().map(whose));
    }

    /// Plays the steps of one agent and says when it ended.
    fn play(&mut self, who: Option<&str>, mut at: u64, steps: &[Step]) -> u64 {
        let late = self.late;
        for step in steps {
            match step {
                Step::Pause(time) => at += time,
                Step::Ask(wait, write) => {
                    let n = self.name();
                    let end = at + wait + write;
                    let (req, msg) = (format!("req_{n}"), format!("msg_{n}"));
                    self.put(
                        who,
                        vec![llm(&req, (at, end), *wait, [10, *write, 0, 5])],
                        vec![
                            saw(at + wait + late, Source::Cli, Body::RequestFirstEvent).request(&msg),
                            finished(end + late, Source::Cli, &msg, [10, 1, 0, 5]),
                        ],
                    );
                    at = end;
                }
                Step::Use(times) => {
                    for time in times {
                        let id = format!("toolu_{}", self.name());
                        self.put(
                            who,
                            vec![tool(&id, "Read", (at, at + time))],
                            vec![
                                started(at + late, Source::Hook, &id, "Read"),
                                ended(at + time + late, Source::Hook, &id, "Read"),
                                started(at + late, Source::Cli, &id, "Read"),
                                ended(at + time + late, Source::Cli, &id, "Read"),
                            ],
                        );
                    }
                    at += times.iter().max().copied().unwrap_or(0);
                }
                Step::Launch(agents, waits) => {
                    let mut last = at;
                    for steps in agents {
                        let n = self.name();
                        let (id, agent) = (format!("toolu_{n}"), format!("a{n}"));
                        let end = self.play(Some(&agent), at + 20, steps).max(at + 30);
                        let back = if *waits { end + 10 } else { at + 5 };
                        let kind = || Some("Explore".to_owned());
                        let begun = Body::AgentStarted { agent_type: kind(), background: Some(!waits) };
                        let over = Body::AgentFinished {
                            agent_type: kind(),
                            ok: Some(true),
                            duration_ms: Some((end - at - 10) as f64),
                            tool_uses: None,
                            tokens: None,
                        };
                        let begins = agent_started(at + 10 + late, &agent).tool(&id);
                        self.put(
                            who,
                            vec![
                                tool(&id, "Agent", (at, back)),
                                saw(at + 10, Source::Otel, begun).agent(&agent).tool(&id),
                                saw(end, Source::Otel, over).agent(&agent),
                            ],
                            vec![
                                started(at + late, Source::Cli, &id, "Agent"),
                                ended(back + late, Source::Cli, &id, "Agent"),
                                begins,
                                agent_ended(end + late, &agent),
                            ],
                        );
                        last = last.max(end + 10);
                    }
                    at = last;
                }
            }
        }
        at
    }
}

/// A run, the same as two others saw it, and when it ended.
fn script() -> impl Strategy<Value = (Vec<Event>, Vec<Event>)> {
    (prop::collection::vec(step(), 1..6), 0..6_u64).prop_map(|(steps, late)| {
        let mut script = Script { late, ..Script::default() };
        let end = script.play(None, 100, &steps);
        script.telemetry.extend([prompt(), accepted(end + 50)]);
        (script.telemetry, script.others)
    })
}

/// A line that may make no sense next to the others.
fn anything() -> impl Strategy<Value = Event> {
    let source = prop::sample::select(vec![Source::Harness, Source::Cli, Source::Hook, Source::Otel, Source::Sim]);
    let time = || prop::option::of(prop_oneof![0.0..9000.0, Just(f64::NAN), Just(-5.0), Just(1e300)]);
    let tool = || prop::sample::select(vec!["Bash", "Agent", "Read", "mcp__s__t"]).prop_map(str::to_owned);
    let body = prop_oneof![
        Just(Body::PromptSent),
        Just(Body::FirstDelivery),
        Just(Body::RequestFirstEvent),
        Just(Body::RequestStarted { model: None }),
        Just(Body::RunFinished { outcome: Outcome::TimedOut }),
        Just(Body::Unknown),
        (0..100_u64).prop_map(|bytes| Body::StreamChunk { of: ChunkOf::Text, bytes }),
        (time(), time(), any::<u64>(), prop::option::of(0..9_u32)).prop_map(
            |(duration_ms, ttft_ms, output, attempts)| {
                let usage = Usage { input: output, output, cache_read: output, cache_write: 0 };
                Body::RequestFinished(RequestFinished { usage, duration_ms, ttft_ms, attempts, ..Default::default() })
            }
        ),
        (time(), any::<bool>(), prop::option::of(0..9_u32)).prop_map(|(retry_in_ms, last, attempt)| {
            Body::RequestFailed(RequestFailed { status: Some(429), retry_in_ms, last, attempt, ..Default::default() })
        }),
        tool().prop_map(|tool| Body::ToolStarted { tool, mcp_server: None, input: None }),
        (tool(), time()).prop_map(|(tool, duration_ms)| Body::ToolFinished {
            tool,
            ok: None,
            duration_ms,
            output: None,
            exit_code: None,
        }),
        tool().prop_map(|tool| Body::PermissionAsked { tool }),
        (tool(), time()).prop_map(|(tool, waited_ms)| Body::PermissionAnswered {
            tool,
            allowed: true,
            by: None,
            waited_ms
        }),
        Just(Body::AgentStarted { agent_type: None, background: None }),
        time().prop_map(|duration_ms| Body::AgentFinished {
            agent_type: None,
            ok: None,
            duration_ms,
            tool_uses: None,
            tokens: None,
        }),
        Just(Body::HookStarted { hook_event: "Stop".into(), name: None }),
        Just(Body::CompactionStarted { trigger: None }),
        time().prop_map(|duration_ms| Body::CompactionFinished {
            trigger: None,
            tokens_before: None,
            tokens_after: None,
            duration_ms,
            ok: None,
        }),
        Just(Body::CheckStarted { check: "c".into() }),
        Just(Body::CheckFinished { check: "c".into(), passed: true, exit_code: None }),
        (1..3_u64).prop_map(|ticket| Body::BuildQueued { ticket, label: "b".into() }),
        (1..3_u64).prop_map(|ticket| Body::BuildFinished { ticket, label: "b".into(), exit_code: None }),
        any::<u64>().prop_map(|output| {
            let usage = Some(Usage { output, ..Usage::default() });
            Body::SessionFinished(SessionFinished { usage, ..Default::default() })
        }),
        (
            prop::sample::select(vec!["llm_request", "tool", "tool.execution", "tool.blocked_on_user", "hook"]),
            0..4_u8,
            0..4_u8
        )
            .prop_map(|(name, id, above)| {
                let says = json!({"tool_name": "Agent", "ttft_ms": "7", "attempt": 2, "output_tokens": "many"});
                span(name, &id.to_string(), Some(&above.to_string()), (0, 500), says).body
            }),
    ];
    let name = || prop::option::of(prop::sample::select(vec!["toolu_1", "toolu_2", "a", "b", "req_1"]));
    (0..20_000_u64, source, body, [name(), name(), name(), name()]).prop_map(|(at, source, body, names)| {
        let mut event = saw(at, source, body);
        let [agent, parent, request, tool] = names;
        event.agent_id = agent.map(Into::into);
        event.parent_id = parent.map(Into::into);
        event.request_id = request.map(Into::into);
        event.tool_call_id = tool.map(Into::into);
        event
    })
}

proptest! {
    #[test]
    fn the_phases_add_up_and_the_path_has_no_holes((mut events, others) in script()) {
        whole(&Trace::of(&events));
        events.extend(others);
        whole(&Trace::of(&events));
    }

    #[test]
    fn the_order_of_the_lines_does_not_matter(
        (events, shuffled) in script().prop_flat_map(|(mut events, others)| {
            events.extend(others);
            (Just(events.clone()), Just(events).prop_shuffle())
        })
    ) {
        prop_assert_eq!(Trace::of(&events), Trace::of(&shuffled));
    }

    #[test]
    fn whoever_tells_it_again_adds_nothing((mut events, others) in script()) {
        let one = Trace::of(&events);
        events.extend(others);
        let two = Trace::of(&events);
        for name in ["requests", "requests_failed", "retries", "agents", "agents_peak", "output_tokens", "input_tokens", "tvc_ms"] {
            // What nobody knew, somebody can know now. What was known stays as it was.
            if one.metrics[name].is_known() {
                prop_assert_eq!(&one.metrics[name], &two.metrics[name], "{}", name);
            }
        }
        prop_assert_eq!(one.timeline.pieces.len(), two.timeline.pieces.len());
        prop_assert_eq!(&one.path.phases_ns, &two.path.phases_ns);
    }

    #[test]
    fn lines_that_make_no_sense_do_not_break_it(events in prop::collection::vec(anything(), 0..60)) {
        let trace = Trace::of(&events);
        whole(&trace);
        for (place, piece) in trace.timeline.pieces.iter().enumerate() {
            prop_assert!(piece.begin_ns <= piece.end_ns);
            prop_assert!(piece.parent.is_none_or(|p| p < trace.timeline.pieces.len()));
            prop_assert_eq!(piece.parent.is_none(), place == 0);
            prop_assert!(piece.end_is != Edge::Open || piece.end_ns >= piece.begin_ns);
        }
        prop_assert!(trace.metrics.values().filter_map(|v| v.value()).all(|v| v.is_finite()));
        trace.view(10);
    }
}
