# Experiments

What we want to know, written before measuring it. Each file has the hypothesis, what is compared with what, how many times, what would convince us and how to go back. [CONTRIBUTING.md](../CONTRIBUTING.md#adding-an-experiment) says how to add one, and [`Experiment`](../crates/lab-core/src/experiment.rs) has every field.

They are in the order of how much they could take off the time to verified completion, and not of how easy they are. EXP-0001 is the baseline, so it goes first: with it, [the limit of what each phase can give](../docs/programme.md) puts the rest in their real order. [Its first runs](../results/2026-12-real-model/README.md), of five of our tasks, say that 78 to 95 % of the time is the model writing, except where a task has a slow program to run. So in tasks like those the most is in what makes it write less, or several write at once, such as EXP-0002 and EXP-0064, and next to nothing is in shells, terminals or tools for searching. In a large repository, where a build takes minutes, nobody has looked yet, and the rest of the order is still a guess. Numbers never change, so the table has an order of its own.

A hypothesis is what we expect, and not what we found. What came out is in [`results/`](../results). With the real model that is [the baseline, EXP-0063 and one look at EXP-0064](../results/2026-12-real-model/README.md).

| Experiment | What | Line | Impact | What decides |
|---|---|---|---|---|
| [EXP-0001](EXP-0001.toml) | What the configuration of today costs, against a standard installation | configuration | high | `tvc_ms` |
| [EXP-0002](EXP-0002.toml) | Saying goals, dependencies and what counts as done | prompts | high | `tvc_ms` |
| [EXP-0064](EXP-0064.toml) | Asking for agents where the parts need nothing from each other | prompts | high | `tvc_ms` |
| [EXP-0003](EXP-0003.toml) | Checking what was touched, and everything once at the end | build | high | `tvc_ms` |
| [EXP-0004](EXP-0004.toml) | Results of the compiler that are shared between copies, in whole tasks | build | high | `tvc_ms` |
| [EXP-0005](EXP-0005.toml) | Tools of MCP on demand, or all of them from the beginning | mcp | high | `tvc_ms` |
| [EXP-0006](EXP-0006.toml) | When to summarise a long conversation | tokens | high | `tvc_ms` |
| [EXP-0063](EXP-0063.toml) | What Claude says when it has finished: a summary, or one line | prompts | medium | `tvc_ms` |
| [EXP-0007](EXP-0007.toml) | How long the cache of a subagent lasts | tokens | medium | `tvc_ms` |
| [EXP-0008](EXP-0008.toml) | The same rules, once, several times or in another form | prompts | medium | `tvc_ms` |
| [EXP-0009](EXP-0009.toml) | A guide that is always there, as a skill, or as a rule for some files | configuration | medium | `tvc_ms` |
| [EXP-0010](EXP-0010.toml) | A profile for exploring, against the ones that Claude Code brings | tools | medium | `tvc_ms` |
| [EXP-0011](EXP-0011.toml) | Symbols from rust-analyzer, or text | mcp | medium | `tvc_ms` |
| [EXP-0012](EXP-0012.toml) | Tools for searching, or the shell | tools | medium | `tvc_ms` |
| [EXP-0013](EXP-0013.toml) | How much of the output of a command Claude sees | tools | medium | `tvc_ms` |
| [EXP-0014](EXP-0014.toml) | Who gives the permissions | configuration | medium | `tvc_ms` |
| [EXP-0015](EXP-0015.toml) | A hook that Claude waits for, or not | runtime | medium | `tvc_ms` |
| [EXP-0016](EXP-0016.toml) | What changes from one folder to another, out of the system prompt | tokens | medium | `ttft_ms_p50` |
| [EXP-0017](EXP-0017.toml) | One variable at a time is not enough: context, tools and builds together | observability | medium | `tvc_ms` |
| [EXP-0018](EXP-0018.toml) | Several builds at once, with all the processors or with a part of them | build | medium | `runs_per_s` |
| [EXP-0019](EXP-0019.toml) | Results of builds and tests that agents share | build | medium | `tvc_ms` |
| [EXP-0052](EXP-0052.toml) | Turns for the builds of several sessions at once | build | medium | `tvc_ms` |
| [EXP-0053](EXP-0053.toml) | Less to read of what builds and tests say | tools | medium | `tvc_ms` |
| [EXP-0054](EXP-0054.toml) | An index of the code that is there, against the tools that Claude Code brings | mcp | medium | `tvc_ms` |
| [EXP-0060](EXP-0060.toml) | Four ways to find something in the code, with the same tasks | tools | medium | `tvc_ms` |
| [EXP-0055](EXP-0055.toml) | A worktree that is already warm, for each agent that has one | filesystem | medium | `tvc_ms` |
| [EXP-0020](EXP-0020.toml) | What measuring costs: Claude Code with cc-profiler and without it | observability | medium | `wall_ms` |
| [EXP-0041](EXP-0041.toml) | A small task in a large repository that is not ours to rearrange | observability | medium | `tvc_ms` |
| [EXP-0048](EXP-0048.toml) | Terminal, shell, MCP, cache and builds together | observability | medium | `tvc_ms` |
| [EXP-0056](EXP-0056.toml) | Small, medium and large tasks, cold and warm, alone and four at once | observability | medium | `tvc_ms` |
| [EXP-0034](EXP-0034.toml) | Agents that go on by themselves, or that whoever launched them waits for | runtime | medium | `tvc_ms` |
| [EXP-0035](EXP-0035.toml) | A team of agents that talk to each other, or agents that only answer | runtime | medium | `tvc_ms` |
| [EXP-0043](EXP-0043.toml) | A job of hours that is interrupted twice, or never | runtime | medium | `tvc_ms` |
| [EXP-0044](EXP-0044.toml) | A new session, one that goes on, and one that was summarised | tokens | medium | `tvc_ms` |
| [EXP-0045](EXP-0045.toml) | What a stale conversation gives back: the value of now, or the one of before | tokens | medium | `facts_right_ratio` |
| [EXP-0050](EXP-0050.toml) | Without plugins, or with the ones that you use | configuration | medium | `tvc_ms` |
| [EXP-0051](EXP-0051.toml) | One process that stays, or a new one that takes up the conversation | runtime | medium | `piece_tvc_ms_p50` |
| [EXP-0021](EXP-0021.toml) | A person in front, a stream, or only a log | runtime | low | `tvc_ms` |
| [EXP-0022](EXP-0022.toml) | The shell that Claude Code is told to use | terminal | low | `tvc_ms` |
| [EXP-0023](EXP-0023.toml) | A copy of a repository: a clone of files, a copy, or a worktree | filesystem | low | `wall_ms` |
| [EXP-0024](EXP-0024.toml) | A build with less priority | hardware | low | `wall_ms` |
| [EXP-0025](EXP-0025.toml) | A folder that Spotlight does not read | filesystem | low | `wall_ms` |
| [EXP-0026](EXP-0026.toml) | The compiler, with and without what others compiled | build | low | `wall_ms` |
| [EXP-0058](EXP-0058.toml) | The build after a small change, in parts or whole | build | low | `wall_ms` |
| [EXP-0059](EXP-0059.toml) | Back to code that was compiled before | build | low | `wall_ms` |
| [EXP-0027](EXP-0027.toml) | Which terminal reads fastest | terminal | low | `drain_ms` |
| [EXP-0028](EXP-0028.toml) | What a shell takes to begin | terminal | low | `wall_ms` |
| [EXP-0029](EXP-0029.toml) | Looking for text in a repository | tools | low | `wall_ms` |
| [EXP-0038](EXP-0038.toml) | Finding a file by its name | tools | low | `wall_ms` |
| [EXP-0030](EXP-0030.toml) | A connection that is used again | network | low | `wall_ms` |
| [EXP-0031](EXP-0031.toml) | Who turns names into addresses | network | low | `resolve_ms` |
| [EXP-0032](EXP-0032.toml) | The way out: cable, Wi-Fi or a VPN | network | low | `rtt_ms` |
| [EXP-0061](EXP-0061.toml) | Two routes to the same service: by IPv4 or by IPv6 | network | low | `rtt_ms` |
| [EXP-0042](EXP-0042.toml) | The first token, by the way out and by the place | network | low | `ttft_ms_p50` |
| [EXP-0049](EXP-0049.toml) | Two ways out with two providers | network | low | `rtt_ms` |
| [EXP-0033](EXP-0033.toml) | What it costs to read an answer as it comes | network | low | `parse_ms` |
| [EXP-0036](EXP-0036.toml) | The Agent SDK, or the program itself | runtime | low | `tvc_ms` |
| [EXP-0037](EXP-0037.toml) | The programs of a workspace, made on one machine or on several | build | low | `wall_ms` |
| [EXP-0039](EXP-0039.toml) | The energy mode of a Mac | hardware | low | `work_per_s` |
| [EXP-0040](EXP-0040.toml) | The disk of the computer, or another one | filesystem | low | `latency_ms_p50` |
| [EXP-0062](EXP-0062.toml) | The same output in a window that nobody sees | terminal | low | `drain_ms` |
| [EXP-0046](EXP-0046.toml) | More and more windows at once, in each terminal | terminal | low | `round_trip_ms` |
| [EXP-0047](EXP-0047.toml) | A key, until the program has it | terminal | low | `key_ms` |
| [EXP-0057](EXP-0057.toml) | A whole task in each terminal and multiplexer | terminal | low | `tvc_ms` |

## Before running one

- **Read its first lines.** They say how many runs it is, how long each may take and what is only synthetic. With Claude Code they cost money, or the limits of a subscription.
- **Whole tasks run with everything allowed**, because nobody is there to say yes. Each run has a copy of its task, but it is no sandbox: whatever the model decides runs as you, and it can read, change, delete or send anything that you can. Use a container, a virtual machine, or a user of its own that has nothing of yours. A machine of GitHub is thrown away too, and [`real-model`](../.github/workflows/real-model.yml) runs them there. With the real provider `cc-bench run` refuses such an experiment unless you say `--without-permissions` as well as `--spend --limit-usd`, each time and also with `--resume`. `cc-bench plan` says which arms they are.
- **Our own programs begin with nothing in each run.** What `cc-cache` and `cc-index` keep is empty when a run begins and is shared by the agents in it. The copies that run at once share only the turns of `cc-resources`, so an arm says `cc-resources run -- COMMAND` and nothing more. [How it works](../crates/cc-bench/README.md#the-lab-of-a-run).
- What is faster alone, such as a shell that begins sooner, is a reason to try it in a whole task. It is not a reason to adopt it.
- **`min_improvement` is not a goal.** It says from how much on a change is worth keeping, and each file has its own, written before measuring. With 0 anything that is surely better is enough, but then what changes nothing never gets a no: it stays at "not enough to tell".
- **The reserved tasks do not run** until somebody says `--reserved`. `plan` says which ones they are. Every experiment of whole tasks that proposes something has at least one, and its first lines say how many of its runs that is: without them nobody could adopt it. [Why](../docs/tasks.md#development-and-reserved).
- **Three things can be compared at once:** the standard installation, the change, and what you have today. Where the first two are what an experiment is about, the third one waits: `--with "as it is today"` puts it in the same blocks, in an order that is drawn. It has your settings, your servers and your hooks, so nobody else gets the same. The two factorials have no such arm: theirs are combinations.
- **What an arm only `offers`** may never be used: a paragraph in `CLAUDE.md`, a server or a hook puts it within reach, and Claude decides. `cc-bench` looks first whether it is installed, each run says how often it was used (`offered_uses`), and `cc-report` says it if nobody did.
- **With several numbers in `copies`, the load goes up in each block** and stops where the machine or the service has had enough. `cc-report` says where, and why. What is higher up in a block always ran later in it too, so look at whether other blocks, at other hours, say the same.
- `files/` has what the arms put into the copy of the task, and the scripts that a command starts.

## Rules that a program can look at

Whether the instructions were kept is not the same as whether the work is right. An experiment can have rules, and a program says of each run which ones were kept:

```toml
[[rule]]
name = "a new test comes with it"
command = ["python3", "-I", "{experiment}/files/kept.py", "test", "{start}"]
```

- **It runs in the copy of the task** when the work has ended, after the checks and out of the time of the task. It decides nothing: work that breaks a rule can be accepted, and work that is rejected can have kept them all.
- **What the command ends with is the answer:** 0 is kept, 1 is broken, and 77 is that the rule does not apply to this work, for example because nobody touched the files that it is about. With anything else, or if it cannot be started or takes more than five minutes, nobody knows, and the record says why. So a mistake of ours is not counted against Claude: `grep`, `test` and `git diff --quiet` say no with 1 and that they could not look with more. A script has to do the same, and in Python a mistake that nobody catches ends with 1.
- **It can use** `{experiment}`, the folder of the experiment; `{start}`, the commit where the copy began; and `{answer}`, a file with the last answer. A rule that needs one that is not there is unknown: a task that begins in several folders has no `{start}`, and a terminal has no `{answer}`.
- **What was changed may not be in a commit**, and new files may not be in the index. Look at the files, as `kept.py` does.
- **It is ours, and hears no secret.** It gets nothing of the arm, nor what looks like a credential.
- **All the arms have the same rules**, also one without instructions: that one says how often they are kept when nobody asks.
- **Write the rule for whoever works so that it can be looked at.** "Say what you could not check" is a matter of opinion, and "on a line that begins with `Not checked:`" is not. If a text changes, it changes in every arm, and the file says since when runs cannot be compared.

`rules_kept` and `rules_broken` count them in each run, and `cc-report experiment` has how often each arm broke each one, in all the runs that count and not only in the accepted ones. [EXP-0008](EXP-0008.toml) and [EXP-0009](EXP-0009.toml) have some, and [`kept.py`](files/kept.py) says what it sees of each.

## What is still missing

These are in the programme, and have no file because something does not fit in one yet:

| What | Why |
|---|---|
| Two cities at once | The two arms are not in the same place, so they cannot take turns. [EXP-0042](EXP-0042.toml) runs in both, and says how to put one against the other. What the hour does to the provider is in there too |
| One server of MCP against another way to write it, in a whole task | It depends on which servers somebody has. [EXP-P18](../pieces/experiments/EXP-P18.toml) measures the server of EP-06 written in two ways, without a model |
| Metal or the Neural Engine for our own tools | First somebody has to find an operation of ours that is on the critical path and fits there |

A piece of our own is only worth keeping if whole tasks end sooner with it. [EXP-0019](EXP-0019.toml) and [EXP-0052](EXP-0052.toml) to [EXP-0055](EXP-0055.toml) are for that. Until somebody pays for them, what we know of those pieces is from their own benches.

What costs nothing, because it asks no model, is in [`pieces/`](../pieces): multiplexers, the light renderer, terminals at once, disks, clones, worktrees, servers of MCP, turns for builds, and the real Claude Code with our own provider. Some probes have no file there either and compare things by themselves, taking turns: `cc-index compare` for ways to search, `cc-remote spread tests --compare` for tests on several machines, `cc-net probe http` for connections and `cc-net compare` for ways out.

## Suites

[`suites/`](../suites) has the benchmarks B01 to B12. Each one names what it runs, that is here with the others: `EXP-B01.toml` to `EXP-B12.toml`. They have the same two arms where it makes sense, a standard installation and things as they are today, and they are what is run again after each update, to see whether something got worse.
