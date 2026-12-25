# cc-mcp

What MCP servers cost, whether they can be trusted, whether one can take the place of another, and how to share them between sessions. It is a server too, for looking for things in code.

It speaks both ages of the protocol, the one that begins with `initialize` (`2024-11-05` to `2025-11-25`) and the one without a beginning (`2026-07-28`), over programs (stdio) and over streamable HTTP. It uses no SDK.

**It starts nothing that you do not name.** `catalog` and `audit` only read settings until you say `--start NAME`. To name a server in `load`, `compare` or `probe` is to allow starting it. No command prints the value of a variable or of a header.

## What there is

```console
$ cc-mcp catalog                      # those that Claude Code has here
$ cc-mcp catalog --start docs         # and starts that one, to see its tools
$ cc-mcp catalog --config servers.json --start all --json
```

It finds those of the user, of the project, of an organisation (`managed-mcp.json` and `managedMcpServers`) and of the plugins that are on, and says in which file each one is and which plugin brings it.

For each server: who wins if two have the same name, how it starts, which age it speaks, how long it needs, and for each tool its size, its tokens (estimated: one for every 3.5 bytes) and what it says that it does. Nothing of it is used.

## What is wrong

```console
$ cc-mcp audit --start all --usage data/runs/*/events.jsonl
docs: optimise
  because @example/docs with no version: tomorrow it can be other code, and nobody will have read it
  warning (origin): @example/docs with no version: tomorrow it can be other code, and nobody will have read it
```

With `--usage` it also says how each tool was used in those runs, and always what each server needs:

```console
docs: keep
  because nothing that matters was found
  needs the program docs-server: it is there
  needs the variable DOCS_TOKEN: it is not there
  goes to: unknown, a program can go wherever it wants, and its settings do not say where
  uses in real runs:
  - search: 42 times, failed 2, answers p50 3.1 KiB (~907 tokens) and at most 48 KiB (~14044 tokens), took p50 120 ms and p95 640 ms
  - delete: 0 times
```

The tokens of the answers are estimated from their bytes, as those of the schemas. If several sources say how large one answer was, the largest counts: the stream only has what Claude Code put in place of an answer that was cut, so records of the stream alone never show one. The size of an answer in blocks is that of their text. Records from before 2026-12-25 have the JSON around it too, with a bar before each quote and new line, so near a limit they can say too much. The times are those of the real calls, as Claude Code or its telemetry said them. If nobody did, they are from the moment when a call was seen until its answer was, with a `~`. A p95 needs 20 calls. What the records do not say is `unknown`, with the reason, and runs with the real provider are never counted together with simulated ones.

It looks at where each server comes from, limits of time, what may not be tried again, tools that write or that do not say it, tools that two servers have, what several tools of one server say again, [what its answers cost](#what-its-answers-cost), [how it does with several calls at once](#how-fast-it-is), what does not fit in what the model sees, and text that looks like an order to the model and not like a description. For each server it proposes one of `keep`, `optimise`, `load on demand`, `replace` or `retire`, with its reasons. Warnings can make it `optimise`, and notes alone never change a proposal. It changes nothing. It ends with 1 if something is serious. Who published what is installed, and which login a server has, is in [`cc-audit`](../cc-audit).

### What its answers cost

These need `--usage`, and the first also `--start`. A tool that nobody used, or whose sizes nobody says, gets nothing.

- **Large, and nothing asks for less** (`answers`). A warning if an answer has more than 10,000 tokens, and nothing in the input reads like a limit, a page, a cursor, an offset, a filter, a range or fields. We took 10,000 because there Claude Code itself warns, whatever its settings say. With 20 sizes or more it is the p95, so that one odd answer is no habit. With fewer it is the largest one. If something in the input does ask for less, it is only a note.
- **Seen only in part** (`cut`). Claude Code [says in its documentation](https://code.claude.com/docs/en/mcp#mcp-output-limits-and-warnings) that it puts an answer of text in a file if it has more than 50,000 characters, or more than 25,000 tokens (`MAX_MCP_OUTPUT_TOKENS`). The model then sees a message with the name of that file, so the whole answer can still be had, with more calls. A tool can raise that for itself with [`_meta["anthropic/maxResultSizeChars"]`](https://code.claude.com/docs/en/mcp#raise-the-limit-for-a-specific-tool), up to 500,000 characters, and the audit goes by what it asks for. An error with more than about 11,000 characters keeps the first 5,000 and the last 5,000, and nothing says that the rest is kept. Over a limit it is a warning, and over four fifths of it a note. If nobody has started the server to see what its tools ask for, an answer over the limit is only a note. An error is a warning also then, because its limit does not depend on the tool. We have read this, on 2026-12-25, and not measured it.
- **Without a form** (`structure`). One note for each server: how many of its tools have no `outputSchema`. Only from `2025-06-18` on, because before nobody could say it. It needs `--start` and no `--usage`.

What it takes for a character is a byte, so in a language with other letters there are fewer characters than it says. By our estimate of tokens, 50,000 characters always come before 25,000 tokens. If somebody has set `MAX_MCP_OUTPUT_TOKENS` lower, answers were cut before, and the audit does not know it. The records do not say whether an answer was a picture, and for those neither the tokens nor the limit of characters are true.

**What several tools say again** (`repeats`) is what has 100 tokens or more in the input of one tool and is the same in another. The protocol has no way to say it once. It is a note, and a warning if it is 1,000 tokens in all and `alwaysLoad` puts them in every session.

## How fast it is

```console
$ cc-mcp load docs --at-once 1,2,4,8 --calls 200 --cases cases.toml
$ cc-mcp probe start docs --repeats 20 --proxy
$ cc-mcp probe session docs --cases cases.toml --session new --at-once 8
$ cc-mcp probe session docs-rust --cases cases.toml --same-as docs
```

`load` needs at least as many `--calls` as the most `--at-once`, and refuses anything else. It only uses tools that say that they only read and that they stay inside, and that need no arguments. Others have to be in a file that you write, and to write a tool there is to allow it:

```toml
[[case]]
tool = "search"
arguments = { query = "timeouts" }
```

`probe session` does the cases one after another, and that is one round. Each round begins a session, or all are in one (`--session kept`). With `--over http` the server is a program that prints its address, as `test-server --http 0` does. With `--same-as` it compares both servers first, and measures nothing if they do not answer the same.

Give what `load` printed to `audit`, and each server says from how many calls at once it does no more in each second, and from how many it begins to fail:

```console
$ cc-mcp load docs --cases cases.toml > load.jsonl
$ cc-mcp audit --load load.jsonl
docs: keep
  because nothing that matters was found
  several at once:
  - search (modern), with 1, 2, 4, 8: no faster from ~4, fails from none of them
```

A tenth more calls in each second counts as faster, and less can be noise. The numbers with failures do not count for that. If it was still faster with the most that was tried, or if it fails with the fewest too, the answer is `unknown`, with the reason. To begin to fail is a warning. That one alone is as fast as several is a note: [several processes](#sharing-servers) can help. Without measures each server says `not measured` and the command that would do it, or that no tool says that it only reads, so that `load` needs `--cases`.

All of them print a [`Measure`](../lab-core/src/measure.rs) for each thing:

| Probe | Metrics |
|---|---|
| `mcp.load` | `call_ms` and `answer_bytes` of each good call, and `calls_per_s`. Failures are counted apart: `tool error`, `protocol error`, `timed out`, `lost` |
| `mcp.start` | `ready_ms` until it has answered the first question, `list_ms` for its tools, `start_ms` for all of it, and how many `tools` it has. `via` says whether it was `alone` or through the `proxy` |
| `mcp.session` | `round_ms` of each round, with the start of the session and its list of tools if it is a new one, and without its end. `ready_ms` of each start, `call_ms` of each call, and `rounds_per_s` of all of it, ends too |
| `mcp.twice`, `mcp.cancel`, `mcp.limit` | Those of [whether it obeys](#whether-it-obeys), and [what each number is](../../docs/metrics.md#what-a-server-obeys) |

## Whether it obeys

A lost answer, a person who presses a key and a limit of time end in the same questions: does the server stop, does it go on answering, and may somebody ask again? `audit` says what the tools say of themselves, and calls nothing. In one line for each server it names those that write and do not say that they can be repeated, because nobody, neither a client nor a script, may try those again without looking first. It also names those that contradict themselves, such as one that only reads and can destroy.

`probe obeys` tries it with real calls, of the same tools that `load` may use:

```console
$ cc-mcp probe obeys docs --cases slow.toml --only-cases
mcp.twice 1 modern docs sleep stdio  same_answers 1.0
mcp.cancel 1 modern docs sleep stdio  cut_after_ms 200.5  next_ms 1.4  late_answers 0.0  listened_ms 3306.4  cpu_after_ms 0.0  alive 1.0
  after that it used 0 ms of a processor in 3.31 s. Whether it goes on with work that only waits, nobody can see from outside
mcp.limit 1 modern docs sleep stdio  cut_after_ms 200.4  next_ms 1.4  next_call_ms 1502.5  late_answers 1.0  late_ms 1301.1  alive 1.0
```

That is what it says to whoever watches. The measures, with the same numbers, go to standard output. Here a call takes 1.5 s, and the server obeys. It is `test-server`, and one of our tests compares these lines with what comes out.

- **`mcp.twice`**: the same call twice, only of a tool that says that it reads or that it can be repeated. Both answers are compared as `compare` does, without what the `change` of the case takes away.
- **`mcp.cancel`**: a call is cancelled after `--after` milliseconds, or in the middle if a whole one is shorter. In the old age, and over stdio, that is `notifications/cancelled`. Over HTTP in the new age it is closing the connection, and then nobody can hear whether an answer comes.
- **`mcp.limit`**: we stop waiting after the same time and tell nobody, as a client that gives up. Its answer may come late, and it must not pass for the answer to something else. The next call has to be answered.

A tool that writes and does not say that it can be repeated is called **once** in all, and that call is cancelled in the middle, so write it in the file only if that does no harm. A call that ended before we cut it proves nothing, and is `unknown`: use arguments that take longer.

It ends with 1 if something is in `failures`: it `died`, gave `the answer of another call`, did not answer the next question in time (`timed out`), or a tool that says that it can be repeated gave `another answer`. The protocol promises the same effect there and not the same words, so what changes each time belongs in a `change`. An answer to a cancelled call is only a note: the protocol says that a server *should* not send it, and allows it for what cannot be cancelled.

What a server goes on doing by itself after a cancellation, the protocol does not show. If it is a program that we started, `cpu_after_ms` says how much of a processor it still used. A lot of it means that it went on. Nothing does not mean that it stopped: it can be waiting for a network or a disk.

**What Claude Code does.** Its [documentation](https://code.claude.com/docs/en/mcp#mark-tools-that-are-safe-to-call-twice) says that it repeats a call that was pending when a connection closed, once and on a new connection, only over HTTP or with a connector of claude.ai, and only if the tool has `readOnlyHint` or `idempotentHint`. Any other call fails. A program that ends in the middle of a session is not started again until somebody reconnects it, and with `claude -p` it is started at its next call. A call has about 28 hours (`MCP_TOOL_TIMEOUT`, or `timeout` of the server), and ends before if nothing comes for 30 minutes over stdio or for 5 over HTTP. Over HTTP, each request has 60 seconds to begin to answer. We have read this, on 2026-12-25, and not measured it.

## One in place of another

```console
$ cc-mcp compare docs docs-rust --cases cases.toml
```

It compares tools, schemas and answers. A difference *breaks* a client, is *harmless*, or is *unclear*, which is what nobody can tell from outside. What is different each time and does not matter is said in the case:

```toml
[[case]]
tool = "search"
arguments = { query = "timeouts" }
change = [
  { at = "/structuredContent/took_ms", drop = true },
  { at = "/structuredContent/results", sort = true },
  { find = "[0-9a-f]{40}", put = "COMMIT" },
]
```

The answer is `yes` only if nothing breaks, nothing is unclear, and every tool has a case with the same answer. If not, it ends with 1.

## Sharing servers

Claude Code starts every server again for each session. With this it starts a small `shim`, and the servers live in a daemon. Say which ones in `mcp.toml` of your lab:

```toml
[servers.docs]
command = "docs-server"
args = ["--stdio"]
env = ["DOCS_TOKEN"]      # variables that it gets from each session, by name
cache = { search = 300 }  # tools whose answers can be given again, and for how many seconds
# folder = "/some/where"  # without it, the folder of each session
# private = true          # each session has its own
# processes = 4           # so many at once, if each request stands on its own
```

and in the settings of Claude Code:

```json
{ "mcpServers": { "docs": { "command": "cc-mcp", "args": ["--lab", "/path/of/your/lab", "shim", "docs"] } } }
```

The shim starts the daemon if there is none (`cc-mcp proxy run`), and `proxy status` and `proxy stop` do what they say. If there can be no daemon, the shim becomes the server itself.

- **Who shares.** Two sessions use the same process only if the server, its command, its arguments, its variables and its folder are the same. If one has another token, it has another process, another state and another cache. A server only gets the variables that you name and those that say where things are, such as `HOME` and `PATH`.
- **What goes to whom.** Requests get a number of ours and come back with their own. Progress, cancellations and subscriptions go only to whoever they are of. A change of the tools goes to all. A line of a log does not say whose it is, so with several sessions nobody gets it.
- **Several processes.** A server with one thread makes everybody wait in a row. With `processes = 4` a use of a tool, a resource or a prompt goes to a process that is free, and one more starts when there is more to do than processes. Nobody waits for it. Lists and subscriptions stay with the first one, and whoever asks something back in the new age gets the answer in the same process. Two calls that follow each other can go to two processes, so it is only for a server that remembers nothing. It is never guessed, and with `private = true` it is an error.
- **What a server asks.** A shared one hears that its clients can do nothing, because it could not say which one it means. If yours needs to ask for something, such as a form or the folders of the project, say `private = true`.
- **When a server dies.** Whoever waited hears error `-31001`, "nobody knows what it did", and decides. Only lists and tools with a cache are asked again by themselves. The next request finds another server. One that dies three times in 30 seconds rests.
- **Who does not read.** What waits for a client has 64 MiB at most, and then the daemon hangs up on it, so that one that is stuck neither stops the others nor takes the memory of the machine. The same is the most that waits for a server that does not listen: the next request hears `-31003`.
- **When the daemon dies.** The shim says the same about what was lost, looks for another daemon, and the session goes on.
- **Not every server can be shared.** One that remembers things between calls (an open browser, a current page) mixes up its sessions, and nothing in the protocol says so. That is why nothing is shared unless you write it here.

The daemon listens on a Unix socket in a folder that only you can open. A command never comes through it, only the name of a server that is in your file.

## Being a server

```console
$ cc-mcp serve --root path/of/the/code
```

`search`, `symbols` and `references` over [`cc-index`](../cc-index), with filters, pages and structured answers. The files are looked at again before each answer, and each one says which revision it is about.

`cc-mcp archive-server --records fixtures/EP-06/source/records.jsonl` is the server of the task [EP-06](../../fixtures/EP-06) written again with the same library. `compare` proves that it answers as the original, and [EXP-P18](../../pieces/experiments/EXP-P18.toml) measures what that is worth. It is the example, and not `serve`, because `serve` has no original.

## Trying it

`cc-mcp test-server` speaks both ages, also over HTTP (`--http 0`), and misbehaves as you ask: `--shy`, `--silent`, `--slow-start`, `--loops`, `--noisy`, `--lies`, `--forgets`, `--stays`, `--busy`, `--ignores-cancel`, `--dies-when-cancelled`, `--deaf`, `--mixes-up`, `--says-idempotent`, and tools that are slow, huge or that kill it. Our tests are made with it.

With the reference servers, which need Node 24 or later and no credentials:

```console
$ cat > servers.json <<'JSON'
{ "mcpServers": {
  "everything": { "command": "npx", "args": ["-y", "@modelcontextprotocol/server-everything@2.5.0", "stdio"] },
  "old":        { "command": "npx", "args": ["-y", "@modelcontextprotocol/server-everything@2026.8.31", "stdio"] },
  "files":      { "command": "npx", "args": ["-y", "@modelcontextprotocol/server-filesystem@2.5.0", "/tmp"] },
  "files-old":  { "command": "npx", "args": ["-y", "@modelcontextprotocol/server-filesystem@2026.8.31", "/tmp"] }
} }
JSON
$ cc-mcp catalog --config servers.json --start all
$ cc-mcp compare files-old files --config servers.json
```

[`real-tools.yml`](../../.github/workflows/real-tools.yml) does this and more each week, with the servers of both ages, over programs and over HTTP. `tests/claude.rs` starts two sessions of the real Claude Code against [`cc-sim`](../cc-sim), that share a server through the shim, [on GitHub too](../../.github/workflows/e2e.yml).

The time of `npx` has the download in it. To measure a server, install it first and start it with `node`.

## What it cannot know

- **Whether a server is honest.** What a tool says about itself is not checked by anybody. `audit` finds words that look bad, and a person has to read them.
- **What the model really has in front.** With tool search, Claude Code only loads names and instructions at first. The tokens here are of all the tools, and estimated.
- **Servers that want a login.** It does not read the credentials of Claude Code, so a server with OAuth says 401 here. It does not run a `headersHelper` either.
- **The oldest HTTP (`2024-11-05`), SSE and WebSocket** are recognised and not spoken.
- **Servers of claude.ai** are not in the catalogue: they are not written on this computer. Neither are those in a bundle of a plugin (`.mcpb`), and that is said.
- **What a plugin asks when it is installed** (`${user_config.…}`) is not read, so a server that needs it does not start from here.
