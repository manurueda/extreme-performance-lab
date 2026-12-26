# cc-past

Where the time and the money went in the sessions of Claude Code that you have already had. Claude Code leaves a file for each session on this computer, and another one for each of its agents, also for those of a workflow. This reads them. It starts nothing, asks no model, changes nothing there, and nothing that was said gets out.

## How to begin

It is newer than the release 0.1.0, so compile it, in the folder of this repository and with the version of Rust that [`rust-toolchain.toml`](../../rust-toolchain.toml) says. There is nothing to configure:

```console
$ cargo build --release --package cc-past
$ export PATH="$PWD/target/release:$PATH"
$ cc-past list
session   project  began             elapsed  working  waiting  rounds  agents     cost
c04d91aa  notes    2026-12-02 16:20     54 s     54 s     0 ms       1       0  $0.1312
5f3c2a1b  shop     2026-12-01 11:41  36m 15s  27m 43s   8m 32s       2       3    $1.89
71f5e0c2  shop     2026-12-01 09:12  30m 17s  19m 00s  11m 17s       2       0  $0.8041

- 3 sessions: 47m 37s of work, $2.83
```

These sessions are invented, and all the examples here are of them.

The cost needs [a table of prices](#prices), and this repository has one. To ask from another folder, say where this one is: `--lab FOLDER` each time, or `export CC_LAB_HOME="$PWD"` here, for as long as this terminal is open. Without a table all the rest is the same, and the cost is `unknown`.

## One session from the inside

The beginning of its id is enough:

```console
$ cc-past show 5f3c
Session 5f3c2a1b of shop
========================
- began: 2026-12-01 11:41:05, and ended 12:17:20
- elapsed: 36m 15s
- working: 27m 43s, 76.5% of it
- waiting: 8m 32s, when no agent worked
- agents: 3 and the main one, at most 3 at once
- requests: 63
- tokens: 2,881,952 read, 90.4% of them from the cache, and 49,812 written
- cost: $1.89

Rounds
------
round  began     working  waiting  requests     cost
    1  11:41:05  19m 35s   8m 32s        45  $0.9961
    2  12:09:12   8m 08s                 18  $0.8949

Agents
------
#  agent                         by    began  working     path     read  written     cost
   main                                11:41  27m 43s  11m 58s  423,648    9,364  $0.6591
1    Find the tests of the cart  main  11:42   2m 40s           804,064    6,800  $0.0206
2    Write the discount          main  11:42  11m 29s  11m 29s  987,084   22,600  $0.5001
3    Look for mistakes           main  12:09   4m 16s   4m 16s  667,156   11,048  $0.7112

- an agent also works while it waits for one of its own: these add up to more than the session

Who the end waited for
----------------------
from         time  #  agent
11:41:05   1m 06s     main
11:42:11  11m 29s  2  Write the discount
11:53:40   7m 00s     main
12:09:12     19 s     main
12:09:31   4m 16s  3  Look for mistakes
12:13:47   3m 33s     main

- together, the 27m 43s of work: `path` in the table above adds it up by agent

Tools
-----
tool   calls  failed  unfinished    total  longest
Agent      3       0           0  18m 31s  11m 31s
Bash      13       1           0  17m 21s   2m 42s
Read      23       0           0     28 s      2 s
Grep      10       0           0     15 s      2 s
Edit      10       0           0     10 s      1 s

- `Agent` is the time of the agents that somebody waited for
- the time of a tool has in it the wait for a permission, or for your answer
- tools run at once too: these times do not add up to anything of the session

How many agents worked at once
------------------------------
agents     time  share
     0   8m 32s  23.5%
     1  11m 58s    33%
     2  13m 05s  36.1%
     3   2m 40s   7.4%
```

What this one says:

- **When nobody worked.** It took 36 minutes, and in more than 8 of them it waited for the person.
- **Where there is time to win.** Two agents worked at once, and the main one waited for both. The end waited only for the second one, `Write the discount`, and that is what `path` counts. If the first one had been twice as fast, the session would have ended at the same moment.
- **What was paid for.** `read` and `written` are tokens. Each request brings the whole conversation again, so many more tokens are read than written. Nine of every ten came from the cache, where they cost much less.

## Commands

| Command | What it answers |
|---|---|
| `cc-past list` | The sessions, the newest first. 20 of them, or as many as `--limit` says. With `--json`, all of them |
| `cc-past show 5f3c` | One session: round by round, agent by agent, whom the end was waiting for, what the tools took, and how many agents worked at once |
| `cc-past cost --by project --since 2026-12-01` | The money and the tokens, added up by `day`, `project`, `model` or `agent`, which is the type of agent. By day, if you do not say it |
| `cc-past compare 71f5 5f3c` | Two sessions, and the second one less the first one |
| `cc-past page 5f3c --out session.html` | One session as a single file for a browser, with a drawing that has a row for each agent. It asks nobody for anything, and needs no JavaScript. If there is already a file with that name, the page takes its place |

A session is said by its id or by the beginning of it. If several begin like that, it says which ones.

Each command ends with 0 if there is an answer, also if it is that there is nothing, and with 2 if there is none.

All of them take these, before the name of the command or after it:

| Option | |
|---|---|
| `--from FOLDER` | Where the sessions are: the folder `projects` of Claude Code, the one that has it inside, or that of a single project. Without it, the one of this computer: in `CLAUDE_CONFIG_DIR`, or in `~/.claude` |
| `--prices FILE` | [What each model costs](#prices). Without it, `prices.toml` of the lab, if it has one |
| `--lab FOLDER` | Where the lab is, as in every other program. Here it is only for its `prices.toml` |
| `--json` | [One object for each line](#in-json) |
| `--no-names` | Projects and agents are called by a number, to show the answer to somebody. So is everything else that does not come with Claude Code, because somebody chose its name: types of agent, tools, models, and an id with a name in it |

And `list` and `cost` take these. All of them can go together:

| Option | |
|---|---|
| `--project TEXT` | The projects with this in their name, in capitals or not |
| `--since DAY`, `--until DAY` | What was worked in those days, by the clock of this computer. Both days are whole inside. `2026-12-01T10:00` is a moment. A session that began before is there too, if it did something in those days that it did not copy. `list` shows all of it, but the total below and `cost` add up only what is of those days |
| `--limit N` | The newest ones, and so many at most |

## What each number is

An agent works in **stretches**. One begins with a message for it, and ends with the last thing that it did before the next message. The message can be of the person, of another agent, of another session, or a notice that something has ended. A command that you type is one if it goes to the model, as a skill does, and `/clear` or `/model` are not. If nothing comes of a message, there is no stretch, and an agent has only one at a time. The main agent is one more, and it works while it waits for another one.

| Number | What it is |
|---|---|
| `elapsed_ms` | From the first stretch to the end of the last one |
| `working_ms` | Of an agent, its stretches one after another. Of a session or a round, when at least one agent worked: what overlaps is there once |
| `waiting_ms` | The rest, when nobody worked. Nearly always it waited for you |
| `rounds` | How many messages you wrote. Each round goes to the next message. What was done before the first one is of no round |
| `agents` | How many there were, without the main one. Each one has a file of its own. `most_at_once` counts the main one too |
| `requests` | How many answers of the model there are. One in several lines or in several files is one. What failed without an answer is not counted |
| `tokens` | What the model had in front of it (`input`, `cache_read`, `cache_write_5m`, `cache_write_1h`), and what it wrote (`output`) |
| `cost_usd` | What that costs with the table of prices. It is `null` if one of the models has no price: then `cost_known_usd` has the part that is known, and `no_price` says which models are missing |
| `total_ms`, `longest_ms` | Of a tool, from each call to its result. A call without a result is in `unfinished`, and has no time. Many run at once, so they add up to nothing of the session |
| `at_once` | How long exactly 0, 1, 2… agents worked at once. Together it is `elapsed_ms` |
| `path`, `path_ms` | Whom the end was waiting for: all of `working_ms`, given out to the agents without holes and with nothing twice. While somebody waits for several agents, the time is of the last one to end, and so on inside of that one |
| `broken_lines`, `unread_files` | Lines that nobody can understand, and files that cannot be read, or not whole: they are gone, they are too large, or the system does not let us. What is missing is not counted in anything else |

If the file of an agent cannot be read, it is still one of the `agents`. It has `unread`, and its `cost_usd` is `null`. That of the session is then what the other files say, and `null` only if they say nothing. So look at `unread_files` next to it.

In a terminal and in the page, `$115.27+` means at least that much, and what is missing is said below. If nothing is known, it is `unknown`, and never a zero.

A session that goes on with another one begins with a copy of it. Each of the two is shown whole, but whatever adds up several sessions counts each request and each moment once, so the total can be less than the sum of what is above it. A copied request is of the session that ended first, whatever the filters leave out.

## In JSON

With `--json`, times are whole milliseconds, moments are in UTC, and what nobody knows is `null`.

| Command | Each line is |
|---|---|
| `list` | A session: `session`, `project`, `started`, `ended`, and its numbers |
| `show` | Only one line: the same, with `by_round`, `by_agent`, `by_tool`, `at_once` and `path` |
| `cost` | A group: `by`, `key`, `sessions`, and its numbers. There is no line for the total |
| `compare` | Only one line: `a`, `b` and `difference` |
| `page` | Only one line: `session` and `bytes`, when the page is written |

Of each agent, `tools` is how many calls it made, and `background` is `true` if nobody waited for it and `null` if nobody knows.

## Prices

A table for each model, by the exact name that it has in its answers, in dollars for each million of tokens. The [one of this repository](../../prices.toml) has the list prices of the first-party API, and says of which day.

```toml
[claude-haiku-5-5]
input = 0.1
output = 0.5
cache_read = 0.01
cache_write_5m = 0.125
cache_write_1h = 0.2

# Only if long requests cost something else: those with more tokens than these in front of the model.
[claude-haiku-5-5.long]
over = 100_000
input = 0.5
output = 2.5
cache_read = 0.05
cache_write_5m = 0.625
cache_write_1h = 1.0
```

If a price is missing or makes no sense, that is an error and not a zero.

- **A new model** costs `unknown` until it is in the table. `cc-past cost --by model` says how it is called, and the beginning of the table says where its prices are and what else to do.
- **A lab in another folder**, made with `cc-lab init`, has no table. Copy this one into it.

## How large it can be

Every command reads all of the sessions that it needs each time, and keeps nothing for the next one. With invented files, on a machine of GitHub with four processors, on 2026-12-26:

| Files | Time | Memory |
|---|---|---|
| One session of 200 MB, with lines of up to 5 MB | 1.4 s | 13 MB |
| One of 50 MB, with 150 agents of 1 MB each | 0.7 s | 15 MB |
| One of 200 MB in short lines, with 337,000 requests | 1.9 s | 95 MB |
| 2 GB in 400 sessions, all of them read by `list` or `cost` | 6.1 s | 28 MB |

- A line of more than 32 MiB is a broken one.
- Of a file of more than 4 GiB only the beginning is read, and it says `file too large`.
- In a terminal, each table of `show` has the 20 rows that took longest. A page has 5,000 rounds, and 5,000 pieces of the path with the waits between them. If there are more, it is said below, and `--json` has them all.

## What never gets out

Questions, answers, commands, results and paths: not in the terminal, not in JSON, not in the page and not in an error. What is read has no place where any of it could be kept, and the tests put a word in all those places and look for it in every answer.

What does get out is when things happened and how many there were, ids, the names of models, tools and types of agent, and two things in the words of somebody: the last folder of the project, and what each agent was launched for. `--no-names` puts a number in their place. All names go through [the filter of the lab](../lab-core/src/private.rs) for what looks like a secret, and have 200 letters at most.

Nothing is written in the folder of Claude Code, nor in the one of `--from`: `page` refuses to. Only you can open the page that it writes, until you give it to somebody.

## What it cannot know

- **The clock.** Times are the ones that the files have, of the clock on the wall. If it went back, a time can be shorter than it was, but never less than nothing.
- **What you really paid.** The cost is that of the tokens with a list price. Fast mode, inference only in one country, searches in the web, batches, discounts and subscriptions are not in the files or not in the table. A price has no date either: what you did before it changed is counted with the new one. The `cost_usd` of [`cc-report`](../cc-report) is another number: there Claude Code itself says it.
- **What is not there.** Claude Code deletes sessions after 30 days, if `cleanupPeriodDays` in its settings does not say another number. Those of Claude Desktop and Cowork can stay for longer. When they go, what `cost` says of those days goes too, and with `--no-names` a project can get another number. And what ran with `claude --no-session-persistence` left no file, as [most runs of `cc-bench`](../cc-bench/README.md#what-stays-of-a-run).
- **What a wait was for.** When no agent works, it can also be a command in the background that goes on. And while Claude waits for you in the middle of its work, for a permission or for the answer to a question, that is work of the agent and time of the tool: the files do not tell one from the other.
- **What was not written.** In some versions before Claude Code 2.1.307, the files of agents have only the first tokens of each answer that they wrote, and before 2.1.98 so could any file. There `output` and the cost are too low, and nothing in the file says so.
- **What nobody documents.** The format is what Claude Code 2.1.358 writes. Fields and lines that we do not know are ignored. Older versions did not say who wrote each message, and there we go by how its text begins.
