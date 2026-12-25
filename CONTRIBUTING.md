# Contributing

Results are as welcome as code: a measure from another machine, an experiment that found nothing, a task that shows something new. Read [docs/architecture.md](docs/architecture.md) first. Its rules are not a matter of taste, because the numbers mean nothing without them.

By sending something you agree that it is under [both](LICENSE-MIT) [licences](LICENSE-APACHE) of the project, and to [be kind](CODE_OF_CONDUCT.md).

## Compiling

With plain Cargo, or with [Chispa](https://github.com/manurueda/chispa), that shares what it compiles between worktrees:

```console
$ cargo check --workspace --all-targets
$ chispa check --workspace --all-targets
$ cargo fmt --all
```

The version of Rust is in [`rust-toolchain.toml`](rust-toolchain.toml).

## Testing

Only on GitHub. A test that passes on your computer says something of your computer, and the lab measures computers: what runs next to it is noise.

- A pull request tests everything on Linux, and also lints there what is only for macOS.
- Who can push here has `scripts/try.sh NAME`. It takes what is committed, tests what the change can break, waits and prints what failed.
- `scripts/try.sh NAME+stack` starts [the stack for telemetry](deploy) and checks it, `NAME+release` builds and packs the programs for Linux without publishing them, `NAME+e2e` starts the real Claude Code against [the simulated provider](crates/cc-sim), and `NAME+real` tries `cc-mcp` and `cc-index` with real servers and tools.
- `NAME+measure` measures [what costs nothing](pieces), for hours, and `NAME+look` asks the programs on a Mac what only a Mac can answer, for a person to read. Seldom, both.
- From a fork, turn on Actions in it and start the workflow `rust` by hand on your branch.
- The machines with macOS are few, so nothing asks for one by itself. Before a release, or for what only a Mac can say, a maintainer starts [`mac`](.github/workflows/mac.yml) by hand. Say in the pull request if yours needs it.

A test needs nothing from outside of the machine: no network, no account, no root. It does not sleep to wait for something, it looks until there is an answer or the time is over. It fails if somebody breaks what it is about.

## What a change needs

- Small modules, plain names, and errors that say what somebody can do about them.
- Everything that comes from outside has a limit: how large, how long, how many.
- What cannot be known is said, with its reason. It is not a zero.
- No content of anybody: no prompts, no results, no names of private projects, no paths of your computer. Not in tests either.
- `unsafe` only with a `// SAFETY:` that a reviewer can check.
- If somebody who uses it would notice, a line in [CHANGELOG.md](CHANGELOG.md).
- A new dependency needs a reason, and [a licence that we can take](deny.toml).

`python3 scripts/check_docs.py` says whether the links of the documents lead somewhere and the metrics are on the list. GitHub also types [the first five minutes](scripts/first_minutes.py) of the README, and asks the programs whether they understand [every command](scripts/check_commands.py) that a document or an experiment shows.

## Adding a probe

A probe measures one thing by itself. Any program can be one, in any language, if it prints lines like [`Measure`](crates/lab-core/src/measure.rs):

```json
{"v":1,"probe":"net.tls","labels":{"host":"example.com"},"metrics":{"handshake_ms":{"unit":"ms","samples":[21.4,20.9]}},"failures":{"timeout":1}}
```

1. Look in the table of [the parts](docs/architecture.md#the-parts) for the program that it belongs to, and add it to its command `probe`.
2. Give all the samples, in the order in which they were taken, and not a mean. What went wrong goes in `failures` and not in the numbers.
3. If its metrics are in [docs/metrics.md](docs/metrics.md), they have that name. If not, the README of its crate says what they are. The unit is at the end.
4. Test the arithmetic with an answer that is known, and the reading with input that is damaged.
5. Say in the README what it cannot know.

## Adding an experiment

An experiment is a file in [`experiments/`](experiments) that says what we expect and what would convince us, from before anybody measures. [`Experiment`](crates/lab-core/src/experiment.rs) has every field.

1. Take the next number. Numbers are never used again, not even those of experiments that found nothing.
2. Write the hypothesis with its reason, the baseline, the arms, one main metric, the thresholds, what could go wrong and how to go back.
3. Change one thing. If two things only make sense together, use factors.
4. Say in a comment at the top what it costs to run and what of it is only synthetic.
5. If it runs whole tasks and proposes something, give it a task that is reserved, because nothing is approved without one. If it proposes nothing, its `rollback` begins with `Nothing to undo: it only`.
6. Its `impact` is how much it could take off the time to verified completion. How easy it is does not count.
7. Open a pull request with the file alone. The results come after, in another one, whatever they say.

What is faster in a probe is only a reason to try it with whole tasks. Nothing is adopted for a probe.

## Adding a task

A task is a folder in [`fixtures/`](fixtures) with a [`task.toml`](crates/lab-core/src/task.rs), what is asked, where the work begins, and checks that decide without anybody's opinion.

1. Use code that can be public, at a commit that does not move.
2. Write hidden checks that look at what was asked and not at how it was done. Several right solutions have to pass.
3. Add a reference: a way to do it. The checks fail without it and pass with it.
4. Mark as `critical` what nobody may break, however fast they are.
5. Say whether it is for `development` or `reserved`. Do not look at the runs of a reserved one while you optimise.
6. It needs nothing private and nothing that expires.

Tasks of private projects stay on your computer: `private_fixtures` in [`lab.toml`](crates/lab-core/src/lab.rs).
