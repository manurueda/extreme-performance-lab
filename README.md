# Extreme Performance Lab

**How long does Claude Code take to deliver work that is right, and what makes it faster?**

> **Status: being built.** The first version is on its way, in the open.

No result is published here yet. [What there is, how sure we are of it and what is missing](docs/coverage.md) is written down, part by part.

## The first five minutes

With the version of Rust that [`rust-toolchain.toml`](rust-toolchain.toml) says, on a Mac or on Linux. Nothing here asks a model or costs money:

```console
$ git clone https://github.com/manurueda/extreme-performance-lab && cd extreme-performance-lab
$ cargo build --release && export PATH="$PWD/target/release:$PATH"
$ cc-lab init .                        # this folder is the lab. It only adds what is not there
$ cc-lab doctor                        # what is missing on this computer for each line of research
$ cc-audit claude                      # what Claude Code has configured, and which file wins. It only reads
$ cc-host sample                       # how the machine is now
$ cc-term probe shells                 # what each shell takes to start
$ cc-report demo                       # invented runs, to see what an answer looks like
$ cc-report experiment EXP-DEMO
$ cc-report dashboard serve            # http://127.0.0.1:8787/, until Ctrl-C
$ cc-report demo --remove --yes        # and without them
```

Then an experiment. `plan` says the order, how long it takes at most and whether somebody pays. Without `--spend` nothing that asks the real provider runs:

```console
$ cc-bench plan EXP-0033
$ cc-bench run EXP-0033                # what it costs to read an answer as it comes. Some minutes, on this computer alone
$ cc-report experiment EXP-0033
$ cc-bench plan EXP-0001 --limit-usd 40
```

Whole tasks run Claude Code with everything allowed. Each run has a copy of its task, and a copy is no sandbox, so with the real provider they also want `--without-permissions`. Use a container, a virtual machine or a user of its own, and read [this](experiments/README.md#before-running-one) before.

| Where | What |
|---|---|
| [docs/architecture.md](docs/architecture.md) | The parts, and the rules that hold in all of them |
| [docs/metrics.md](docs/metrics.md) | What each number means |
| [docs/programme.md](docs/programme.md) | In which order we look for speed, and who decides |
| [experiments/](experiments) | What we want to know, written before measuring |
| [CONTRIBUTING.md](CONTRIBUTING.md) | How to add a probe, an experiment, a task or a result |

## Licence

[MIT](LICENSE-MIT) or [Apache 2.0](LICENSE-APACHE), whichever you prefer. This is an independent project. It is not part of Anthropic, nor endorsed by it. Claude and Claude Code are theirs.
