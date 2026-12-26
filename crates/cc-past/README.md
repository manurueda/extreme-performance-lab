# cc-past

Where the time and the money went in the sessions of Claude Code that you have already had. Claude Code leaves a file for each session on this computer, and another one for each of its agents, also for those of a workflow. This reads them. It starts nothing, asks no model, changes nothing there, and nothing that was said gets out.

```sh
cc-past list                                    # the last ones: when, how long, who waited for whom, and what it cost
cc-past show 5f3c                               # one of them from the inside
cc-past cost --by project --since 2026-12-01    # where the money went
cc-past compare 71f5 5f3c                       # two of them, one beside the other
cc-past page 5f3c --out session.html            # one of them as a page, to look at it or to show it
```

| Command | What it answers |
|---|---|
| `cc-past list` | The sessions, the newest first. In a terminal, 20 of them if `--limit` does not say how many |
| `cc-past show SESSION` | One session: round by round, agent by agent, what the tools took, how many agents worked at once, and whom the end was waiting for |
| `cc-past cost --by day` | The money and the tokens, added up by `day`, `project`, `model` or `agent`, which is the type of agent |
| `cc-past compare SESSION SESSION` | Two sessions, and the second one less the first one |
| `cc-past page SESSION --out FILE` | One session as a single file for a browser. It asks nobody for anything, and needs no JavaScript |

A session is said by its id or by the beginning of it. If several begin like that, it says which ones.

All of them take these, before the name of the command or after it:

| Option | |
|---|---|
| `--from FOLDER` | Where the sessions are: the folder `projects` of Claude Code, the one that has it inside, or that of a single project. Without it, the one of this computer: in `CLAUDE_CONFIG_DIR`, or in `~/.claude` |
| `--prices FILE` | [What each model costs](#prices). Without it, `prices.toml` of the lab, if it has one |
| `--lab FOLDER` | Where the lab is, as in every other program |
| `--json` | One object for each line. Times are whole milliseconds, and moments are in UTC |
| `--no-names` | Projects and agents are called by a number, to show the answer to somebody. So are the types of agent, the tools and the models that do not come with Claude Code, and an id with a name in it, because somebody chose them |

And `list` and `cost` take these. All of them can go together:

| Option | |
|---|---|
| `--project TEXT` | The projects with this in their name, in capitals or not |
| `--since DAY`, `--until DAY` | What was worked in those days, by the clock of this computer. Both days are whole inside. `2026-12-01T10:00` is a moment. A session that began before is there too, if it did something in those days that it did not copy. `list` shows all of it, but its last line and `cost` add up only what is of those days |
| `--limit N` | The newest ones, and so many at most |

## What each number is

An agent works in **stretches**. One begins with a message for it, and ends with the last thing that it did before the next message. The message can be of the person, of another agent, of another session, or a notice that something has ended. A command that you type is one if it goes to the model, as a skill does, and `/clear` or `/model` are not. If nothing comes of a message, there is no stretch, and an agent has only one at a time. The main agent is one more, and it works while it waits for another one.

| Number | What it is |
|---|---|
| `elapsed_ms` | From the first stretch to the end of the last one |
| `working_ms` | Of an agent, its stretches one after another. Of a session or a round, when at least one agent worked: what overlaps is there once |
| `waiting_ms` | The rest, when nobody worked. Nearly always it waited for you |
| `rounds` | How many messages you wrote. Each round goes to the next message |
| `agents` | How many there were, without the main one. `most_at_once` counts the main one too |
| `requests` | How many times the model was asked. An answer in several lines or in several files is one |
| `tokens` | What the model had in front of it (`input`, `cache_read`, `cache_write_5m`, `cache_write_1h`), and what it wrote (`output`) |
| `cost_usd` | What that costs with the table of prices. It is `null` if one of the models has no price: then `cost_known_usd` has the part that is known, and `no_price` says which models are missing. That of an agent is `null` too if its file cannot be read, and that of a session if nothing else is known of it |
| `total_ms`, `longest_ms` | Of a tool, from each call to its result. A call without a result is in `unfinished`, and has no time. Many run at once, so they add up to nothing of the session |
| `at_once` | How long exactly 0, 1, 2… agents worked at once. Together it is `elapsed_ms` |
| `path`, `path_ms` | Whom the end was waiting for: all of `working_ms`, given out to the agents without holes and with nothing twice. While somebody waits for several agents, the time is of the last one to end, and so on inside of that one |
| `broken_lines`, `unread_files` | Lines that nobody can understand, and files that are gone, or that the system did not let us read. They are not counted in anything else, and the rest is. An agent with such a file is still one of the `agents`, and has `unread` |

In a terminal, `$115.27+` means at least that much, and what is missing is said below. If nothing is known, it is `unknown`, and never a zero.

A session that goes on with another one begins with a copy of it. Each of the two is shown whole, but whatever adds up several sessions counts each request and each moment once, so the total can be less than the sum of what is above it. A copied request is of the session that ended first, whatever the filters leave out.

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

## How large it can be

Every command reads all of the sessions that it needs each time, and keeps nothing for the next one. With invented files, on a machine of GitHub with four processors, on 2026-12-26:

| Files | Time | Memory |
|---|---|---|
| One session of 200 MB, with lines of up to 5 MB | 1.4 s | 13 MB |
| One of 50 MB, with 150 agents of 1 MB each | 0.7 s | 15 MB |
| One of 200 MB in short lines, with 337,000 requests | 1.9 s | 95 MB |
| 2 GB in 400 sessions, all of them read by `list` or `cost` | 6.1 s | 28 MB |

A line of more than 32 MiB is a broken one. Of a file of more than 4 GiB the beginning is read, and it says that the rest is missing.

## What never gets out

Questions, answers, commands, results and paths: not in the terminal, not in JSON, not in the page and not in an error. What is read has no place where any of it could be kept, and the tests put a word in all those places and look for it in every answer.

What does get out is the last folder of the project, and what each agent was launched for, in the few words of whoever did it. `--no-names` is for those. All names go through [the filter of the lab](../lab-core/src/private.rs) for what looks like a secret, and have 200 letters at most.

Nothing is written in the folder of Claude Code: `page` refuses to.

## What it cannot know

- **The clock.** Times are the ones that the files have, of the clock on the wall. If it went back, a time can be shorter than it was, but never less than nothing.
- **What you really paid.** The cost is that of the tokens with a list price. Fast mode, inference only in one country, searches in the web, batches, discounts and subscriptions are not in the files or not in the table. The `cost_usd` of [`cc-report`](../cc-report) is another number: there Claude Code itself says it.
- **What is not there any more.** Claude Code deletes sessions after 30 days, if `cleanupPeriodDays` in its settings does not say another number. When they go, what `cost` says of those days goes too, and with `--no-names` a project can get another number.
- **What a wait was for.** When no agent works, it can also be a command in the background that goes on. And while Claude waits for you in the middle of its work, for a permission or for the answer to a question, that is work of the agent and time of the tool: the files do not tell one from the other.
- **What was not written.** In some versions before Claude Code 2.1.307, the files of agents have only the first tokens of each answer that they wrote. There `output` and the cost are too low, and nothing in the file says so.
- **What nobody documents.** The format is what Claude Code 2.1.358 writes. Fields and lines that we do not know are ignored. Older versions did not say who wrote each message, and there we go by how its text begins.
