# lab-trace

Takes the events of one run and says what they mean. It is a library that only does arithmetic: it opens no file and asks nobody.

```rust
let trace = lab_trace::Trace::of(&events); // from any sources, in any order
trace.metrics["tvc_ms"];                   // the names of docs/metrics.md
trace.path.segments;                       // the critical path
trace.agents;                              // who launched whom, and what each one did
trace.view(5_000);                         // for a dashboard: milliseconds from t0, at most 5,000 pieces
```

| Part | What it has |
|---|---|
| `timeline` | Pieces with a beginning, an end, a parent, an agent and a phase. Each end says who told it, or how it was worked out |
| `path` | What the end of the run was waiting for at each instant. Its phases add up to the whole run, to the nanosecond |
| `agents` | The main one first. Life, generation, tools, waits, tokens, and its life by phases |
| `service` | Failures, retries, waits, summaries, and requests that lost what they had in the cache |
| `totals` | Tokens and money, counted once, and what each source said, to compare |
| `programs` | What each program used, Claude Code and all that it started. A name can be private |
| `metrics` | The numbers of [`docs/metrics.md`](../../docs/metrics.md) that come from one run. Each is known, estimated with its method, or unknown with its reason |
| `series` | Agents alive, tokens per second and the machine, in at most 600 steps |
| `notes` | What whoever reads it should know: pieces without an end, sources that do not agree |
| `math` | Spans that overlap: what they cover together, with nothing twice, and the most that there are at once. For whoever has spans that come from somewhere else |

## How it works

**The same thing, seen by several.** Names join first: of the request, of the use of the tool, of the agent, and those that a span has inside. Without a name in common, two are the same if they are of one kind and one agent, nothing that they say is in conflict, and they begin and end less than two seconds apart; the nearest go first. Then the piece says so in `joined`. Each time comes from the source that we believe most about times.

**Without a beginning or an end.** What has no end goes on until the end of its agent, or of the run, and is `Open`. A request or a tool without a beginning takes the end of what its agent did before, and is `Estimated`.

**The critical path** goes back from the end through whatever finished last, into subagents too. Something that nobody saw end cannot have finished last, so it only takes the time where nothing else had finished. If several things go on in one instant, the order of `Phase` decides, and what is more precise goes first: a wait for a permission before the tool that waits.

**Tokens.** The stream has a placeholder where the tokens written should be, so they come from the end of the session, or from the telemetry. A session that says its total several times is counted once.

## What our numbers mean, where the list leaves room

- `cpu_ratio` and `gpu_ratio` are means over the run. `memory_used_bytes`, `swap_used_bytes` and `max_rss_bytes` are the most that there was.
- `max_rss_bytes`, `claude_cpu_ms`, `energy_mj` and the `io_*` are of the processes with the label `claude`. Without them, energy and disks are estimated from the whole machine, and the other two are unknown.
- `programs` has what each program used, by its name and its [kind](../../docs/metrics.md#kinds-of-program). A sample only says which programs have changed, so of the others the one before counts. The kind goes by who started it first, and then by its name, with the lists in [`programs.rs`](src/programs.rs).
- `backoff_ms`, `compaction_ms` and `queue_ms` do not count twice what happens at the same time.
- The wait of a build for its turn is in `phase_tools_ms`, because no compiler runs yet.
- `memory_pressure_worst` and `thermal_worst` are levels, in the order of the system, and 0 is the normal one. `memory_pressure_ratio` and `thermal_ratio` are the share of the time over it: what somebody saw holds until the next look. In the points of the series there is the worst of each step.
- An agent is `native` if it works in the session of whoever launched it, and a `process` if it has a session where nobody else works. If no source says the session, it counts as native, which is what Claude Code does unless it is told otherwise.
- A `p95` needs 20 samples.

## What it cannot know

- Which command is a build, unless the telemetry gives its class or its program, or the build went through `cc-resources`, whose turns `cc-bench` adds to the events when a run ends. If not, it is a tool, and `phase_build_ms` is unknown.
- How many tokens there are in a piece of an answer. `tps_peak_*` shares them by size and is always an estimate, or unknown if the pieces came many at once.
- What a command of Claude Code ended with, unless it failed. No source has a field for it. When a `Bash` or a `PowerShell` fails, the stream and the hooks answer with a text that begins with `Exit code 3`, and from there it is read, always as an estimate. Of one that went well nobody says anything, and it can have ended with something else than 0 that Claude Code takes for good, as `grep` does when it finds nothing. The telemetry never says it. Builds that had a turn of `cc-resources`, and checks, have the real one.
- Whether a rule denied something or nobody was there to say yes, if only the telemetry saw it, and for a part of a command of `Bash` not even with the stream.
- What a subagent does between its tools, if only the stream saw it.
- Which agent a retry was of, when the stream tells it while several work. It goes to the request that was going on.
- Processes are never agents. How many there are says nothing about how many subagents there were.
- What needs more than one run, such as `success_rate` or `goodput_per_h`. Those are of `lab-stats` and `cc-report`.
