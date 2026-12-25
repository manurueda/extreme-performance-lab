# cc-audit

What Claude Code has installed and configured, where each thing comes from and which one wins. It only reads.

```sh
cc-audit claude --project ~/code/app
```

It knows the documentation of Claude Code 2.1.358. A key, an event or a type that is not there is listed as unknown, and never dropped. If yours is another version it says so, with the options that `claude --help` tells and we do not know, and those that are gone.

## What it does not do

- It does not change anything of yours. It writes only what `export` and `backlog --write` are asked for.
- It does not start any MCP server or any hook. The only things that it may start are `claude --help`, `claude --version` when the place of the program does not say its version, and on a Mac `plutil`, to read the profile of an organisation. Claude Code answers both without asking anybody and without leaving a file. `machine` and `export` ask what `cc-host` asks: tools for their version, and the system.
- It does not open credentials or conversations.
- It does not say secrets. Values of variables, headers, helpers and options of plugins are replaced by `<set>` or `<empty>`, addresses keep only their host, and all other text goes through a filter. Of a key that nobody knows, only its size is said. A test puts a secret in every place and looks for it in every answer. Text that you write freely, such as the name of a skill, can still have something that no filter knows, so an inventory is private.

## Commands

All of them take `--project FOLDER` (this one if you say nothing), `--json`, and `--settings FILE_OR_JSON` to see what `claude --settings` would do. `--home` and `--managed` look at other folders than yours.

| Command | What it answers |
|---|---|
| `cc-audit claude` | Everything: installations, settings with who wins, model, effort, permissions, instructions, skills, agents, hooks, plugins, MCP servers, what skills and plugins need, the tools of Claude Code itself, and styles. If something turns fast mode on, that comes first |
| `cc-audit context` | What is in front of the model from the start of a session, and what waits until it is needed, the largest first |
| `cc-audit instructions` | Instructions that are repeated, contradict each other, name what is not there, protect something but are not always loaded, or ask for what a hook or a permission already does. With file and line, and how sure it is |
| `cc-audit hooks` | Which hooks Claude waits for, on what, with which limit, and whether they could have `async` |
| `cc-audit hooks --events data/runs/r-1/events.jsonl` | And how often they ran and how long they took |
| `cc-audit mcp --markdown` | A table of the servers, with an empty column for what you decide about each one |
| `cc-audit machine` | The machine, as [`cc-host`](../cc-host) sees it, and what could spoil a measurement on it |
| `cc-audit export [FOLDER]` | Writes `inventory.json`, `inventory.md` and `SHA256SUMS`, in `private/inventories/` of the lab if you do not say where, with the machine too |
| `cc-audit verify FOLDER` | Whether the files of that inventory are as they were. Ends with 1 if not |
| `cc-audit diff A B` | What changed between two inventories, and whether the baselines have to be repeated. Ends with 1 if something changed |
| `cc-audit backlog --write drafts/` | Drafts of experiments from what was found, by what they could take off the time to verified completion |

## How to read it

**Tokens** are bytes divided by 4. The tokenizer is not public, and other languages and code take more. `/context` in a session has the real numbers.

**Could be async** has five answers. `never` is for what decides, checks, protects or approves: we look for signs of that in the command and in its script. `could` is only for what we could read and has none of them. `perhaps` needs a person. `already` and `can not` say what they are. These are signs and not proofs: read a hook before you change it.

**Fingerprints** in an export are made with the key of the lab, because a small file with a secret could be guessed from a plain one. So two inventories can only be compared in full if they are of the same lab.

**What skills and plugins need** is what their files say in a place that is made for a program to read, and whether it is there:

```sh
cc-audit claude --json | jq '.skills[], .plugins[] | {who: (.name // .id), needs}'
```

- The programs that `allowed-tools` names, such as `gh` in `Bash(gh pr *)`, those that start its hooks, and those that start the MCP and LSP servers of a plugin. A command is read until the first thing that only a shell could work out, such as `$(…)`.
- The MCP servers in `allowed-tools` and in hooks. One that waits for somebody to accept it, or that is off, is not there.
- The plugins in `dependencies` of the manifest. Which version it asks for is said, and nobody compares it.

A skill that only says in its words that it needs something is not here, because nobody guesses from prose. What depends on a variable that we do not know, and the connectors of an account, are unknown.

**The tools of Claude Code itself** are in no file, and it is never started to ask. They are the ones of the last session that the lab has a record of, with its version and its date, without the runs of an arm that was given only some of them. If there is no record they are unknown: a session with `cc-profiler run` writes one. `cc-audit diff` says which ones came or went between two exports.

**The options of Claude Code** are those that `claude --help` tells, and [its documentation](https://code.claude.com/docs/en/cli-reference) says that there are more. `cc-audit claude --json` has them under `options`, and `cc-audit diff` says which ones came or went after an update.

**A draft** of the backlog is valid, but it is not ready: its first lines say what was found and which files a person has to write. Fast mode is off in every arm.

## What it cannot know

- What Claude Code itself puts in front of the model, apart from the names of its tools, the skills that it brings, and the connectors of an account.
- The tools of an MCP server and their size, because it starts none. `cc-mcp` measures that.
- What was chosen inside of a session, such as `/model`.
- Some things are not documented, and are as we have seen them: the servers of the user in `~/.claude.json`, the format of `installed_plugins.json`, that `env` in the settings wins over the shell, and the name of the folder with the memory of a project.
- Whether two sentences mean the same. The rules look at words, in English and in Spanish.

## As a library

```rust
let places = cc_audit::Places::of(project, None, std::env::vars().collect())?;
let audit = cc_audit::audit(&places, None)?;
println!("{}", audit.inventory.mind.model);
```
