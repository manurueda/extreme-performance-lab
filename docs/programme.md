# The programme

Everything here has one purpose: that Claude Code delivers work that is right in less time, with the same model, the same effort and its own way of organising itself. Not more tokens, and not more agents. This is the order in which we look for it, what each phase has to show before it counts as finished, and who decides.

`cc-lab status` says how far each phase is and what is missing. Phases overlap. The lines of research inside of the second one can all go at the same time.

## Phase 0: measure

Nothing is improved until there are numbers that can be compared.

| Finished when | It is shown by |
|---|---|
| We know what is installed and configured, and which file wins | `cc-audit claude`, and `cc-audit export` to keep it |
| We know the machine, and each run says where it was | `cc-host environment` |
| Each task fails without the work and passes with its reference | `cc-bench check` |
| The arithmetic is right where the answer is known | The tests against [`cc-sim`](../crates/cc-sim), on GitHub |
| There is a baseline of the standard installation, and of the one of today | [EXP-0001](../experiments/EXP-0001.toml) |
| We know what measuring costs | [EXP-0020](../experiments/EXP-0020.toml) |

## Phase 1: look for it, in every line at once

Each line has its questions in [`experiments/`](../experiments). The order is how much it could take off the whole time, and it is worked out and not felt: with a part `f` of the critical path that gets `s` times faster, the whole gets `1 / ((1 - f) + f / s)` times faster. A part of 5% can never give more than 5%, however hard somebody works on it.

| Line | What it looks at |
|---|---|
| `hardware` | Priorities, memory, heat, energy |
| `terminal` | Terminals, shells, multiplexers |
| `runtime` | How Claude Code starts, its hooks, sessions |
| `network` | The way to the service. See [network.md](network.md) |
| `tokens` | Context, and the cache of prompts. See [caching.md](caching.md) |
| `mcp` | Servers of MCP and of languages |
| `filesystem` | Clones, worktrees, indexing |
| `build` | Compiling and testing |
| `distributed` | More runs, and more machines |
| `observability` | What we measure with, and the quality of the work |
| `prompts`, `configuration`, `tools` | Instructions, settings, and the tools that Claude has |

**Finished when** each line has its baseline, and an answer for the questions that could matter. An answer can be that there is nothing to win. `cc-report` gives it, with the interval, the runs that failed and about how many blocks are missing if it is not sure, and `cc-report limits` says the most that is left in each phase.

## Phase 2: build what is missing

Only where phase 1 shows that a part is on the critical path, and that nothing that exists is enough: a light renderer, a server that stays, one index for all, a cache of builds, tools on other machines.

**Finished when** the piece is compared with what it replaces, answers the same in every case that its tests have, and makes **whole tasks** faster. A piece that only wins on its own bench stays as an experiment.

[EXP-0019](../experiments/EXP-0019.toml) and [EXP-0052](../experiments/EXP-0052.toml) to [EXP-0055](../experiments/EXP-0055.toml) ask that of our own pieces: results that are shared, turns for builds, less to read, an index and warm worktrees. The first two are also about what several sessions do to each other on one machine.

## Phase 3: put it together

| Finished when | It is shown by |
|---|---|
| What wins alone also wins with the others | [A design with every combination](../experiments/EXP-0017.toml) |
| It wins too in tasks that nobody looked at | `cc-bench run EXP --reserved`, once. Every experiment of whole tasks that proposes something has at least one |
| Nothing got worse, and nothing critical fails | [B12](../suites/B12.toml) |
| Somebody else gets the same | `cc-lab reproduced EXP`, with runs from another computer or by another person |
| It can go back, and somebody has tried it | `cc-lab rollback EXP` |
| A person has said yes | `cc-lab approve EXP`, that writes it into `decisions/`, in Git |

## Phase 4: go on

It never finishes. `cc-audit diff` says what changed between two inventories. The baseline runs again when Claude Code, macOS, the model or a tool changes, because any of them can undo an improvement or make it unnecessary. [`suites/`](../suites) is what runs. What got worse is a problem like any other, and an experiment that found nothing stays where it is, so that nobody does it again without knowing.

## Who decides

| Who | What |
|---|---|
| Whoever proposes | Writes the experiment, with its thresholds, before measuring |
| Somebody else | Does it again, from the same files |
| Those who are in `approvers`, in [`lab.toml`](../crates/lab-core/src/lab.rs) | See the change, the numbers, the risks and the way back, and say yes or no, with `cc-lab approve` or `cc-lab reject` |
| Claude Code | How many agents, which ones and for what. Nobody here does that for it |

No program adopts anything by itself, and no agent may approve in the place of a person. [What stops it, and what does not](../crates/cc-lab/README.md#what-this-protects-from-and-what-not), is written down. What touches security, the network or the configuration of a whole computer needs a yes of its own: `cc-lab approve` says what it is and asks for each, and `cc-lab adopt` puts nothing in place that nobody said yes to. The same goes for [what nobody has looked at](../crates/cc-lab/README.md#what-nobody-has-looked-at): a change that no critical check saw, and one that was not measured together with what is in place already.

The criterion is always the same: whole tasks are faster by at least what was written before, with the whole interval beyond it; the quality is not worse by more than what was written before; no critical check fails; and an accepted task does not cost more than what was written before. Tokens per second, or a bench of one piece, never decide.
