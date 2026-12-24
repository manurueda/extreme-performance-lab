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

## What it cannot know

- **When a request of a subagent began**, if only the stream is there. It says what tools the subagent used, and when it began and ended.
- **When the main agent finished**, if agents go on in the background: Claude Code holds its first result back until they have ended.
- **Whose retry it was**, when several agents ask at once: the stream does not say.
- **When a retry left.** The stream says how long it is going to wait, and that is what we write.
- What was still to be sent when Claude Code was ended by force. It sends every second.
- Processes that began and ended between two looks at the machine.
- Whether the provider was slow, or the network, or the queue. It only sees the time until the first event.
