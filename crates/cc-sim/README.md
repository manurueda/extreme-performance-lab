# cc-sim

A provider that plays a script. The real Claude Code asks it, with its real tools, agents and hooks, and gets what a file says: how much, how fast, and what goes wrong. It needs no account, costs nothing and says the same each time.

It says nothing about how good or how fast a model is. It is good for what surrounds the model: Claude Code itself, tools, builds, terminals, and whether our own instruments count well. What it wrote down is known and not observed, so [`cc-profiler`](../cc-profiler) is checked against it.

## Playing a scenario

```console
$ cc-sim serve --scenario crates/cc-sim/scenarios/three-agents.toml --set dir="$PWD" --events events.jsonl
http://127.0.0.1:53121
```

And in another terminal:

```console
$ ANTHROPIC_BASE_URL=http://127.0.0.1:53121 ANTHROPIC_API_KEY=cc-sim \
    CLAUDE_CONFIG_DIR="$(mktemp -d)" claude -p "Do what the scenario says." --permission-mode bypassPermissions
```

The folder of its own keeps your configuration out of it. `--bare` does too, but it has no tools besides Bash, Edit and Read, so neither this scenario nor any with agents can use it. A key that looks real is refused with a 401 before anything else is read, and is written nowhere.

It ends when somebody stops it: with 0 if every request had its rule and every rule marked `expected` was used, with 1 if not, with 2 if it could not begin, and with 130 after Ctrl-C. `--json` prints the address and the report as JSON. `--keep-requests FOLDER` keeps every request whole and without its key, to look at what Claude Code sends: the prompts are in there, so it is only for scenarios.

`cc-sim check FILE` reads a scenario and says what is wrong with it.

## A scenario

```toml
seed = 7                       # everything that varies comes from here

[defaults]                     # these are the defaults of the defaults
first_event_ms = 50            # from the request to the first event
tokens_per_second = 1000
piece_tokens = 4               # tokens in each piece of the stream
jitter = 0                     # how much each wait varies, from 0 to 1
headers = {}                   # headers of every answer

[[limit]]                      # who asks for more in this time gets a 429 that says when to come back
name = "input"
window_ms = 60000
requests = 50                  # and input_tokens, output_tokens

[[rule]]                       # the first one that fits answers
name = "write the file"
expected = true                # the report says it if nobody ever asks for this
times = 1                      # after so many, it is as if it was not there
when = { agent = "main", turn = 1 }
answer = [
  { thinking = 200 },          # so many tokens of reasoning
  { text = "Now the file." },  # these words
  { tokens = 120 },            # so many tokens of words that mean nothing
  { tool = "Write", input = { file_path = "${dir}/a.txt", content = { "$tokens" = 500 } } },
]
usage = { input = 100, cache_read = 9000, cache_write = 200 }
first_event_ms = 800           # and tokens_per_second, headers, stop_reason: only for this one
```

An input can also have something that Claude Code has just said, such as the name of an agent: `{ "$find" = "agentId: (\\S+)" }` is the first group of that expression in the results of tools that come with the request, or in the last thing that somebody said. And for a `stop_reason` of `refusal` there is `stop_details = { type = "refusal", category = "cyber", explanation = "…" }`, without which Claude Code does not look for another model.

`${dir}` is what `--set dir=…` says. Several tools in one answer are used at the same time, if Claude Code wants.

`when` can have all of these, and all that it has must be true:

| Field | What it looks at |
|---|---|
| `agent` | `main` or `sub` |
| `turn`, `turn_from` | How many answers the conversation has with this one, or at least how many |
| `prompt`, `text` | A regular expression in the first, or in the last, thing that somebody said |
| `after_tool`, `tool_result`, `tool_failed` | The tools whose results come with this request |
| `has_tool`, `model` | A tool that the model has, and a regular expression in its name |
| `agent_type`, `class` | What Claude Code says of the agent and the request, with `CLAUDE_CODE_GATEWAY_HINT_HEADERS=1` |

And what goes wrong is one of these:

```toml
fail = { http = { status = 529, retry_after_s = 2 } }                    # also should_retry and message
fail = "refuse"                                                          # the connection ends without an answer
fail = { cut = { after_tokens = 12 } }                                   # it ends in the middle of one
fail = { error = { after_tokens = 12, type = "overloaded_error" } }      # an error comes in the middle of one
```

A request that no rule expects gets a short text that ends the work, and is reported.

## In another program

```rust,ignore
let server = Server::start(Scenario::open(path, &values)?, Options { events: Some(file), ..Default::default() }).await?;
// … ANTHROPIC_BASE_URL is server.url() …
let report = server.stop().await;
```

## The test with the real one

`tests/claude.rs` starts the Claude Code that `CC_E2E_CLAUDE` names, in a home of its own, and looks at what happened: the file, the command, the three agents, and what it tries again. It runs [on GitHub](../../.github/workflows/e2e.yml), with the version that the lab is written against, and once a week with the newest one. What the program sent and printed is kept there for two weeks.

## What it does not do

- Tokens are estimates: a word of the invented text is one, and so are four bytes of anything else. If the numbers matter, say them in `usage`.
- There is no real cache behind `cache_read`. It is what the scenario says.
- It does not look at whether a request would be right for the real provider.
- Agents that run at the same time ask in any order. Each rule counts its own requests, so tell the agents apart by their `prompt` if it matters who gets what.
