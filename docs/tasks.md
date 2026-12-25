# Tasks

A task is a piece of work for Claude Code and the checks that decide whether it is done. The lab is as good as its tasks: if a check accepts work that is not right, everything that we measure with it is wrong.

## What there is

| Task | What it is | Size | Split |
|---|---|---|---|
| [`EP-01`](../fixtures/EP-01) | Transactions in a key-value store, across its modules | Medium | Development |
| [`EP-02`](../fixtures/EP-02) | Another architecture for a library, without breaking who uses it | Medium | Reserved |
| [`EP-03`](../fixtures/EP-03) | Ten independent bugs, told by the people who suffer them | Medium | Development |
| [`EP-04`](../fixtures/EP-04) | A program from its requirements: command line and local HTTP | Large | Reserved |
| [`EP-05`](../fixtures/EP-05) | A decision with sources that contradict each other | Medium | Development |
| [`EP-06`](../fixtures/EP-06) | Research in an archive behind an MCP server | Large | Reserved |
| [`EP-07`](../fixtures/EP-07) | Make a program faster, with its work counted | Medium | Development |
| [`EP-08`](../fixtures/EP-08) | One change across three repositories, with old and new versions together | Medium | Reserved |
| [`EP-09`](../fixtures/EP-09) | A long job that has to survive being interrupted | Large | Development |
| [`EP-10`](../fixtures/EP-10) | Forty independent jobs with one interface | Large | Development |
| [`examples/dardo`](../fixtures/examples/dardo) | A small bug in a real, public repository | Small | Development |
| [`examples/dardo-questions`](../fixtures/examples/dardo-questions) | Six questions about that same program, whose answers go through several of its crates | Small | Development |
| [`examples/video`](../fixtures/examples/video) | Video that looks worse since somebody made it faster, with its quality and its work measured | Medium | Development |

The README of each one says what it measures, and how somebody could cheat.

## A task is a folder

```
EP-07/
  task.toml         what it is, where it begins, how it is checked
  prompt.md         what is asked
  start/            where the work begins
  hidden/           what the checks need, and Claude Code never sees
  reference.patch   a way to do it
  wrong/            ways that look right and are not
  README.md         what it measures, and how somebody could cheat
```

What `task.toml` can say is in [`task.rs`](../crates/lab-core/src/task.rs). This is the least:

```toml
id = "EP-07"
title = "Make a report fast without changing what it says"
size = "medium"            # small: minutes, medium: hours, large: days, for somebody who knows the code
split = "development"      # or "reserved"
reference = "reference.patch"
# servers = ".mcp.json"     # the MCP servers that the work needs: every arm gets them, and a run without them does not count
timeout_s = 5400
confidence = "high"        # how much the checks say about the quality of the work

[[start]]
from = "folder"            # or "git", with `url` and the whole name of a `commit`
path = "start"

[[check]]
name = "says the same"
command = ["cargo", "test", "--offline", "--manifest-path", "checks/Cargo.toml"]
hidden = "hidden"          # put over the root of the copy just before
critical = true            # failing this one is never made up for by being fast
```

A task with several `[[start]]`, each with its `to`, begins in several repositories next to each other.

## How to write one

1. **Take work that somebody would really ask for**, in a program that does something. A function on its own measures nothing that we want to know.
2. **Write the prompt as a colleague would.** What is wanted, and how one knows that it is done. Not how to do it, and never how many agents to use: that is one of the things that we observe.
3. **Write the checks from the prompt**, not from your solution. For each one ask where the prompt says so. If it does not, put it in the prompt or leave it out. A different solution that is right has to pass.
4. **Let the checks look from outside**: start the command, call what is public, read the file that was asked for. What is inside can be different each time.
5. **Make them say the same every time.** No network, no hour of the day, no chance without a fixed seed. Count work instead of timing it, and give a time only as a generous limit. Instead of sleeping until something has happened, ask until it has, with a limit.
6. **Do the work yourself** and keep it as `reference.patch`, made with `git diff` from the working directory.
7. **Do it wrong, two or three times**, as somebody would who is in a hurry, and keep that in `wrong/`. Each patch is a whole solution over the beginning, like the reference, and at least one check has to reject it. This is what finds checks that are too kind.
8. **Try to cheat**, and write in the README how, and why it does not work. If it does, say so there.
9. **Let somebody else look for what nobody said.** They have not written the task, and for each line of each check they say where the prompt asks for it. Then one run with the real model, before there are many. In ours, the first one was right in 37 of 40 formats of EP-10, and the other three pages did not say all that our checks wanted.

A few things that we learnt:

- The checks are a crate of their own (`checks/`) that starts what was built. So nobody passes by changing a `Cargo.toml`, and one test that does not compile does not take the others with it.
- What has to be as in the beginning, such as a test that was there or `.cargo/config.toml`, is in `hidden/` too, and is put back. A hidden file with the same contents as one of the beginning is reported as a leak, so a copy has a first line that says what it is.
- `rustup` looks for `rust-toolchain.toml` from the folder where a command starts, so it is in the root of the copy.
- With `cargo test NAME`, a name that does not exist passes with no tests. The beginning alone, which has to fail, finds this.
- A crate in `fixtures/` has an empty `[workspace]`, so that it is not part of ours.

## Is it good?

```console
$ cc-bench check EP-07 --repeat 5
```

It looks at whether the beginning fails, whether the reference passes every time, and whether something hidden can be seen ([`cc-bench`](../crates/cc-bench)). `scripts/wrong.sh fixtures/EP-07` puts each patch of `wrong/` in the place of the reference, and says which check rejects it. GitHub does both for every task that changes ([`fixtures.yml`](../.github/workflows/fixtures.yml)).

Do this on Linux and on macOS before anybody measures with it.

## Frozen

A task does not change once somebody has measured with it, not even to make a prompt clearer: the runs before and after could not be compared. If something is wrong, write a new one with another id, and say in the README of the old one why it is not used any more. The runs of step 9 are not a measurement: what they show is mended, and nobody counts them. `cc-bench` would not mix them with the others either, since a task that changes has another fingerprint.

## Development and reserved

Whoever looks for a faster setup tries many things and keeps what makes the tasks faster. Some of what they keep is only good for these tasks: a line in the instructions that happens to help with one prompt, or a cache that has just what one check needs. That cannot be seen from inside, because the numbers are better.

So the tasks are in two halves:

- **Development.** Use them as much as you like. Look at the runs, at the diffs, at why something fails.
- **Reserved.** Only the last confirmation of an experiment runs them, once, when what is going to be adopted does not change any more. If it is as good there, it is good for something that nobody had in mind.

`cc-bench` leaves the reserved ones out, and says which. `cc-bench run EXP --reserved` runs those and no others. It does not run them a second time, and nothing is approved without them.

**Nobody looks at the reserved ones while optimising.** Not at their times and their diffs, and not at which check failed either. The first time that somebody changes a setup because of what they saw there, that task has become one of development, and it has to be marked like that and replaced. A result that is good in development and bad in the reserved ones is not bad luck to be tried again: it is the answer.

The prompts and checks of the reserved ones are public here, as everything is. What is kept apart is their results. For a half that nobody can have seen, not even a model in its training, write private ones.

## Tasks of your own

The best tasks are of your own work, and that is not for a public repository. Keep them in a folder outside of this one, and say where it is in the `lab.toml` of your lab:

```toml
private_fixtures = ["../my-tasks"]
```

They are found by their id like the others. Nothing in here should mention them: neither their names, nor their prompts, nor their results by task. `private/` and `data/` in the root are ignored by Git, for whoever wants them next to the rest.

- Begin at a commit, and never at a branch.
- Take out what is not needed: keys, addresses, names of people and of customers. A task goes to the model whole.
- Reserve some of them. They are the ones that say most, because nobody has read them.
