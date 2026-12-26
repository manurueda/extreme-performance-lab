# Architecture

The lab answers one question: how long does Claude Code take to deliver work that is right, and what makes that shorter without making it worse? We call that time **TVC**, time to verified completion. It goes from the moment when Claude Code gets the task until every check of the task has passed.

```mermaid
flowchart LR
  E["experiments/<br/>what we want to know"] --> B["cc-bench"]
  F["fixtures/<br/>tasks and hidden checks"] --> B
  B -- "starts, and does not steer" --> C["Claude Code"]
  B -- "or in its place" --> S["cc-sim<br/>simulated provider"]
  C -- "stream, hooks, telemetry" --> P["cc-profiler"]
  H["cc-host<br/>the machine"] --> P
  P -- "events.jsonl" --> D["data/runs/"]
  B -- "run.json" --> D
  D --> R["cc-report<br/>answers and dashboard"]
  R --> L["cc-lab<br/>a person decides"]
```

## Rules that hold everywhere

1. **Claude Code is a black box.** Claude decides how many agents to launch, what each one does and when to put it together. No program of ours assigns work to an agent, limits how many there are, or answers in its place. How many there were is something that we observe.
2. **Unknown is an answer.** What cannot be seen from outside is [`Observed::Unknown`](../crates/lab-core/src/observed.rs) with its reason. It is never a zero.
3. **Fast mode is always off**, and model and effort are the same in every arm. A run where something else was seen stays in the records and out of the statistics.
4. **A failure is never a fast run.** Runs that fail, or that do not end in time, are counted and shown next to every time.
5. **Durations come from the monotonic clock.** UTC is for putting things next to each other. Spans that overlap are never added up. [`cc-past`](../crates/cc-past#what-each-number-is) is the exception: the files that it reads only have UTC, and next to the time of a tool by the clock it says what all its calls add up to. The stretches of an agent are added up too, and they only overlap if that clock went back.
6. **Prompts, arguments and results do not outlive their run.** Of each one we keep a size and a fingerprint. While Claude Code runs, the folder of the run has what it prints, and when there is a record that goes, or is encrypted for whoever `lab.toml` says. Three things stay: the work that was delivered, because somebody reviews it; the last line of an error, without what looks like a secret; and what somebody asks to keep, to look for a problem. [What stays of a run](../crates/cc-bench/README.md#what-stays-of-a-run) is the whole list, and where it ends. [`cc-past`](../crates/cc-past#what-comes-out-and-what-does-not) reads the conversations that Claude Code itself keeps, when somebody asks: it takes names, numbers and times from them, keeps nothing and never writes there. Nobody looks inside of traffic that somebody has authenticated, and no program of ours reads a credential.
7. **Nothing of yours changes unless you say so.** The programs measure and propose. What changes a configuration goes through [`cc-lab`](../crates/cc-lab), which wants the approval of a person and can go back.
8. **The queue is for the machine.** `cc-resources` gives turns to builds, memory and shared services. It knows nothing about agents.
9. **Real, simulated and demo numbers are never in the same table.**

## The parts

Libraries are called `lab-*` and programs `cc-*`. Each program is also a library, so that others use it without starting it.

| Part | What it does | May use |
|---|---|---|
| [`lab-core`](../crates/lab-core) | The words that all share: events, measures, experiments, tasks, runs | |
| [`lab-stats`](../crates/lab-stats) | Medians, intervals, designs, decisions, Amdahl. Only arithmetic | |
| [`lab-trace`](../crates/lab-trace) | From events to timelines, agents, critical path and [metrics](metrics.md). Only arithmetic | `lab-stats` |
| [`lab-store`](../crates/lab-store) | The database, encryption and what is deleted when | |
| [`cc-host`](../crates/cc-host) | The machine: processors, memory, heat, energy, priorities | |
| [`cc-cache`](../crates/cc-cache) | Results of commands, by the content of everything that they depend on | |
| [`cc-index`](../crates/cc-index) | One index of the code for each revision, and a comparison with other ways to search | |
| [`cc-disk`](../crates/cc-disk) | Disks, clones and worktrees | |
| [`cc-net`](../crates/cc-net) | DNS, TCP, TLS, HTTP, distance and stability, without any credential | |
| [`cc-term`](../crates/cc-term) | Terminals, shells, multiplexers, and a light renderer | `cc-host` |
| [`cc-remote`](../crates/cc-remote) | Runs tools on other machines, shares the tests, the programs and the libraries of a workspace among them, and says when it is worth it | `cc-cache` |
| [`cc-resources`](../crates/cc-resources) | Turns for builds, one jobserver for all, shared services | `cc-host` |
| [`cc-mcp`](../crates/cc-mcp) | Measures, audits, compares and shares MCP servers, and is one | `cc-index` |
| [`cc-audit`](../crates/cc-audit) | What is installed and configured, where it comes from and what wins | `cc-host`, `cc-mcp` |
| [`cc-sim`](../crates/cc-sim) | A provider that plays a script, for tests that cost nothing and always say the same | |
| [`cc-profiler`](../crates/cc-profiler) | Collects events from the stream, the hooks, the telemetry and the machine | `cc-host` |
| [`cc-prompt`](../crates/cc-prompt) | Variants of instructions: ablation, stable prefixes, blind reviews | `lab-stats` |
| [`cc-bench`](../crates/cc-bench) | Prepares tasks, runs experiments and checks the work | nearly all, and `cc-net` for the distance to the provider around each run |
| [`cc-report`](../crates/cc-report) | Answers, comparisons, regressions, scoreboard and dashboard | `lab-*`, and `cc-prompt` for the reviews that were done |
| [`cc-past`](../crates/cc-past) | Where the time and the money of the sessions that somebody already had went, from what Claude Code leaves on the disk | `cc-report`, to write tables and names |
| [`cc-lab`](../crates/cc-lab) | The register of experiments, approvals, adopting and going back | `lab-*`, `cc-report`, and `cc-prompt` for the same |

Nobody uses what is not in the last column, apart from `lab-core`, which everybody uses. If a part needs another one, it changes here first.

## What goes from one to another

| What | Type | Who writes it | Who reads it |
|---|---|---|---|
| An event | [`Event`](../crates/lab-core/src/event.rs), a line of `events.jsonl` | `cc-profiler`, `cc-bench`, `cc-sim`, the hook of `cc-disk`, and `cc-resources`, whose events `cc-bench` adds to those of the run | `lab-trace` |
| A measure | [`Measure`](../crates/lab-core/src/measure.rs), a line on standard output | Every `probe` command | `cc-bench` |
| An experiment | [`Experiment`](../crates/lab-core/src/experiment.rs), a TOML file | People | `cc-bench`, `cc-report`, `cc-lab` |
| A task | [`Task`](../crates/lab-core/src/task.rs), a folder with `task.toml` | People | `cc-bench` |
| A review | [`Done`](../crates/cc-prompt/src/done.rs), a file in `data/reviews/` | `cc-prompt` | `cc-report`, `cc-lab` |
| A run | [`RunRecord`](../crates/lab-core/src/run.rs), `run.json` | `cc-bench` | `cc-report` |

A program that measures something has a command `probe` that prints `Measure` lines. `cc-bench` starts it like any other, so it does not need to know what it does, and a program that is not ours can join by printing the same.

## How every program behaves

- **Standard output is the answer** and standard error is for whoever watches. With `--json` the answer is JSON, one object for each line.
- **It ends with** 0 if it did what it was asked, 1 if it did and the answer is no (a check fails, two things differ, a limit is passed), 2 if it could not (wrong arguments, a file that is not there), and 130 after Ctrl-C.
- **`--lab FOLDER`**, or the variable `CC_LAB_HOME`, says where [the lab](../crates/lab-core/src/lab.rs) is. Without them it is the nearest folder above with a `lab.toml`.
- **It says what it does not know.** If a tool is not installed, or the system does not allow something without root, that is one line and not a crash, and the rest goes on.
- **It listens only on this computer**, on `127.0.0.1` or on a Unix socket that only its owner can open.
- **It writes only inside the lab**, or where somebody tells it to.

## Layers around it

| Layer | Who |
|---|---|
| What a person sees | A terminal with a shell. `tmux` only for sessions that have to go on |
| Auxiliary services | `cc-resources`, `cc-mcp`, `cc-index`, `cc-cache` |
| Planning, delegating and putting together | Claude Code and its native agents, untouched |
| Where tools run | This Mac. For what can move, other machines (`cc-remote`) |
| Where the model runs | The provider, at standard speed |
| Long-term telemetry | OpenTelemetry Collector, Jaeger, Prometheus and Grafana, in [`deploy/`](../deploy) |
