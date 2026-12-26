# cc-past

Where the time and the money went of the sessions of Claude Code that **you already had**. Claude Code leaves a file for each session on your disk, and one for each agent that it launched. `cc-past` reads them and answers. Nothing is started again, nothing is written there, and nothing that was said comes out.

```console
$ cc-past list                                   # your sessions, the last to end first
$ cc-past show 5f3c                              # one of them from the inside. The beginning of its id is enough
$ cc-past cost --by day                          # the money and the tokens, added up
$ cc-past compare 5f3c 9a7b                      # two sessions next to each other, and the difference
$ cc-past page 5f3c --out session.html           # the same session, to look at in a browser
```

To know what they cost it needs [a table of prices](#prices), that you write once. Without it everything else is there, and what they cost is `unknown`.

## What each command answers

All the sessions here are invented, and so are their prices. Hours and days are by the clock of this computer, and each answer says which one that is: here, UTC. In a terminal a table has 20 rows at most, those that matter most, and says how many more there are. `--json` has them all.

### Which sessions there are

```text
$ cc-past list
Your sessions, the last to end first
====================================
started       project     took  worked   waited  agents      cost  id
Dec 01 10:00  shop     24h 00m  1m 00s  23h 59m       0  >$0.0843  9a7b0000
Dec 01 10:00  shop      2m 15s  1m 16s     59 s       4   $0.2813  5f3c0000

worked: at least one agent was at work. waited: none was, nearly always
because it was your turn. Every time is UTC.
One of them from the inside: cc-past show 9a7b0000
> before a cost: it is more than this, because a model has no price.
```

`--limit N` shows as many as you say in place of 20. A session that goes on from another one (`/fork`, or `claude --resume ID --fork-session`) has a copy of it inside. So it says that it started when the old one did, and there is no total on purpose: what they share would count twice. `cc-past cost` adds up, and counts it once.

### One session from the inside

`cc-past show 5f3c` begins with the numbers of the session:

```text
Session 5f3c0000-0000-4000-8000-0000000000e1
============================================
shop, Tue Dec 01 2026, 10:00:00 to 10:02:15, UTC

took         2m 15s  from the first message to the last answer
worked       1m 16s  56.3%: at least one agent was at work
waited         59 s  43.7%: none was, nearly always because it was your turn
cost        $0.2813
agents            4  and the main one; at most 4 at once
requests         15  to the model
tokens in   221,642  84.8% of them read from the cache
tokens out    4,220
broken            2  lines, that are not counted
```

Then there is a table for each question: round by round, agent by agent, which tools took the time, how many agents worked at once, and who the end was waiting for. Two of them:

```text
Agents: each one below the one that launched it
-----------------------------------------------
agent                        first      last  worked   tokens     cost
main                      10:00:00  10:02:15    55 s  135,952  $0.0843
  Look for the slow test  10:00:10  10:00:19   9.7 s   16,710  $0.0139
  Read the tests          10:00:10  10:00:39  29.7 s   20,720  $0.0961
    Count the tests       10:00:14  10:00:29  15.8 s   20,320  $0.0101
  Write the notes         10:01:43  10:02:10  23.9 s   32,160  $0.0769

Who the end was waiting for
---------------------------
agent            time  of the work  pieces
main             25 s        32.9%       4
Write the notes  21 s        27.6%       2
Count the tests  16 s        21.1%       1
Read the tests   14 s        18.4%       2

Each moment of the work is of the one agent that the rest was waiting for.
To end sooner, begin at the top.
```

`Look for the slow test` worked for 9.7 seconds and is not in the second table. Another agent was still at work when it ended, so the session would have ended no sooner without it.

### What it all cost

```text
$ cc-past cost --by model
What it cost, by model
======================
model             sessions  requests  tokens in  tokens out      cost
claude-opus-5-6          1        13    205,532       3,620   $0.2674
claude-haiku-5-5         1         2     16,110         600   $0.0139
claude-next-1            1         1     30,010         100   unknown
total                             16    251,652       4,320  >$0.2813

> before a cost: it is more than this, because a model has no price.
```

`--by` is `day`, `project`, `model` or `agent`, and `day` if you do not say it. A day is the one of each request, on the clock of this computer. `agent` is the type of agent, such as `Explore`, and `main` is the one that you write to.

### Two sessions next to each other

```text
$ cc-past compare 5f3c 9a7b
5f3c0000 and 9a7b0000
=====================
                                5f3c0000      9a7b0000  difference
project                             shop          shop
started                     Dec 01 10:00  Dec 01 10:00
took                              2m 15s       24h 00m    +23h 58m
worked                            1m 16s        1m 00s       -16 s
waited                              59 s       23h 59m    +23h 58m
rounds                                 3             4          +1
agents                                 4             0          -4
requests                              15             7          -8
tokens out                         4,220         1,590      -2,630
tokens in                        221,642       164,472     -57,170
  new                                242            72        -170
  from the cache                 188,000       159,000     -29,000
  written to it, 5 minutes        22,900         4,900     -18,000
  written to it, 1 hour           10,500           500     -10,000
cost                             $0.2813       unknown     unknown
  what is known of it            $0.2813       $0.0843    -$0.1970
broken lines                           2             0          -2

difference: the second less the first. Every time is UTC.
```

It does not say which one is better: to spend more can be what you wanted.

### One session to look at

`cc-past page 5f3c --out session.html` writes one file. On top it has the numbers and who the end was waiting for, then a line of time with a row for each agent, and below the same in tables. With more than 20 agents it shows those that matter most, and the others open with a click. A long wait is cut short in the picture, with how long it was. It has no script and asks nobody for anything, so you can open it without a network, send it to somebody or print it. It is light or dark as your computer is, and it fits on a telephone.

The folder where you want it has to be there. If the file is there already, the new page takes its place. On this computer only you can open it, until you change that.

## Which sessions, and where they are

| Option | For | What it does |
|---|---|---|
| `--project TEXT` | `list`, `cost` | Only the projects with this in their name. Small and capital letters are the same |
| `--since DATE`, `--until DATE` | `list`, `cost` | Only what was done from that day on, or until that day, both included, as in `2026-12-01`. `list` shows the whole session if some of it was done then. `cost` only counts the requests of those days |
| `--limit N` | `list`, `cost` | Only the last sessions to end, this many, of those that are left. For `cost` too it counts sessions, and not rows |
| `--from FOLDER` | all | Where to read: a folder of Claude Code, its `projects`, or the folder of one project in there. Without it, the one that `CLAUDE_CONFIG_DIR` says, or `~/.claude` |
| `--prices FILE` | all | [What each model costs](#prices). Without it, `prices.toml` of the lab, if there is one |
| `--lab FOLDER` | all | [Where the lab is](#where-the-file-goes). Only its `prices.toml` is needed here |
| `--no-names` | all | [Numbers in place of names](#what-comes-out-and-what-does-not) |
| `--json` | all but `page` | [One object for each line](#for-a-program) |

What could not be read, what is broken and what has no price is said on standard error, and the rest goes on. A link inside of `projects` is not followed, and counts as something that could not be read. If two projects have the same session, `show`, `compare` and `page` take the one whose folder goes first by its name, and say so: with `--from` and the folder of a project you choose.

It ends with 0 if it could answer. For `list` and `cost`, to find no session like that is an answer too. It ends with 2 if it could not: there is no such folder, the session of `show`, `compare` or `page` is not there or cannot be read, the prices are wrong, or the page cannot go where you say.

`list` and `cost` read all the sessions each time, also with `--limit 1`: until then nobody knows which one ended last. On a machine of GitHub a gigabyte of them takes about three seconds, once the system has it in memory.

## What each number is

| Word | In JSON | What it is |
|---|---|---|
| worked | `working_ms` | Of an agent, the time of its *stretches*, added up. A stretch begins with a message for it: what you write, the task that it was launched with, what another agent tells it, or the notice that something has ended. It ends with the last thing that it wrote or that a tool answered to it before the next message. Tools are inside. Of a session, the time in which at least one agent worked. What overlaps counts once |
| took | `elapsed_ms` | From the start of the first stretch to the end of the last one |
| waited | `waiting_ms` | What is left: `elapsed_ms` less `working_ms`. Nearly always it was your turn. It can also be that an agent in the background had ended and nobody had told the main one yet |
| round | `rounds`, `by_round` | From one message of yours to the next one, or to the end. A message that nothing came of begins a round too |
| agents | `agents` | How many have a file of their own in the session. The main one is not counted. Those of a *workflow* are: that is a script of Claude that launches many. A *fork* is an agent that begins with all that whoever launched it knew, as the one of `/subtask` does. Its file can begin with a copy of that, which is not its own work. In a session that goes on from another one, the agents that the old one launched are not there |
| at once | `at_once` | How many agents worked at the same time, and for how long. The main one counts too, also while it waits for another, unless that one is in the background |
| requests | `requests` | How many answers of the model Claude Code wrote down. It writes one in several lines, and sometimes in several files: it counts once. An error that it writes in the place of an answer does not count |
| tokens in | In `tokens`: `input`, `cache_read`, `cache_write_5m`, `cache_write_1h` | What the model had in front: new, read from the cache, or written to it for 5 minutes or for an hour. They do not overlap |
| tokens out | In `tokens`: `output` | What the model wrote |
| cost | `cost_usd`, `cost_known_usd`, `no_price` | The tokens by your table of prices. If one model has no price, `cost_usd` is `null` and never zero, `cost_known_usd` has the part that is known, and `no_price` says which models. A screen shows `>$0.0843`: more than that |
| added up, by the clock | `total_ms`, `busy_ms` of a tool | The time from each call to its result, added up, and the time in which at least one was going on. With several agents at once, the first one can be more than the whole session |
| no end | `unfinished` | Calls without a result. They have no time |
| who the end was waiting for | `path` | All the time that the session worked, shared out without holes and without counting anything twice. When an agent waits for several, that time is of the last one to end, and so it goes inside of each one. A shorter `path` is a session that ends sooner. Making anything else faster changes nothing |
| broken | `broken_lines` | Lines that are no JSON, or that are longer than 64 MiB. The last one of a file does not count if it is being written |
| not read | `unread_files` | Files and folders of the session that could not be read. What they have is missing in every other number |
| no time | `untimed_requests` | Requests that are in no stretch, because nobody knows which message they answer. They are in the cost and not in the time |

## Prices

`cc-past` does not know what anything costs until you tell it, because prices change. You write them in a file, `prices.toml`. It has a table for each model, by its exact name, in dollars for a million tokens.

These are the public prices of Anthropic for its newest models on 2026-12-26, [as its page says them](https://platform.claude.com/docs/en/about-claude/pricing). It has those of older models too. Look there before you copy these:

```toml
# Dollars for a million tokens. Read on 2026-12-26 at https://platform.claude.com/docs/en/about-claude/pricing

[claude-fable-5-2]
input = 8.0
output = 40.0
cache_read = 0.2
cache_write_5m = 10.0
cache_write_1h = 16.0

[claude-opus-5-6]
input = 4.0
output = 20.0
cache_read = 0.2
cache_write_5m = 5.0
cache_write_1h = 8.0

[claude-sonnet-5-6]
input = 2.0
output = 10.0
cache_read = 0.1
cache_write_5m = 2.5
cache_write_1h = 4.0

# Only for requests with up to 100,000 tokens in. See below.
[claude-haiku-5-5]
input = 0.1
output = 0.5
cache_read = 0.01
cache_write_5m = 0.125
cache_write_1h = 0.2
```

- **Each model needs the five numbers**, from zero up, and nothing else. A file with a field that is missing, wrong or misspelt is refused whole, because half a table gives a cost that looks right and is not. So is a file without any model.
- **The name is the exact one.** A model that is not in the file has no price, even if its name is nearly the same. `cc-past` says which ones it misses. A name with a dot, a colon or another mark goes in quotes, as in `["model-1.5"]`. A model that is called by where it is on a disk, as one of your own can be, is a `?` in every answer, and nobody knows what it cost.
- **There is one price for each model, and it is the one of today.** So it does not know these:
  - Haiku 5.5 costs more in requests with more than 100,000 tokens in, from the cache or not: 0.50, 2.50, 0.05, 0.625 and 1, in the order of the table. With the prices above, those requests cost more than `cc-past` says.
  - Fast mode costs twice as much.
  - Inference only in the United States costs 1.1 times as much.
  - Searches on the web cost 10 dollars for each thousand, apart from the tokens.
  - What a model cost before, when you had an old session.

If you pay for Claude Code with a subscription, this is not what you paid. It is what the same tokens cost by the API.

### Where the file goes

In the folder of the lab, or anywhere if you say `--prices FILE` each time. The lab is the first of these:

1. The folder that `--lab FOLDER` says, or the variable `CC_LAB_HOME`.
2. The nearest folder with a `lab.toml`: the one where you are, or one above it.
3. The one that every user has: `~/Library/Application Support/cc-lab` on a Mac, and `~/.local/share/cc-lab` on Linux, or `cc-lab` in `XDG_DATA_HOME`.

If you have no lab, make the last one and put the file there. Then `cc-past` finds it wherever you are.

## What comes out, and what does not

**Never**: what you asked, what was answered, commands, arguments, results, files and their paths. Not on the screen, not in JSON, not on the page and not in an error. Only one part of the program sees them, [`read`](src/read.rs), and what it hands on [has no place for them](src/facts.rs). A test puts a word in every text of an invented session and looks for it in every answer.

**Always**: times, numbers, ids of sessions and agents, types of agent, how hard they were asked to think, names of models and names of tools. The name of a tool of an MCP server has the name of the server in it, and a type of agent that you made has the name that you gave it. What does not look like a name is a `?`.

**Unless you say `--no-names`**: the name of the project, which is the last folder of the place where the session began, and the description of each agent, which are the few words that Claude gave it. What looks like a key or an address of email is taken out of them, but they are words about your work. With `--no-names` they are `project 1` and `agent 1`. Use it before you show an answer to somebody. The same project can have another number in another answer.

`cc-past` only opens files to read them, and it keeps nothing. It writes one thing, the page, where you say, and refuses to put it among the files of Claude Code or where `--from` says.

## For a program

With `--json` each answer is one object for each line:

```console
$ cc-past cost --by project --json
{"by":"project","key":"shop","sessions":2,"requests":16,"tokens":{"input":252,"output":4320,"cache_read":218000,"cache_write_5m":22900,"cache_write_1h":10500},"cost_usd":null,"cost_known_usd":0.281338,"no_price":["claude-next-1"]}
```

Times are whole milliseconds, and dates are in UTC, as in `2026-12-01T10:00:00.000Z`. What nobody knows is `null`. No list is cut there, and names have up to 200 letters. Fields can be added, and none goes or changes its name.

| Command | What a line is |
|---|---|
| `cc-past list --json` | A session: `session`, `project`, `started`, `ended`, and the numbers above |
| `cc-past show 5f3c --json` | That session, with `by_round`, `by_agent`, `by_tool`, `at_once` and `path` |
| `cc-past cost --by project --json` | A group: `by`, `key`, `sessions`, `requests`, `tokens`, and its cost |
| `cc-past compare 5f3c 9a7b --json` | `a`, `b`, and `difference`, which is `b` less `a` |

[`answer.rs`](src/answer.rs) says what each field is.

## What it cannot know

- **Whether the bill says the same.** The tokens are those that Claude Code wrote down, and nobody has compared them with a bill. The lab does not trust the tokens out of these files where it has something better, and here it has to. What Claude Code asks for and does not write there is missing. At a terminal, 2.1.358 also asks for things of its own, such as a name for the session. Only the total that it writes for the whole session counts them. `cc-past` does not read it, and so says less.
- **What was special about a request.** Fast mode, long requests and older prices are not in [the table](#prices).
- **Whether the clock was right.** Every time is the one that the computer wrote in the file. If its clock was changed in the middle of a session, some times are wrong, and none is less than zero.
- **Whether an agent was waiting for you in the middle of a stretch.** Until you allow a tool or answer a question, it counts as work. The files do not tell it apart.
- **What a new version of Claude Code writes.** The format of the files is not documented, and this was written for the one of 2.1.358. A kind of message that we do not know begins nothing, so what follows counts as if the agent had not stopped.
- **Every way to wait for an agent.** If the main one waits for it with a tool that is neither `Agent` nor `Workflow`, that time is of the main one in `path`.
- **Whether forks and workflows are always like this.** With [an invented model](../cc-sim), Claude Code 2.1.358 writes them as this says. With a real one, nobody has looked. If a fork had another shape, what it copied would count as its own work, but never twice in what the session cost.
- **Agents without their session.** If the file of a session is gone and those of its agents are still there, nobody reads them.
- **Sessions that are gone.** Claude Code deletes them after the days that `cleanupPeriodDays` says in its settings, 30 if it says nothing.
