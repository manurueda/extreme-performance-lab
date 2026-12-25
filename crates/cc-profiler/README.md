# cc-profiler

Collects what Claude Code does into one file with an event on each line. It sees Claude Code from four sides, and changes nothing of what it does:

| Source | What it knows | What it costs to Claude Code |
|---|---|---|
| The stream that it prints | Requests of the main agent, piece by piece, tools, agents, retries, limits, the end | Nothing. It prints it anyway |
| Its hooks | When tools, agents and summaries begin and end | The start of a program each time. Nearly all of them go on their own, and nobody waits |
| Its telemetry | Every request of every agent, with its tokens, its cost and its first event. Waits for permissions | Little |
| The machine | Processors, memory, disks, energy, of the whole and of its processes | Nothing, but it uses the same machine |

They see the same things and say so apart. [`lab-trace`](../lab-trace) puts them together.

## Commands

```console
$ cc-profiler run --hooks -- claude -p "Do it." --output-format stream-json --verbose --include-partial-messages
```

Runs a command with everything around it. What it prints goes through as it is, and the end is the one of the command. The events are in the lab, in `data/runs/<run>/events.jsonl`, or where `--events` says. The stream is read if the command asks for `stream-json`, and without `--include-partial-messages` it does not say when requests begin. A `claude` without `-p` talks with you as always, and then only its telemetry, its hooks and the machine are seen.

```console
$ cc-profiler serve --forward http://127.0.0.1:14318
$ eval "$(cc-profiler env)"
```

A receiver for long use, on `127.0.0.1:4318`, and the variables that make each Claude Code that starts in this shell send its telemetry there. `--forward` sends it on to another one, such as the Collector of [`deploy/`](../../deploy), without what is private. If that one is not there it tries again for five minutes, at most 64 MiB wait, and what does not fit is dropped and counted. `/metrics` has the numbers of Claude Code and its own for Prometheus, and `/healthz` says that it is there. It only answers whoever calls it by a number, `localhost` or `host.docker.internal`: a web page whose name leads here gets nothing.

```console
$ cc-profiler env --check
2.1.358 (Claude Code) (/usr/local/share/claude/versions/2.1.358)
it knows everything that we use
```

Looks for the name of each variable and hook of ours inside of the installed program. It ends with 1 if one is not there.

```console
$ cc-profiler hooks --events ~/lab/hooks.jsonl
```

Prints the settings that make Claude Code start our hook, to put in `--settings` or in a file. It changes no file. `cc-profiler hook` is what they start: it writes a line, says nothing, and ends with 0 whatever happens.

| Command | What it does |
|---|---|
| `parse FILE` | The events of a stream that somebody kept |
| `sample --pid N` | How the machine and a program are, every so often |
| `probe overhead -- COMMAND` | A command with none, one or all of the sources, taking turns. With the stream of Claude Code, all has it too |
| `probe hook` | What one start of our hook costs |

## What is never written

Prompts, answers, arguments, results, commands, paths, accounts and addresses. Arguments and results leave their size and a fingerprint with the key of your lab. Of the telemetry only the attributes of [a list](src/otlp/allow.rs) stay, also in what is sent on, and `env` turns off everything that would let it say more.

## In another program

```rust,ignore
let recorder = Recorder::open(path, Some(run_id), cc_host::host_id())?.listen(|event| { /* as they come */ });
let mut what = Launch::new("claude", ["-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages"]);
what.input = Input::Bytes(prompt);
what.has_task = true;
what.stream = true;
let finished = launch(what, Arc::new(recorder), stop).await?;
```

## What was seen for real

Everything here was written from the documents first, and then corrected with what Claude Code 2.1.358 does. [`tests/claude.rs`](tests/claude.rs) and [`tests/seen.rs`](tests/seen.rs) start the real one against [`cc-sim`](../cc-sim), which knows what happened, and compare. They run [on GitHub](../../.github/workflows/e2e.yml), and once a week with the newest version. Seen like that:

- requests, tokens, tools, hooks, agents at once, agents inside of agents, one that fails and one that is stopped;
- tries after a 429, a 529 and a cut, and the end when a 400, a 401, a 529 or a cut does not go away;
- summaries that Claude Code makes by itself, because the window is nearly full or because the provider says that there is no room, those of `/compact`, and one that fails;
- the limits of a subscription, near the end and used up, with headers that we wrote;
- permissions that a rule denies, that nobody gives, that a hook or a tool of MCP gives or denies after a while, and that the mode `auto` denies because it has no classifier with our provider;
- a hook that stops a tool, and one that fails and stops nothing;
- a model that refuses, with the other model that goes on in its place, and answers without room for their end.

Not seen: anything of the real provider or of a real account, a person who answers in a terminal, and what the classifier of the mode `auto` decides when it is there. The hook `PermissionDenied` is only called in that mode.

## What it cannot know

- **When a request of a subagent began**, if only the stream is there. It says what tools the subagent used, and when it began and ended.
- **When the main agent finished**, if agents go on in the background: Claude Code holds its first result back until they have ended.
- **Whose retry it was**, when several agents ask at once: the stream does not say.
- **How much of the limits of a key is used.** The provider says it with each answer, and Claude Code tells nobody. Of a subscription it does, when that changes.
- **That a 400 was sent again.** Claude Code does it up to three times, each time with less in the request, and tells of one.
- **What an agent was asking when somebody stopped it.** No source tells of that request.
- **How large a conversation was before `/compact`**, from its telemetry: that said 2,798 tokens where there were 30,050. The stream is right. For a summary that Claude Code makes by itself both are.
- **When a hook that decides about a permission ended.** Its telemetry says that it began and nothing else, so for `lab-trace` it ends with the answer.
- **When a retry left.** The stream says how long it is going to wait, and that is what we write.
- What was still to be sent when Claude Code was ended by force. It sends every second.
- Processes that began and ended between two looks at the machine.
- Whether the provider was slow, or the network, or the queue. It only sees the time until the first event.
