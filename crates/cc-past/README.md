# cc-past

Where the time and the money of the sessions of Claude Code that you already had went: how long Claude worked and how long it waited for you, what each agent did, which tools took the time, and what it cost. It reads the files that Claude Code leaves for each session, so nothing has to run again.

```sh
cc-past list
```

Two things hold in every answer:

- **Nothing that was said comes out**: no question, no answer, no command, no result and no path, not even in an error. What does come out is the name of the project, which is the last folder of the place of work, and what each agent, type of agent, tool and model is called. With `--no-names` neither the project nor what somebody wrote about an agent does.
- **It only reads.** It changes nothing in the folder of Claude Code, starts nothing and asks nobody. The only file that it writes is the page that you ask for, and not in that folder.

It keeps nothing between one time and the next, so it reads the files again each time. `list` and `cost` read those of all the sessions, also with a filter, and the other commands only those of the sessions that you name. On a machine of GitHub with Linux and four processors, built with `--release`, a session of 200 MB in one file takes less than a second and 17 MB of memory, one of 236 MB with 150 agents takes less than half a second and 40 MB, and ten sessions with 1.2 GB in all take less than two seconds and 72 MB.

## Commands

| Command | What it answers |
|---|---|
| `cc-past list` | Your sessions, from the newest to the oldest |
| `cc-past show SESSION` | One of them from the inside |
| `cc-past cost --by day` | The money and the tokens, added up by `day`, `project`, `model` or `agent` |
| `cc-past compare SESSION SESSION` | Two of them next to each other, and how much more the second one has |
| `cc-past page SESSION --out FILE` | A page to look at one of them, as one file that opens by itself |

A session is said by its id or by the beginning of it. If several begin so, it says which ones.

| Option | With | What it does |
|---|---|---|
| `--from FOLDER` | all | Where the sessions are. Without it, `projects` in the folder of Claude Code: that of `CLAUDE_CONFIG_DIR`, or `~/.claude` |
| `--prices FILE` | all | [What each model costs](#prices). Without it, `prices.toml` of the lab, if it is there |
| `--lab FOLDER` | all | The folder of the lab. Without it, that of `CC_LAB_HOME`, the nearest one above with a `lab.toml`, or the one that every user has |
| `--no-names` | all | Numbers in place of names, [to show it to others](#to-show-it-to-others) |
| `--json` | all but `page` | One object on each line, with [every number as it was counted](src/answer.rs) |
| `--project TEXT` | `list`, `cost` | Only the projects whose name contains this, in capital letters or not |
| `--since DATE`, `--until DATE` | `list`, `cost` | Only from that day on, and until that day, which is in too. It can be a moment with its zone, such as `2026-12-01T10:00:00Z` |
| `--limit N` | `list`, `cost` | Only the newest N sessions of those that are left |

Hours and days are those of the zone of your computer, or of `TZ`. In JSON, dates are in UTC. It ends with 0, or with 2 if it could not: a session that is not there, a date that is not one, a table of prices that is broken. What you should know of an answer, such as a file that could not be read, goes to standard error.

The sessions below are invented.

### `list`

```console
$ cc-past list
began             session   project     took   worked   waited  rounds  agents            cost
2026-12-03 14:00  d19a63c4  docs        30 s     30 s     0 ms       1       0         $0.1326
2026-12-03 12:00  0be4d2a9  shop      1m 35s   1m 35s     0 ms       1       0         $0.1326
2026-12-02 16:00  c81d77f0  web       1h 24m  11m 40s   1h 13m       2       0         $0.1606
2026-12-01 10:00  5f3c0a1e  shop     46m 50s  16m 50s  30m 00s       2       4  at least $1.09
without a price: claude-haiku-5-5
left out: 1 broken line of 1 session
```

`took` is from the first moment in which somebody worked to the last one. `worked` is the part in which at least one agent did, and `waited` is the rest: Claude was waiting for you. With `--since` and `--until` it has the sessions that worked at some moment of that time, each one whole.

### `show`

```console
$ cc-past show 5f3c
Session 5f3c0a1e-0000-4000-8000-0000000000e1
  project         shop
  began           2026-12-01 10:00:00 CET
  ended           2026-12-01 10:46:50 CET
  took            46m 50s
  worked          16m 50s, 35.9%
  waited for you  30m 00s, 64.1%
  rounds          2
  agents          4, and at most 5 at once with the main one
  requests        17
  tokens          204 in, 39,100 out, 374,800 read from the cache, 109,700 written there for 5 minutes and 0 for an hour
  cost            at least $1.09
  without a price: claude-haiku-5-5

Rounds, each one until you wrote again
  n     began     took   worked  requests              cost
  1  10:00:00  44m 10s  14m 10s        14  at least $0.8345
  2  10:44:10   2m 40s   2m 40s         3           $0.2567

Agents, each one below whoever launched it
  agent                          type                began   worked  requests  tools  in + cache     out     cost
  main                           main             10:00:00  16m 50s         7      7     253,284   7,700  $0.4891
    Read how the cart adds up    Explore          10:01:31   3m 37s         2      1      42,124   4,800  $0.1530
    Mend the discount            general-purpose  10:01:31  10m 09s         4      3      99,948   8,900  $0.2707
      Look for who else uses it  shop-reviewer    10:02:31   6m 04s         2      1      44,024   5,600  $0.1785
    Write the tests of the cart  general-purpose  10:01:32   5m 23s         2      0      45,324  12,100  unknown

Tools, and what ran at the same time is added up
  tool   calls  failed  unfinished  longest   in all
  Agent      4       0           0  10m 12s  25m 32s
  Bash       5       1           0   2m 30s   7m 35s
  Edit       2       0           0      1 s    1.3 s
  Read       1       0           0   200 ms   200 ms

How many worked at once
  agents      for  share
       0  30m 00s  64.1%
       1   6m 41s  14.3%
       2   3m 05s   6.6%
       3   1m 41s   3.6%
       4   2m 46s   5.9%
       5   2m 37s   5.6%

For whom the end was waiting while somebody worked
  agent                         for  share
  main                       6m 41s  39.7%
  Look for who else uses it  6m 04s    36%
  Mend the discount          4m 05s  24.3%
```

### `cost`

```console
$ cc-past cost
day         sessions  requests  input  output  cache read  5m write  1h write            cost
2026-12-03         2         4     48   6,800      90,000    22,200         0         $0.2652
2026-12-02         1         3     36   4,300      75,000    11,900         0         $0.1606
2026-12-01         1        17    204  39,100     374,800   109,700         0  at least $1.09
total                       24    288  50,200     539,800   143,800         0  at least $1.52
without a price: claude-haiku-5-5
cc-past: 1 line is broken, and nobody knows what it cost
$ cc-past cost --by model
model             sessions  requests  input  output  cache read  5m write  1h write            cost
claude-opus-5-6          4        22    264  38,100     507,800   130,500         0           $1.52
claude-haiku-5-5         1         2     24  12,100      32,000    13,300         0         unknown
total                             24    288  50,200     539,800   143,800         0  at least $1.52
without a price: claude-haiku-5-5
cc-past: 1 line is broken, and nobody knows what it cost
```

A request that several sessions have, because one of them was taken up again in another one, counts once, in the one that ended first. With `--since` and `--until` only the requests of that time count, also those of a session that began before it. A session can be in several days, or use several models. Then nobody can add up the column `sessions`, and the total has nothing there.

`5m write` and `1h write` are the tokens that were put in the cache for five minutes and for an hour.

### `compare`

```console
$ cc-past compare c81d 5f3c
                      c81d77f0          5f3c0a1e  difference
project                    web              shop
began         2026-12-02 16:00  2026-12-01 10:00
took                    1h 24m           46m 50s    -37m 30s
worked                 11m 40s           16m 50s     +5m 10s
waited                  1h 13m           30m 00s    -42m 40s
rounds                       2                 2           0
agents                       0                 4          +4
requests                     3                17         +14
input                       36               204        +168
output                   4,300            39,100     +34,800
cache read              75,000           374,800    +299,800
5m write                11,900           109,700     +97,800
1h write                     0                 0           0
broken lines                 1                 0          -1
unread files                 0                 0           0
cost                   $0.1606    at least $1.09     unknown
without a price: claude-haiku-5-5
```

The difference is what the second one has more. If the cost of one of them is not known whole, nobody knows the difference either.

### `page`

```console
$ cc-past page 5f3c --out page.html
the page of the session 5f3c0a1e is written: 24.2 KiB
```

It has the numbers on top, then a line of time with a row for each agent, and below the same in tables. It asks the network for nothing. The file is written whole or not at all, and what was there with that name is replaced.

## What each number is

- **Working.** An agent works in *stretches*. One begins with a message for it: what you write, the errand with which an agent is born, a message of another agent, or the notice that something has ended. It ends with the last thing that the agent did before the next message. The main agent is one more.
- **What overlaps counts once.** If four agents work for a minute, the session worked for a minute, and each one of them too. So `worked` of the agents adds up to more than that of the session.
- **A round** goes from a message of yours to the next one.
- **A request** is one time that a model was asked, though its answer takes several lines of the file. The errors that Claude Code writes itself are none.
- **`in + cache`** are the tokens of the input, those that were read from the cache and those that were put in it. They have different prices, and `--json` has them apart.
- **A tool** takes from its call to its result. A call without a result is `unfinished`, and has no time.
- **How many worked at once** has the main agent in it. With 0, Claude waited for you.
- **For whom the end was waiting** gives each moment of work to one agent, so it adds up to `worked`. While the main agent waits for several, the moment is of the one that ends last, and so on inside of that one. To make that session shorter, begin with the first of that list. With `--json`, `path` has each piece with its hour.

## Prices

What a model costs is in a table that you write, in dollars for a million tokens, with the name of the model exactly as `cc-past cost --by model` says it. These are an example, so look at what you pay:

```toml
[claude-opus-5-6]
input = 4.0
output = 20.0
cache_read = 0.2
cache_write_5m = 5.0
cache_write_1h = 8.0
```

It goes in `prices.toml` in the folder of the lab, or wherever `--prices` says. Nobody ships one, because prices change, and an old one would give a number that looks right.

A model that is not in the table, or that has no price for a kind of token that it used, has a cost that nobody knows. Then the cost is `unknown`, or `at least $1.20` if a part of it is known, and below is which models have no price. It is never a zero. The price of today is used for all that is there, also for what was asked when it was another one, and a subscription is not paid by the token: then it says what the same would have cost.

## To show it to others

```sh
cc-past show 5f3c0a1e --no-names
cc-past page 5f3c0a1e --no-names --out page.html
```

Projects are `project 1`, `project 2`, agents `agent 1`, `agent 2`, the types of agent that Claude Code does not bring itself `type 1`, and the tools of MCP servers `mcp tool 1`. In one answer the same name has the same number, and in another one it can have another. What stays are the hours, the numbers, the models, the names of the tools of Claude Code, and the ids of sessions and agents, that say nothing by themselves.

## What is broken, and what is there twice

- **A line that is broken** is counted, left out and said, and the rest goes on. The last line of a session that somebody is still writing is not broken.
- **A file that cannot be read** is said on standard error, and the others go on. `unread_files` in JSON says how many there were.
- **A session that was taken up again** begins with a copy of the old one. `list`, `show` and `compare` give each one whole, and `cost` counts what both have once. So the costs of a list can add up to more than those of `cost`.
- **A session that is in two folders** is twice in a list. `show` takes the one that was written last, and says so.

## What it cannot know

- **What the format will be tomorrow.** Nobody documents these files. This is how they were seen with Claude Code 2.1.358, and what is not known in them is passed over. If another version writes something else, a number can be missing without a warning.
- **What you did while Claude waited.** Reading, thinking and sleeping are the same `waited`.
- **What Claude did after a command with a slash.** Such a command is not a message for it in the file, so what came after counts with the message before, and that stretch can look longer than it was.
- **How long tools took together.** `in all` adds up calls that ran at the same time, so it can be more than the session took. The time of an `Agent` is that of the whole agent.
- **When a tool really began.** A call takes from its line in the file to that of its result, with all that was in between, such as somebody who had to allow it.
- **What a clock did.** The hours are those of the computer. If its clock was put back, a stretch can look shorter, and never less than nothing.
- **What is not there any more.** A session whose files were deleted is in no sum.

## As a library

```rust
let past = cc_past::Past::open(&folder)?;
let told = past.show("5f3c0a1e", &cc_past::prices::Prices::read(&table)?)?;
println!("{} ms", told.answer.summary.working_ms);
```
