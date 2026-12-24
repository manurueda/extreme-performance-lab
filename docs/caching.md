# The cache of prompts

The model remembers nothing between two requests. Claude Code sends the whole conversation every time, and a long task is hundreds of requests. What makes that bearable is that the provider keeps what it has already read. When that works, nearly all that is in front of the model is read from the cache. When something breaks it, a turn reads everything again: it takes longer, it costs more, and it eats the limits.

Claude Code takes care of the cache by itself. What is ours is not to break it.

## How it works

- **It is a prefix, and it has to be the same.** The provider compares a request from its beginning. From the first thing that differs, everything is read again. [The order](https://platform.claude.com/docs/en/build-with-claude/prompt-caching) is tools, system prompt, messages.
- **Claude Code puts first what changes least**: [its instructions and tools, then `CLAUDE.md` and the memory, then the conversation](https://code.claude.com/docs/en/prompt-caching).
- **It is of one model.** Another model, or fast mode, has another cache. With some models so does another effort.
- **It does not last.** Five minutes or one hour without being used, and each use begins the count again.
- **It is not only yours by folder, but nearly.** The prompt says where it is working, so two folders have two prefixes. That is what happens with two worktrees.
- **A subagent begins a cache of its own.** A fork reads the one of its parent.

Prices change and are in [the official table](https://platform.claude.com/docs/en/about-claude/pricing). In short: writing costs more than plain input, more still for one hour, and reading costs a small part of it.

## What breaks it, and what does not

| Breaks it | Does not |
|---|---|
| Another model in the middle of a task | Editing a file that Claude has read |
| Another effort, with some models | Editing `CLAUDE.md`: it is not read again until `/clear`, `/compact` or another session |
| MCP servers that come and go, if their tools are loaded from the beginning | The same servers with their tools loaded on demand |
| Denying a whole tool, if tools are loaded from the beginning | Another permission mode |
| Compacting: the conversation is another one | Using a skill or a command |
| A new version of Claude Code, once | Rewinding |

[The whole list is in the official document](https://code.claude.com/docs/en/prompt-caching), and it changes with versions. We believe it and measure anyway.

## What can be seen from here

| What | Where |
|---|---|
| Tokens read, written and neither, of each request | `cache_read_tokens`, `cache_write_tokens` and `input_tokens`. They do not overlap, and what the model had in front is the sum |
| The part that came from the cache | `cache_share` |
| For how long each one was written | Claude Code tells the ones of five minutes from those of one hour |
| Which request missed | One that writes about as much as the one before had in front, and reads little |
| Why it missed | An estimate. Claude Code gives a likely cause in `/usage`. We see what happened just before: a compaction, another model, a pause |
| Whether the provider still has it | Nobody knows until the next request |

A high `cache_share` is not the goal. A task with twice the turns has a better share and takes longer. The goal is `tvc_ms`, and the share says why it moved.

## How to measure it

**Cold and warm are two experiments.** `schedule.cache` says which one, and a table never mixes them. Nobody can empty the cache of a provider, so a cold run is one whose prefix is new, and a warm one comes after another run with the same prefix and before it is forgotten. [`cc-prompt`](../crates/cc-prompt) says how much of two prefixes is the same.

**Compare with the same context.** If a variant has a shorter `CLAUDE.md`, it changes the context and the cache at once. To know which of the two helped takes one more arm.

**Mind what an arm leaves to the next one.** Two arms with the same prefix warm each other. If that is not what is asked, they need folders of their own, which is what `cc-bench` gives them.

## What tends to help

These are ideas to test, and each has an experiment in [`experiments/`](../experiments). They are not advice until it has an answer.

1. Choose the model and the effort at the beginning, and leave them.
2. Leave out of the instructions what changes by itself: dates, states, counters, lists that somebody generates.
3. Load tools and documents when they are needed, so that they come after the prefix and not inside of it.
4. Compact between two pieces of work, not in the middle of one.
5. With pauses of more than five minutes, try the cache of one hour for the subagents too.

## Official documents

- [Prompt caching in the API](https://platform.claude.com/docs/en/build-with-claude/prompt-caching)
- [How Claude Code uses it](https://code.claude.com/docs/en/prompt-caching)
- [What each request costs](https://code.claude.com/docs/en/costs)
- [Which tokens count towards the limits](https://platform.claude.com/docs/en/api/rate-limits)
