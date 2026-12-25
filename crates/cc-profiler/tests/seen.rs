//! What seldom happens, or needs an account, with the real Claude Code: summaries, limits, permissions, agents inside of
//! agents, a provider that says no. What its stream, its hooks and its telemetry say of each one is compared with what
//! `cc-sim` knows.

mod common;

use common::{Play, Played, agents, count, known, play, usages};
use lab_core::event::{Body, Event, Source, Usage};
use lab_trace::{Kind, Piece, ProgramKind, Who};
use std::collections::{BTreeMap, BTreeSet};

/// A summary comes when there is no more room. The provider says how large the conversation is.
const FULL: &str = r#"
[[rule]]
name = "summarise"
expected = true
when = { class = "compaction" }
answer = [{ text = "<analysis>x</analysis><summary>SUMMARY-WORD: two commands ran.</summary>" }]
usage = { input = 600, cache_read = 90000 }
first_event_ms = 400

[[rule]]
name = "one"
expected = true
times = 1
when = { agent = "main", turn = 1 }
answer = [{ tool = "Bash", input = { command = "echo one", description = "a" } }]
usage = { input = 10, cache_write = 40000 }

[[rule]]
name = "two"
expected = true
times = 1
when = { agent = "main", turn = 2 }
answer = [{ tool = "Bash", input = { command = "echo two", description = "b" } }]
usage = { input = 10, cache_read = 40000, cache_write = 56000 }

[[rule]]
name = "end"
expected = true
when = { agent = "main" }
answer = [{ text = "Done." }]
usage = { input = 10, cache_write = 12000 }
"#;

const HINTS: &str = "CLAUDE_CODE_GATEWAY_HINT_HEADERS";

/// Plays it, and looks at what has to be so in all of them: the scenario went as it says, there is nothing that we do not
/// know, and the telemetry and the last word of the session have the tokens that the provider counted, once.
async fn seen(what: Play<'_>, exit_code: i32) -> Option<Played> {
    let played = play(what).await?;
    let Played { finished, events, truth, report, .. } = &played;
    assert!(report.good(), "{report:?}");
    assert_eq!((finished.exit_code, finished.stopped), (Some(exit_code), None));
    let stream = finished.stream.as_ref().unwrap();
    assert_eq!((stream.broken, &stream.unknown), (0, &BTreeMap::new()));
    let real = usages(truth, Source::Sim);
    assert_eq!(usages(events, Source::Otel), real);
    let total: Usage = real.values().copied().sum();
    let last = events.iter().rev().find_map(|event| match (&event.body, event.source) {
        (Body::SessionFinished(session), Source::Cli) => session.usage,
        _ => None,
    });
    assert_eq!(last, Some(total));
    let tokens = ["input_tokens", "output_tokens", "cache_read_tokens", "cache_write_tokens"];
    let said = tokens.map(|name| known(&played.trace, name) as u64);
    assert_eq!(said, [total.input, total.output, total.cache_read, total.cache_write]);
    let written = serde_json::to_string(events).unwrap();
    for private in ["SUMMARY-WORD", "scenario says", "Not this", "forbidden", "INNER"] {
        assert!(!written.contains(private), "{private}");
    }
    Some(played)
}

/// These metrics have these values.
#[track_caller]
fn are(played: &Played, expected: &[(&str, f64)]) {
    for (name, value) in expected {
        assert_eq!(known(&played.trace, name), *value, "{name}");
    }
}

/// How the last turn ended, in our words.
fn reason(played: &Played) -> &str {
    played.finished.stream.as_ref().unwrap().turns.last().unwrap().reason.as_deref().unwrap()
}

fn statuses(played: &Played) -> Vec<(&str, u64)> {
    played.trace.service.statuses.iter().map(|(status, times)| (status.as_str(), *times)).collect()
}

fn failures(events: &[Event], source: Source) -> usize {
    count(events, source, |body| matches!(body, Body::RequestFailed(_)))
}

fn pieces(played: &Played, kind: Kind) -> Vec<&Piece> {
    played.trace.timeline.of(kind).map(|(_, piece)| piece).collect()
}

/// The trigger, the tokens before and after, and whether it went well.
type Summary<'a> = (Option<&'a str>, Option<u64>, Option<u64>, Option<bool>);

/// What this source says of the summaries that ended.
fn summaries(played: &Played, source: Source) -> Vec<Summary<'_>> {
    let of_source = played.events.iter().filter(|event| event.source == source);
    of_source
        .filter_map(|event| match &event.body {
            Body::CompactionFinished { trigger, tokens_before, tokens_after, ok, .. } => {
                Some((trigger.as_deref(), *tokens_before, *tokens_after, *ok))
            }
            _ => None,
        })
        .collect()
}

fn whole<'a>(name: &'a str, scenario: &'a str) -> Play<'a> {
    let mut what =
        Play::new(name, scenario).variable(HINTS, "1").variable("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC", "1");
    what.whole = true;
    what
}

#[tokio::test(flavor = "multi_thread")]
async fn a_conversation_without_room_is_summarised() {
    let what = whole("full", FULL).variable("CLAUDE_CODE_AUTO_COMPACT_WINDOW", "100000");
    let Some(played) = seen(what, 0).await else { return };
    // What the last answer said that there was: 10 + 40000 + 56000 tokens, and 10 written. After it, only an estimate.
    let [(trigger, Some(before), Some(after), ok)] = summaries(&played, Source::Cli)[..] else { panic!() };
    assert_eq!((trigger, ok), (Some("auto"), Some(true)));
    assert!((96_020..97_000).contains(&before) && after < 10_000, "{before} {after}");
    assert_eq!(summaries(&played, Source::Otel), summaries(&played, Source::Cli));
    assert_eq!(summaries(&played, Source::Hook), [(Some("auto"), None, None, Some(true))]);
    // Whoever writes the summary is no agent, whatever a hook says, and what it costs is counted.
    are(&played, &[("compactions", 1.0), ("requests", 4.0), ("requests_failed", 0.0)]);
    are(&played, &[("agents", 0.0), ("agents_peak", 0.0)]);
    let long = known(&played.trace, "compaction_ms");
    assert!((400.0..10_000.0).contains(&long), "{long}");
    assert!((known(&played.trace, "phase_compaction_ms") - long).abs() < 50.0);
    let lost = played.trace.service.cache_lost.value().unwrap();
    assert_eq!(lost.iter().map(|one| one.after_compaction).collect::<Vec<_>>(), [true]);
}

const TOO_LONG: &str = r#"
[[rule]]
name = "summarise"
when = { class = "compaction" }
answer = [{ text = "<summary>SUMMARY-WORD: one command ran.</summary>" }]
usage = { input = 600, cache_read = 40000 }
first_event_ms = 400

[[rule]]
name = "one"
expected = true
times = 1
when = { agent = "main", turn = 1 }
answer = [{ tool = "Bash", input = { command = "echo one", description = "a" } }]
usage = { input = 10, cache_write = 40000 }

[[rule]]
name = "too long"
expected = true
times = 1
when = { agent = "main", turn = 2 }
fail = { http = { status = 400, message = "prompt is too long: 1040010 tokens > 1000000 maximum" } }

[[rule]]
name = "end"
when = { agent = "main" }
answer = [{ text = "Done." }]
usage = { input = 10, cache_write = 12000 }
"#;

#[tokio::test(flavor = "multi_thread")]
async fn a_provider_says_that_there_is_no_room() {
    let Some(played) = seen(whole("too-long", TOO_LONG), 0).await else { return };
    are(&played, &[("compactions", 1.0), ("requests", 4.0), ("requests_failed", 1.0), ("retries", 0.0)]);
    are(&played, &[("agents", 0.0)]);
    assert_eq!(statuses(&played), [("400", 1)]);
}

const TALK: &str = r#"
[[rule]]
name = "summarise"
expected = true
when = { class = "compaction" }
answer = [{ text = "<summary>SUMMARY-WORD: they talked.</summary>" }]
usage = { input = 600, cache_read = 30000 }
first_event_ms = 400

[[rule]]
name = "talk"
expected = true
when = { agent = "main" }
answer = [{ tokens = 40 }]
usage = { input = 10, cache_write = 30000 }
"#;

const SAYS: [&str; 4] = ["Do what the scenario says.", "And more.", "/compact", "And the rest."];

#[tokio::test(flavor = "multi_thread")]
async fn somebody_asks_for_a_summary() {
    let mut what = whole("by-hand", TALK);
    what.says = SAYS.into();
    let Some(played) = seen(what, 0).await else { return };
    // The telemetry has another idea of what there was before this one, so only the stream counts.
    let [(trigger, Some(before), Some(after), ok)] = summaries(&played, Source::Cli)[..] else { panic!() };
    assert_eq!((trigger, ok), (Some("manual"), Some(true)));
    assert!((30_050..31_000).contains(&before) && after < 10_000, "{before} {after}");
    are(&played, &[("compactions", 1.0), ("requests", 4.0), ("agents", 0.0)]);
    assert!(known(&played.trace, "compaction_ms") >= 400.0);
    assert_eq!(played.finished.stream.unwrap().turns.len(), SAYS.len());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_summary_that_fails() {
    let good = "answer = [{ text = \"<summary>SUMMARY-WORD: they talked.</summary>\" }]\n";
    let bad = TALK.replace(good, "fail = { http = { status = 400 } }\n");
    let bad = bad.replace("usage = { input = 600, cache_read = 30000 }\nfirst_event_ms = 400\n", "");
    assert!(bad.contains("status = 400") && !bad.contains("SUMMARY-WORD"));
    let mut what = whole("by-hand-fails", &bad);
    what.says = SAYS.into();
    let Some(played) = seen(what, 0).await else { return };
    for source in [Source::Cli, Source::Otel] {
        assert_eq!(summaries(&played, source).iter().map(|one| one.3).collect::<Vec<_>>(), [Some(false)], "{source:?}");
    }
    assert_eq!(summaries(&played, Source::Hook), []);
    are(&played, &[("compactions", 0.0), ("requests", 4.0), ("requests_failed", 1.0), ("agents", 0.0)]);
    assert!(known(&played.trace, "compaction_ms") > 0.0);
}

/// What is said of the limits of a key, and of those of a subscription.
const LIMITS: &str = r#"
[defaults.headers]
anthropic-ratelimit-requests-limit = "4000"
anthropic-ratelimit-requests-remaining = "1000"
anthropic-ratelimit-requests-reset = "2030-01-01T00:00:00Z"
anthropic-ratelimit-input-tokens-limit = "2000000"
anthropic-ratelimit-input-tokens-remaining = "200000"
anthropic-ratelimit-input-tokens-reset = "2030-01-01T00:00:00Z"
anthropic-ratelimit-unified-status = "allowed_warning"
anthropic-ratelimit-unified-reset = "${soon}"
anthropic-ratelimit-unified-representative-claim = "five_hour"
anthropic-ratelimit-unified-5h-status = "allowed_warning"
anthropic-ratelimit-unified-5h-utilization = "0.91"
anthropic-ratelimit-unified-5h-reset = "${soon}"
anthropic-ratelimit-unified-5h-surpassed-threshold = "0.9"
anthropic-ratelimit-unified-7d-status = "allowed"
anthropic-ratelimit-unified-7d-utilization = "0.42"
anthropic-ratelimit-unified-7d-reset = "${later}"
anthropic-ratelimit-unified-fallback-percentage = "0.5"
anthropic-ratelimit-unified-overage-status = "rejected"
anthropic-ratelimit-unified-overage-disabled-reason = "org_level_disabled"

[[rule]]
name = "one"
expected = true
when = { agent = "main", turn = 1 }
answer = [{ tool = "Bash", input = { command = "echo one", description = "a" } }]

[[rule]]
name = "end"
expected = true
when = { agent = "main" }
answer = [{ text = "Done." }]
"#;

/// As whoever has a subscription, with a word that opens nothing. The proxy that is not there keeps everything here.
fn subscribed(what: Play<'_>) -> Play<'_> {
    what.variable("ANTHROPIC_API_KEY", "")
        .variable("CLAUDE_CODE_OAUTH_TOKEN", cc_sim::key::DUMMY)
        .variable("HTTPS_PROXY", "http://127.0.0.1:9")
        .variable("NO_PROXY", "127.0.0.1,localhost")
}

fn limits(played: &Played) -> Vec<(&str, &str, f64)> {
    let all = played.events.iter().filter_map(|event| match &event.body {
        Body::RateLimit { limit, status, used, .. } => Some((limit.as_deref()?, status.as_deref()?, used.unwrap())),
        _ => None,
    });
    all.collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn limits_of_a_key() {
    let Some(played) = seen(whole("limits-key", LIMITS), 0).await else { return };
    // The provider says it with each answer, and Claude Code tells nobody.
    assert_eq!(limits(&played), []);
    assert_eq!(played.trace.metrics["limit_used_ratio"].value(), None);
}

#[tokio::test(flavor = "multi_thread")]
async fn limits_of_a_subscription() {
    let Some(played) = seen(subscribed(whole("limits-subscription", LIMITS)), 0).await else { return };
    // Two answers say the same, and it only tells what is new.
    assert_eq!(limits(&played), [("five_hour", "allowed_warning", 0.91), ("seven_day", "allowed", 0.42)]);
    are(&played, &[("limit_used_ratio", 0.91), ("throttled", 0.0)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_subscription_that_is_used_up() {
    let full = LIMITS.replace("\"allowed_warning\"", "\"rejected\"").replace("0.91", "1.0").replace(
        "when = { agent = \"main\" }\nanswer = [{ text = \"Done.\" }]",
        "when = { agent = \"main\" }\nfail = { http = { status = 429, retry_after_s = 3600 } }",
    );
    assert!(full.contains("status = 429"));
    let what = subscribed(whole("limits-over", &full)).variable("CLAUDE_CODE_MAX_RETRIES", "2");
    let Some(played) = seen(what, 1).await else { return };
    let line = [("five_hour", "rejected", 1.0), ("seven_day", "allowed", 0.42)];
    assert_eq!(limits(&played), [line, line].concat());
    // Nobody waits an hour to try again, so nothing was tried again for a limit.
    are(&played, &[("limit_used_ratio", 1.0), ("requests_failed", 1.0), ("retries", 0.0), ("throttled", 0.0)]);
    assert_eq!(statuses(&played), [("429", 1)]);
    assert_eq!(reason(&played), "api_error: usage_limit_reached (429)");
}

/// One that is allowed, one that a rule denies, and one for which nobody is there to say yes.
const ASKS: &str = r#"
[[rule]]
name = "ask"
expected = true
when = { agent = "main", turn = 1 }
answer = [
  { tool = "Bash", input = { command = "touch ${dir}/asked", description = "a" } },
  { tool = "Bash", input = { command = "rm ${dir}/forbidden", description = "b" } },
]

[[rule]]
name = "end"
expected = true
when = { agent = "main", turn = 2 }
answer = [{ text = "Done." }]
"#;

const DENY: [&str; 2] = ["--disallowedTools", "Bash(rm:*)"];

/// How the permissions ended, in their order, and how many the session says that were denied.
fn permissions(played: &Played) -> (Vec<Option<bool>>, Option<u64>) {
    let denials = played.events.iter().rev().find_map(|event| match &event.body {
        Body::SessionFinished(session) => session.denials,
        _ => None,
    });
    (pieces(played, Kind::Permission).iter().map(|piece| piece.ok).collect(), denials)
}

/// The tools that hooks were asked about at this moment.
fn asked(played: &Played, moment: &str) -> usize {
    played.hooks.iter().filter(|input| input["hook_event_name"] == moment).count()
}

#[tokio::test(flavor = "multi_thread")]
async fn nobody_allows_it() {
    let mut what = whole("denied", ASKS).arguments(DENY);
    what.mode = "default";
    let Some(played) = seen(what, 0).await else { return };
    assert_eq!(permissions(&played), (vec![Some(false), Some(false)], Some(2)));
    assert_eq!(pieces(&played, Kind::Tool).iter().map(|tool| tool.ok).collect::<Vec<_>>(), [Some(false); 2]);
    for source in [Source::Cli, Source::Otel] {
        // The stream says each one twice: in a line of its own, and with what the tool gave back.
        let of_source = played.events.iter().filter(|event| event.source == source);
        let denied = of_source.filter(|event| matches!(event.body, Body::PermissionAnswered { allowed: false, .. }));
        let tools: BTreeSet<_> = denied.map(|event| event.tool_call_id.clone().unwrap()).collect();
        assert_eq!(tools.len(), 2, "{source:?}");
    }
    // Nobody is asked about what a rule denies, and the hook for denials is not called for either.
    assert_eq!((asked(&played, "PermissionRequest"), asked(&played, "PermissionDenied")), (1, 0));
    assert!(known(&played.trace, "phase_permission_ms") < 1_000.0);
    // Two were denied and one was asked. That of a rule inside of a command is called like one that had to be asked, so
    // both numbers about it say that they are not sure.
    are(&played, &[("permissions_denied", 2.0), ("permissions_asked", 1.0), ("denied_by_nobody", 1.0)]);
    are(&played, &[("denied_by_rule", 0.0), ("denied_by_person", 0.0), ("denied_by_hook", 0.0)]);
    for (name, sure) in [("permissions_denied", true), ("permissions_asked", false), ("denied_by_rule", false)] {
        assert_eq!(played.trace.metrics[name].is_known(), sure, "{name}");
    }
}

const GUARDED: &str = r#"
[[rule]]
name = "work"
expected = true
when = { agent = "main", turn = 1 }
answer = [
  { tool = "Bash", input = { command = "touch ${dir}/fine", description = "a" } },
  { tool = "Bash", input = { command = "touch ${dir}/forbidden", description = "b" } },
  { tool = "Bash", input = { command = "touch ${dir}/clumsy", description = "c" } },
]

[[rule]]
name = "end"
expected = true
when = { agent = "main", turn = 2 }
answer = [{ text = "Done." }]
"#;

#[tokio::test(flavor = "multi_thread")]
async fn a_hook_stops_one_tool_and_fails_with_another() {
    let mut what = whole("guarded", GUARDED);
    what.guards = Some("case \"$(cat)\" in *forbidden*) echo no >&2; exit 2;; *clumsy*) exit 1;; esac");
    let Some(played) = seen(what, 0).await else { return };
    let ends: Vec<_> = pieces(&played, Kind::Tool).iter().map(|tool| tool.ok).collect();
    assert_eq!(ends, [Some(true), Some(false), Some(true)]);
    are(&played, &[("hooks_blocked", 1.0), ("hooks_failed", 1.0), ("tool_errors", 1.0)]);
    let ran = count(&played.events, Source::Otel, |body| matches!(body, Body::HookStarted { .. }));
    are(&played, &[("hooks_run", ran as f64)]);
    are(&played, &[("permissions_asked", 1.0), ("permissions_denied", 1.0), ("denied_by_hook", 1.0)]);
}

const WRITES: &str = r#"
[[rule]]
name = "write"
expected = true
when = { agent = "main", turn = 1 }
answer = [{ tool = "Write", input = { file_path = "${dir}/forbidden", content = "x" } }]

[[rule]]
name = "end"
expected = true
when = { agent = "main", turn = 2 }
answer = [{ text = "Done." }]
"#;

#[tokio::test(flavor = "multi_thread")]
async fn a_rule_denies_a_file() {
    let what = whole("rule-of-files", WRITES).arguments(["--disallowedTools", "Edit(forbidden)"]);
    let Some(played) = seen(what, 0).await else { return };
    assert_eq!(pieces(&played, Kind::Tool).iter().map(|tool| tool.ok).collect::<Vec<_>>(), [Some(false)]);
    are(&played, &[("permissions_asked", 0.0), ("permissions_denied", 1.0), ("denied_by_rule", 1.0)]);
}

const LOOKED_AT: &str = r#"
[[rule]]
name = "work"
expected = true
when = { agent = "main", turn = 1 }
answer = [{ tool = "Bash", input = { command = "curl --version > ${dir}/a", description = "a" } }]

[[rule]]
name = "end"
expected = true
when = { agent = "main", turn = 2 }
answer = [{ text = "Done." }]
"#;

/// With a provider that is not the real one, the mode `auto` has no classifier, and denies whatever needs it.
#[tokio::test(flavor = "multi_thread")]
async fn the_mode_auto_denies_in_the_name_of_its_classifier() {
    let mut what = whole("classifier", LOOKED_AT);
    what.mode = "auto";
    // It ends with an error, that says what nobody could check.
    let Some(played) = seen(what, 1).await else { return };
    assert_eq!(asked(&played, "PermissionDenied"), 1);
    are(&played, &[("permissions_asked", 1.0), ("permissions_denied", 1.0), ("denied_by_classifier", 1.0)]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hook_allows_it_after_a_while() {
    let mut what = whole("hook-allows", ASKS).arguments(DENY);
    what.mode = "default";
    what.decides = Some(
        r#"sleep 1.5; echo '{"hookSpecificOutput":{"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}'"#,
    );
    let Some(played) = seen(what, 0).await else { return };
    assert_eq!(permissions(&played), (vec![Some(true), Some(false)], Some(1)));
    are(&played, &[("permissions_asked", 1.0), ("permissions_denied", 1.0), ("denied_by_hook", 0.0)]);
    let waited = known(&played.trace, "phase_permission_ms");
    assert!((1_500.0..5_000.0).contains(&waited), "{waited}");
    // Nobody says that a hook which decided is over, and it does not go on.
    let hooks = pieces(&played, Kind::Hook);
    let decided = hooks.iter().find(|hook| hook.name == "PermissionRequest").unwrap();
    assert!(decided.end_ns <= pieces(&played, Kind::Permission)[0].end_ns);
    assert!(known(&played.trace, "phase_hooks_ms") < waited);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_tool_of_mcp_says_yes_and_no_after_a_while() {
    let gate = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/gate.py");
    let servers = serde_json::json!({ "mcpServers": { "gate": { "command": "python3", "args": [gate] } } }).to_string();
    let more = ["--mcp-config", &servers, "--strict-mcp-config", "--permission-prompt-tool", "mcp__gate__ask"];
    let mut what = whole("tool-decides", ASKS).arguments(more);
    what.mode = "default";
    let Some(played) = seen(what, 0).await else { return };
    assert_eq!(permissions(&played), (vec![Some(true), Some(false)], Some(1)));
    are(&played, &[("permissions_asked", 2.0), ("permissions_denied", 1.0), ("denied_by_person", 1.0)]);
    let waited = known(&played.trace, "phase_permission_ms");
    assert!((3_000.0..8_000.0).contains(&waited), "{waited}");
    // It counts as a person who decides.
    let by = played.events.iter().filter_map(|event| match &event.body {
        Body::PermissionAnswered { by, allowed, .. } => Some((event.source, by.as_deref().unwrap(), *allowed)),
        _ => None,
    });
    let by: BTreeSet<_> = by.collect();
    for source in [Source::Cli, Source::Otel] {
        assert!(
            by.contains(&(source, "user_temporary", true)) && by.contains(&(source, "user_reject", false)),
            "{by:?}"
        );
    }
    assert_eq!(by.len(), 4, "{by:?}");
    // The server is there from the beginning to the end, and is told from the shells of the tools.
    let programs = &played.trace.programs;
    let of = |kind| programs.iter().filter(move |one| one.kind == kind).filter_map(|one| one.name.as_deref());
    let servers: Vec<_> = of(ProgramKind::Mcp).collect();
    assert!(servers.len() == 1 && servers[0].starts_with("python3"), "{programs:?}");
    assert_eq!(of(ProgramKind::Itself).collect::<Vec<_>>(), ["claude"], "{programs:?}");
    assert!(known(&played.trace, "itself_rss_bytes") > 50e6);
    assert!((1e6..50e6).contains(&known(&played.trace, "mcp_rss_bytes")));
    let all: f64 = programs.iter().filter_map(|one| one.cpu_ms).sum();
    assert!((all - known(&played.trace, "claude_cpu_ms")).abs() < 1.0, "{all}: {programs:?}");
}

const NESTED: &str = r#"
[[rule]]
name = "launch"
expected = true
when = { agent = "main", turn = 1 }
answer = [{ tool = "Agent", input = { description = "x", prompt = "OUTER", subagent_type = "general-purpose", run_in_background = false } }]

[[rule]]
name = "the inner one works"
expected = true
when = { agent = "sub", prompt = "INNER", turn = 1 }
answer = [{ tool = "Bash", input = { command = "sleep 0.3", description = "a" } }]
usage = { input = 7, cache_write = 700 }
first_event_ms = 200

[[rule]]
name = "the inner one ends"
expected = true
when = { agent = "sub", prompt = "INNER" }
answer = [{ tokens = 30 }]
usage = { input = 8, cache_read = 700 }

[[rule]]
name = "the outer one launches"
expected = true
when = { agent = "sub", prompt = "OUTER", turn = 1, has_tool = "Agent" }
answer = [{ tool = "Agent", input = { description = "y", prompt = "INNER", subagent_type = "general-purpose", run_in_background = false } }]
usage = { input = 9, cache_write = 900 }

[[rule]]
name = "the outer one ends"
expected = true
when = { agent = "sub", prompt = "OUTER" }
answer = [{ tokens = 20 }]
usage = { input = 10, cache_read = 900 }

[[rule]]
name = "end"
expected = true
when = { agent = "main", turn = 2 }
answer = [{ text = "Done." }]
"#;

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_inside_of_an_agent() {
    let Some(played) = seen(whole("nested", NESTED), 0).await else { return };
    let real = agents(&played.truth, Source::Sim);
    assert_eq!(real.len(), 2);
    for source in [Source::Cli, Source::Otel, Source::Hook] {
        assert_eq!(agents(&played.events, source), real, "{source:?}");
    }
    are(&played, &[("agents", 2.0), ("agents_peak", 2.0), ("requests", 6.0)]);
    let [main, outer, inner] = &played.trace.agents[..] else { panic!("{:?}", played.trace.agents) };
    assert_eq!((main.requests, outer.requests, inner.requests), (2, 2, 2));
    assert_eq!((&outer.parent, outer.depth), (&Some(Who::Main), 1));
    assert_eq!((&inner.parent, inner.depth), (&Some(outer.who.clone()), 2));
    assert!(outer.life_ns.0 <= inner.life_ns.0 && inner.life_ns.1 <= outer.life_ns.1);
    assert!(known(&played.trace, "parent_wait_ms") >= 500.0);
}

const UNLUCKY: &str = r#"
[[rule]]
name = "launch the broken one"
expected = true
when = { agent = "main", turn = 1 }
answer = [{ tool = "Agent", input = { description = "x", prompt = "BROKEN", subagent_type = "general-purpose", run_in_background = false } }]

[[rule]]
name = "it breaks"
expected = true
when = { agent = "sub", prompt = "BROKEN" }
fail = { http = { status = 400 } }

[[rule]]
name = "launch the slow one"
expected = true
when = { agent = "main", turn = 2 }
answer = [{ tool = "Agent", input = { description = "y", prompt = "SLOW", subagent_type = "general-purpose", run_in_background = true } }]

[[rule]]
name = "it takes its time"
expected = true
when = { agent = "sub", prompt = "SLOW" }
answer = [{ tokens = 30 }]
first_event_ms = 60000

[[rule]]
name = "wait a little"
expected = true
when = { agent = "main", turn = 3 }
answer = [{ tool = "TaskStop", input = { task_id = { "$find" = "agentId: ([A-Za-z0-9_-]+)" } } }]
first_event_ms = 1500

[[rule]]
name = "end"
expected = true
when = { agent = "main" }
answer = [{ text = "Done." }]
"#;

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_that_fails_and_one_that_is_stopped() {
    let Some(played) = seen(whole("unlucky", UNLUCKY), 0).await else { return };
    are(&played, &[("agents", 2.0), ("agents_peak", 1.0), ("requests_failed", 1.0)]);
    let lives = pieces(&played, Kind::Agent);
    assert_eq!(lives.iter().map(|life| (life.ok, life.end_is.said())).collect::<Vec<_>>(), [(Some(false), true); 2]);
    let parents: Vec<_> = played.trace.agents[1..].iter().map(|one| (one.parent.clone(), one.background)).collect();
    assert_eq!(parents, [(Some(Who::Main), Some(false)), (Some(Who::Main), Some(true))]);
    // No hook says that either has ended. The stream does.
    let ends = |source| count(&played.events, source, |body| matches!(body, Body::AgentFinished { .. }));
    assert_eq!((ends(Source::Cli), ends(Source::Hook)), (2, 0));
    // And nobody tells of what the second one was asking when it was stopped.
    let provider = count(&played.truth, Source::Sim, |body| matches!(body, Body::RequestStarted { .. }));
    assert_eq!(known(&played.trace, "requests"), 5.0);
    assert!(provider > 5, "{provider}");
}

/// It works, and then the provider says no and goes on saying it.
fn says_no(fail: &str) -> String {
    format!(
        r#"
[[rule]]
name = "one"
expected = true
when = {{ agent = "main", turn = 1 }}
answer = [{{ tool = "Bash", input = {{ command = "echo one", description = "a" }} }}]

[[rule]]
name = "no"
expected = true
when = {{ agent = "main" }}
{fail}
"#
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn a_provider_that_says_no() {
    // How it ends, how often the provider said no, and how often Claude Code says that it tried again. A 400 it sends again
    // three times, each time with less in it, and tells nobody.
    for (name, fail, ends, times, retries) in [
        ("400", "fail = { http = { status = 400 } }", "unknown (400)", 4, 0_u32),
        (
            "401",
            "fail = { http = { status = 401, message = \"invalid x-api-key\" } }",
            "authentication_failed (401)",
            3,
            2,
        ),
        ("529", "fail = { http = { status = 529 } }", "server_error (529)", 3, 2),
        ("cut", "fail = \"refuse\"", "connection_failed", 3, 2),
    ] {
        let (folder, scenario) = (format!("no-{name}"), says_no(fail));
        let what = whole(&folder, &scenario).variable("CLAUDE_CODE_MAX_RETRIES", "2");
        let Some(played) = seen(what, 1).await else { return };
        assert_eq!(reason(&played), format!("api_error: {ends}"));
        assert_eq!(failures(&played.truth, Source::Sim), times, "{name}");
        are(&played, &[("requests", 2.0), ("requests_failed", 1.0), ("retries", f64::from(retries))]);
        are(&played, &[("throttled", if name == "529" { 2.0 } else { 0.0 })]);
        let status = if name == "cut" { "none" } else { name };
        assert_eq!(statuses(&played), [(status, 1 + u64::from(retries))]);
        assert_eq!(known(&played.trace, "backoff_ms") > 0.0, retries > 0, "{name}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_model_that_refuses() {
    let refusal = r#"answer = [{ tokens = 12 }]
stop_reason = "refusal"
stop_details = { type = "refusal", category = "cyber", explanation = "Not this." }"#;
    let Some(played) = seen(whole("refusal", &says_no(refusal)), 1).await else { return };
    assert_eq!(reason(&played), "api_error: refusal");
    // It goes on once, then another model does, and each one answered: a refusal is no request that failed.
    are(&played, &[("requests", 4.0), ("requests_failed", 0.0), ("retries", 0.0)]);
    assert_eq!((statuses(&played), failures(&played.truth, Source::Sim)), (vec![], 0));
    let last = played.trace.timeline.requests.last().unwrap();
    assert_eq!(last.model.as_deref(), Some("claude-opus-4-8"));
    let changed = |body: &Body| matches!(body, Body::Note { text } if text.contains("goes on in its place"));
    assert_eq!(count(&played.events, Source::Cli, changed), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_answer_without_room_for_its_end() {
    let short = "times = 1\nanswer = [{ tokens = 50 }]\nstop_reason = \"max_tokens\"";
    let once = format!("{}\n[[rule]]\nname = \"end\"\nanswer = [{{ text = \"Done.\" }}]", says_no(short));
    let Some(played) = seen(whole("max-tokens-once", &once), 0).await else { return };
    // It asks for the rest by itself.
    assert_eq!(reason(&played), "completed");
    are(&played, &[("requests", 3.0), ("requests_failed", 0.0)]);
    let short =
        |body: &Body| matches!(body, Body::RequestFinished(one) if one.stop_reason.as_deref() == Some("max_tokens"));
    assert_eq!(count(&played.events, Source::Cli, short), 1);
    let always = says_no("answer = [{ tokens = 50 }]\nstop_reason = \"max_tokens\"");
    let Some(played) = seen(whole("max-tokens", &always), 1).await else { return };
    // Three times, and then it is an error of the turn.
    assert_eq!(reason(&played), "api_error: max_output_tokens");
    are(&played, &[("requests", 5.0), ("requests_failed", 0.0), ("retries", 0.0)]);
    assert_eq!(count(&played.events, Source::Cli, short), 4);
}
