# cc-past

Says where the time and the money went of the sessions of Claude Code that you have already had. Claude Code leaves a file for each session in `~/.claude/projects`, and next to it one for each agent that the session launched. This program reads them. It asks no model, starts nothing, and changes nothing there.

**Nothing of what was said gets out**: no questions, answers, commands, results or paths, neither in an answer nor in an error. Names do get out, because without them nobody knows what is what: the last folder of where each session worked, what each agent was launched for and what it is called, the types of agent that you have made, and your servers of MCP with their tools. With `--no-names` all of those are numbers. Use it for whatever you show to somebody else.

```sh
cc-past list
cc-past list --project shop --since 2026-12-01 --until 2026-12-07 --limit 10
cc-past show 5f3c
cc-past cost --by day
cc-past compare 5f3c 77ab
cc-past page 5f3c --out session.html
cc-past page 5f3c --no-names --out shown.html    # to show it to somebody
```

| Command | What it says |
|---|---|
| `list` | Your sessions, the ones that began last first: of which project, when, how long each one took, for how much of that Claude worked and for how much it waited for you, how many agents there were and what it cost |
| `show SESSION` | A session from inside: round by round, agent by agent, which tools took the time, how many agents worked at once and who the end waited for |
| `cost --by day` | The money and the tokens, added up. Also `--by project`, `model` or `agent`, which is the type of agent |
| `compare SESSION SESSION` | Two sessions next to each other, and what the second one has more |
| `page SESSION --out FILE` | A page to look at a session: the numbers, a line for each agent, and the same in tables. It is one file, without programs in it, and it asks the network for nothing. If the file is there already, the page takes its place. Its folder has to be there, and cannot be one of Claude Code |

A session is said with its id, the first column of `list`, or with the beginning of it. These are for all of them:

| Option | |
|---|---|
| `--from FOLDER` | Where the sessions are: a folder `projects`, the one of Claude Code above it, or that of one project. Without it, `$CLAUDE_CONFIG_DIR` or `~/.claude` |
| `--prices FILE` | [What the models cost](#what-it-costs). Without it, `prices.toml` in the folder of the lab |
| `--lab FOLDER` | The lab, only for its prices. Without it, what `CC_LAB_HOME` says; then the nearest folder above with a `lab.toml`; and then `~/Library/Application Support/cc-lab` on a Mac and `~/.local/share/cc-lab` on Linux |
| `--no-names` | Each project, each agent, each type of agent that does not come with Claude Code and each tool of an MCP server gets a number. The numbers are of that answer: in another one, the same project can have another number. The names of models stay |
| `--json` | One object on each line |

`list` and `cost` can be asked for less. `--project TEXT` is a part of the name of the project, and capital letters do not matter. `--since DATE` and `--until DATE` are days of this computer, both inside, or moments such as `2026-12-01T10:00:00Z`: `list` says the sessions in which somebody worked in that time, whole, and `cost` only counts the requests that are in it. `--limit N` is the first N sessions of `list`.

It ends with 0, or with 2 if it could not. A session in which nobody said anything is left out, and standard error says how many there were. A line that is broken is counted, a file that cannot be read is said on standard error, and the rest goes on. The last line of a session that is still going on can be there only in part, and that is not a broken line. One of more than 32 MiB is not read, and counts as broken. The same line twice, or in two agents of a session, is one: it is a copy, and counts for the main one, or for the one that was launched first. A session that is in several folders is one too: the file that changed last counts, and standard error says that there are more.

## What each number is

- **A stretch** of an agent begins with a message for it: what you write, the task that it was born with, what another agent says to it, or the notice that something has ended. It ends with the last thing that the agent did, an answer or the result of a tool, before the next message for it. The main agent is one more. A message after which nothing happens is no stretch. A command with a slash is a message if it is one for Claude, such as a skill, and not if Claude Code does it itself, such as `/model`. One that you run yourself with `!` is a message only if Claude answers it. What you write while Claude works is one too, from when you wrote it, though Claude gets it with the next result of a tool.
- **`working_ms`** of an agent is the time of its stretches. That of a session is the time in which at least one of its agents worked, so what overlaps counts once.
- **`elapsed_ms`** goes from the beginning of the first stretch to the end of the last one, and **`waiting_ms`** is the rest: `elapsed_ms - working_ms`. A tool that waited for your permission was a part of a stretch, so that is time of work.
- **A round** goes from a message of yours until the next one. A round of which nothing came is also one.
- **A request** is an answer of the model, once, in however many lines and files it is. Messages that Claude Code writes itself are none.
- **The time of a tool** goes from its use to its result. One without a result never ended: it is counted apart, and has no time. `total_ms` is all of its calls that ended, added up, so what overlaps counts more than once, and `busy_ms` the time in which at least one of them went on.
- **Who the end waited for** (`path`) is the time that the session worked, shared out among its agents without holes and without overlaps. What an agent does itself is its own. While it only waits, that time is of the one that ends last of all those that work for it then, and the same inside of that one. So one that it has called and that answers sooner can have none. Nobody waits for an agent that was launched with `run_in_background`. For any other one, whoever launched it waited until the tool answered, also if the agent went on behind after that. If the session does not say which of both it is, it worked behind if it went on for longer than the tool took to answer, and that was less than a second or came together with another tool. It is not the critical path of [`cc-report run`](../cc-report), that goes back from the end of a run through whatever finished last.
- **A day** is one on the clock of this computer.

A session that goes on with another one begins with a copy of its lines. `list`, `show` and `compare` say each session whole, with that copy, and `list` puts it where it went on, though the date that it says is that of its first stretch. `cost` counts what is in several of the sessions that you ask for once, in the oldest of them, so it can be less than the lines of `list` added up.

## What it costs

Prices change, so the program has none. They are in a file, in dollars for a million tokens, with the exact name of each model:

```toml
[claude-opus-5-6]
input = 4.0
output = 20.0
cache_read = 0.2
cache_write_5m = 5.0
cache_write_1h = 8.0
```

[`prices.toml`](../../prices.toml) has those that [were public](https://platform.claude.com/docs/en/about-claude/pricing) on 26 December 2026 for the models that are not retired. It is next to the `lab.toml` of this repository, which is a lab. `cc-lab init` copies it to a lab of yours, and this is how `cc-past` finds it from every folder:

```sh
cc-lab init ~/lab
export CC_LAB_HOME=~/lab    # in the file that your shell reads when it starts
```

That variable says which lab it is to all the programs, also in a folder that has another one. If you do not want that, say `--lab ~/lab` or `--prices ~/lab/prices.toml`.

Look now and then whether the prices are still the same. If a model costs more for a request with more than 100,000 tokens in front of it, as Claude Haiku 5.5 does, those five prices are in a table of their own, such as `[claude-haiku-5-5.long]`.

If a model has no price, the cost is unknown and the answer says which model it is. What the others cost is there as `at least`. It is never a zero.

## What comes out with `--json`

Times are whole milliseconds, and dates are in UTC, such as `2026-12-01T10:00:00.000Z`. What nobody knows is `null`. A model or a tool whose line does not say how it is called, or says something that cannot be a name, is `unknown`.

- **`list`**, one object for each session: `session`, `project`, `started`, `ended`, `elapsed_ms`, `working_ms`, `waiting_ms`, `rounds`, `agents` (without the main one), `requests`, `untimed_requests` (how many of those have no time), `tokens` (`input`, `output`, `cache_read`, `cache_write_5m`, `cache_write_1h`), `cost_usd` (`null` if a model has no price or a file is missing, here and in all the rest), `cost_known_usd` (what is of those that have one), `no_price` (the models that have none), `broken_lines`, `summaries` (how often what had been said was summed up) and `unread_files` (those of its agents that are not there or cannot be read: then `cost_usd` is `null`, and without the file of the main agent also the times and the rounds).
- **`show`**, one object: the same, and
  - `by_round`, empty if nobody knows the rounds: `n`, `started`, `ended`, `working_ms`, `requests`, `cost_usd`, `cost_known_usd`, `no_price`;
  - `by_agent`: `agent` (`main`, or its id), `name` (what it was launched for), `type`, `parent` (`main`, an id, or `null` if nobody says it), `effort`, `models`, `started`, `ended`, `stretches`, `working_ms`, `requests`, `tokens`, `cost_usd`, `cost_known_usd`, `no_price`, `tools` (how many times it used one) and `path_ms` (for how long the end waited for it, and `null` if nobody knows how long the session worked);
  - `by_tool`: `tool`, `calls`, `failed`, `unfinished`, `total_ms`, `busy_ms`, `longest_ms`. The three times are of the calls that ended: if `unfinished` is as much as `calls`, there is none, and they are 0;
  - `at_once`: `most`, and `ms` with for how long there were exactly 0, 1, 2… at work, which adds up to `elapsed_ms`;
  - `path`: its pieces in order, with `agent`, `started` and `ms`. They add up to `working_ms`.
- **`cost`**, one object for each group: `by`, `key`, `sessions`, `requests`, `tokens`, `cost_usd`, `cost_known_usd`, `no_price`. A session can be in several groups. `key` is `null` for what has no project or no type of agent.
- **`compare`**, one object: `a` and `b`, each with what `list` says, and `difference`, with each number of `b` minus that of `a`.
- **`page`**, one object: `session` and `bytes`.

## What it cannot know

- **The format is of nobody who promises anything.** It is what Claude Code 2.1.358 writes. What is not known is ignored. In sessions of an older version the lines may not say which messages are of a person. Then their requests are counted, how long they took is unknown, and the answer says how many there are. Until 2.1.306 the files of subagents did not have the right tokens either, only what stood in their place.
- **Times come from the clock of the computer**, when each line was written. If the clock went back, what was before and what came after are two pieces, and nothing lasts less than nothing.
- **A cost is an estimate** with the prices of the API. It does not know about fast mode, batches, or searches of the web that are paid apart. Whoever has a subscription does not pay by the token.
- **How long a request waited** is not in these files. For that there is [`cc-profiler`](../cc-profiler), while a session goes on.
- **Whose session it was.** What the lab itself starts with the real provider, and leaves in the folder of Claude Code, is among your sessions.
- **What Claude Code asks for itself.** When a conversation does not fit any more, or with `/compact`, it asks the model for a summary, and that reads everything. In a terminal it also asks for small things, such as what you could write next. None of that is an answer in the lines of the session, and neither is one that was asked for again, so it is not here, and the money is a bit less than what you paid. The answer says how many summaries there were. Claude Code writes down a sum of its own, with all of it, in the lines `cost-state`: it is of the last time that the session was open, and this program does not look at it.
- **Subagents of an old version**, whose files are next to the sessions. They are not counted, and standard error says how many there are. Until 2.1.322, those of a session that had gone into some worktrees were left in another folder. They come out as a session of which only the agents are left.
- **What was deleted is not there.** Claude Code deletes old sessions by itself (`cleanupPeriodDays`).
