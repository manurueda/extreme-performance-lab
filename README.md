# Extreme Performance Lab

**How long does Claude Code take to deliver work that is right, and what makes it faster?**

Not tokens per second, and not how many agents there are: the time from handing over a task until tests that Claude never saw say that it is done. We call it **TVC**, time to verified completion. This is a lab to measure it, to try one change at a time, and to find out whether the change helped or we only wanted it to.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/dashboard-dark.png">
  <img src="docs/images/dashboard-light.png" alt="The dashboard with invented data: the answer with its reasons, the scoreboard with how many runs were accepted, and every single run">
</picture>

<sub>Invented data, as the page itself says. It took 12 minutes in place of 31 and the answer is still *not enough to tell*: ten runs do not show that the work is as good.</sub>

> **Status: the first version, and very young.** Every part is written and tested on Linux, with the real Claude Code against [a provider that we simulate](crates/cc-sim). [What costs nothing is measured on Linux](results/2026-12-github-linux/README.md), and what is only for a Mac was [seen on a virtual one](results/2026-12-github-mac/README.md). With the real model, five tasks say [where the time goes](results/2026-12-real-model/README.md#where-the-time-goes), and two changes have been compared: with [one line in place of a summary](results/2026-12-real-model/README.md#one-line-in-place-of-a-summary) two short ones take 15 % less, and with [agents](results/2026-12-real-model/README.md#asking-for-agents) a large one takes 39 % less, for 1.7 times the money. That they do not fail more often is not shown yet, and [some things only a real Mac can prove](docs/mac.md). [What there is and what is missing](docs/coverage.md), one by one.

## What makes it different

- **It never steers Claude.** How many agents there are, and what each does, is for Claude to decide and for us to count.
- **A failure is never a fast run.** An arm that is faster and fails more is not adopted, however good its median looks.
- **Unknown is an answer.** What cannot be seen from outside says so, with the reason, in place of a zero.
- **What would convince us is written before measuring,** and a person approves before anything of theirs changes.
- **What was said in a run goes with it.** When there is a record, the conversation is deleted, or encrypted if you say for whom, and a size and a fingerprint stay. The work that was delivered stays too. [What stays, and where that ends](crates/cc-bench/README.md#what-stays-of-a-run). Fast mode is always off.

And where the time goes, agent by agent, with the path that the end was waiting for:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/timeline-dark.png">
  <img src="docs/images/timeline-light.png" alt="Invented data: one line for each of 48 agents, what each did at each moment, and the critical path above">
</picture>

## The programs

| | |
|---|---|
| [`cc-bench`](crates/cc-bench) | Runs experiments: tasks with hidden checks, commands, load. Real or simulated |
| [`cc-profiler`](crates/cc-profiler) | What happens inside of a run: the stream, hooks, OpenTelemetry and the machine, in one file |
| [`cc-report`](crates/cc-report) | Answers, comparisons, regressions and the dashboard |
| [`cc-lab`](crates/cc-lab) | The register: who approved what, adopting a change and going back |
| [`cc-past`](crates/cc-past) | Where the time and the money went of the sessions that you have already had, without a word of what was said |
| [`cc-resources`](crates/cc-resources) | Turns for builds, so that many agents do not start 200 compilers |
| [`cc-audit`](crates/cc-audit) | What Claude Code has configured, where it comes from and what wins |
| [`cc-prompt`](crates/cc-prompt) | Takes instructions away one by one, and prepares blind reviews |
| [`cc-mcp`](crates/cc-mcp) | Measures, audits, compares and shares MCP servers, and is one |
| [`cc-index`](crates/cc-index) | One index of the code for each revision, against ripgrep, ast-grep and rust-analyzer |
| [`cc-cache`](crates/cc-cache), [`cc-remote`](crates/cc-remote) | Results that are not worked out twice, and tools on other machines, on one or on several at once |
| [`cc-host`](crates/cc-host), [`cc-disk`](crates/cc-disk), [`cc-net`](crates/cc-net), [`cc-term`](crates/cc-term) | The machine, disks and worktrees, the network, terminals and shells |
| [`cc-sim`](crates/cc-sim) | A provider that plays a script, to test the real Claude Code for nothing |

## The first five minutes

With the version of Rust that [`rust-toolchain.toml`](rust-toolchain.toml) says, on a Mac or on Linux. Nothing here asks a model or costs money:

```console
$ git clone https://github.com/manurueda/extreme-performance-lab && cd extreme-performance-lab
$ cargo build --release && export PATH="$PWD/target/release:$PATH"
$ cc-lab init .                        # this folder is the lab. It only adds what is not there
$ cc-lab doctor                        # what is missing on this computer for each line of research
$ cc-audit claude                      # what Claude Code has configured, and which file wins. It only reads
$ cc-past list                         # your sessions of Claude Code: how long, how much Claude worked, what they cost
$ cc-host sample                       # how the machine is now
$ cc-term probe shells                 # what each shell takes to start
$ cc-report demo                       # invented runs, to see what an answer looks like
$ cc-report experiment EXP-DEMO
$ cc-report dashboard serve            # http://127.0.0.1:8787/, until Ctrl-C
$ cc-report demo --remove --yes        # and without them
```

You can leave `cargo build` out: [the last release](https://github.com/manurueda/extreme-performance-lab/releases/latest) has the programs, for Macs with Apple silicon and for Linux with glibc 2.39 or newer. Unpack its archive and put that folder in the PATH. The tasks and the experiments are only in the repository, so clone it too.

Then an experiment. `plan` says the order, how long it takes at most and whether somebody pays. Without `--spend` nothing that asks the real provider runs:

```console
$ cc-bench plan EXP-0029
$ cc-bench run EXP-0029 --only grep --only "git grep"   # who finds text sooner in this repository. Seconds, and nobody pays
$ cc-report experiment EXP-0029
$ cc-bench plan EXP-0001 --limit-usd 40
```

Whole tasks run Claude Code with everything allowed. Each run has a copy of its task, and a copy is no sandbox, so with the real provider they also want `--without-permissions`. Use a container, a virtual machine or a user of its own, and read [this](experiments/README.md#before-running-one) before.

| Where | What |
|---|---|
| [docs/architecture.md](docs/architecture.md) | The parts, and the rules that hold in all of them |
| [docs/metrics.md](docs/metrics.md) | What each number means |
| [docs/programme.md](docs/programme.md) | In which order we look for speed, and who decides |
| [experiments/](experiments) | What we want to know, written before measuring |
| [results/](results) | What came out, with each run, and what it is not good for |
| [CONTRIBUTING.md](CONTRIBUTING.md) | How to add a probe, an experiment, a task or a result |

## How it is made

In Rust, compiled with [Chispa](https://github.com/manurueda/chispa), and written by Claude Code with many agents at once. Every test runs on GitHub's machines and none on anybody's computer.

## Licence

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), whichever you prefer. This is an independent project. It is not part of Anthropic, nor endorsed by it. Claude and Claude Code are theirs.
