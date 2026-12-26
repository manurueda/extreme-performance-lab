# Metrics

Every number of the lab has one name and one meaning, and this is the list. In a record, each one is known, estimated with its method, or unknown with its reason. The unit is at the end of the name.

## Whole task

| Name | What it is |
|---|---|
| `tvc_ms` | From t0, when Claude Code gets the prompt, to t1, when every check has passed. It has everything inside: starting, permissions, thinking, tools, agents, builds, retries and the checks. Only for accepted work |
| `first_request_ms` | From t0 until the first request to the model leaves: what Claude Code takes to start, with its settings, plugins and servers |
| `first_delivery_ms` | From t0 until Claude Code first says that it has finished |
| `validation_ms` | What the checks took |
| `success_rate` | Accepted runs, of those that count. What we stopped ourselves does not count, and is shown apart |
| `rmst_ms` | Restricted mean time to success: the mean of the time to an accepted result, where whatever was not accepted takes the whole horizon. The only fair way to compare two arms that fail a different number of times |
| `goodput_per_h` | Accepted tasks for each hour of the clock, with failures and waits in that hour |
| `cost_usd`, `cost_per_accepted_usd` | What it cost, as Claude Code estimates it. The second one divides all that was spent, failures too, by what was accepted |
| `tokens_per_accepted` | All tokens, failures too, for each accepted task |

## Tokens and streaming

| Name | What it is |
|---|---|
| `input_tokens`, `output_tokens`, `cache_read_tokens`, `cache_write_tokens` | As the provider counts them. They do not overlap |
| `thinking_tokens` | Of the ones written, those of the reasoning, when Claude Code counts them apart. They are in `output_tokens` too |
| `cache_share` | Tokens read from the cache, of all that the model had in front |
| `tps_active` | Tokens written, for each second in which that agent was generating. Of one agent |
| `tps_task` | Tokens written by all the agents, divided by TVC |
| `tps_together` | Of several runs at once: the tokens that all of them wrote, divided by the time from when the first one began until the last one ended. Not a sum of speeds. Only `cc-report` has it, for each number of runs at once |
| `tps_peak_1s`, `tps_peak_10s` | The most that all agents wrote in a window of 1 and of 10 seconds. Only if the times of the pieces can be trusted |
| `ttft_ms_p50`, `ttft_ms_p95`, `ttft_ms_p99` | From sending a request to its first event. If only the stream of the CLI says it, it is an estimate, observed by the CLI |
| `request_ms_p50`, `request_ms_p95` | From sending a request to the end of its answer. Only `cc-report` has them, over all the requests of the runs that were there at once, and it says how many those were |
| `chunk_gap_ms_p50`, `chunk_gap_ms_p95` | Between two pieces of an answer. A piece is not a token |
| `input_tps` | Tokens in front of the model, divided by the time to the first event. It is not the speed of the network |

## Agents

| Name | What it is |
|---|---|
| `agents` | Different subagents that were seen. The main one is not counted, and neither is whoever writes a summary for Claude Code |
| `agents_peak` | The most that were alive at once. Unknown if nobody says when they begin and end |
| `agents_mean` | How many were alive on average, while there was at least one |
| `agent_first_event_ms_p50` | From launching a subagent to its first event |
| `parent_wait_ms` | How long the main agent did nothing but wait for subagents |
| `consolidation_ms` | From the end of the last subagent to the first delivery |
| `sent_back`, `hidden_replaced` | How many times the work went back to Claude Code, and how many hidden files found something in their place that was not there at the beginning |
| `facts_right_ratio`, `before_cost_usd` | Of the facts that were planted before the task, how many came back after it, as they were at the end if they had changed. What the turns before the task cost |
| `facts_stale_ratio` | Of the facts that changed before the task, for how many the old value came back. Only there if some changed |
| `facts_wrong_ratio`, `facts_missing_ratio` | Of all the facts that were planted, how many came back with a value that they never had, or with two, and how many did not come back |
| `rules_kept`, `rules_broken` | Of the rules of the experiment, how many this work kept and how many it broke, as [their commands](../experiments/README.md#rules-that-a-program-can-look-at) say. What a rule does not apply to is in neither. It is an estimate if some could not be looked at, and unknown if none could, as when Claude Code never ended its work. Which ones they were is in `rules` of the record. It changes nothing of whether the work is accepted. Only there if the experiment has rules |
| `offered_uses` | How many times something that the arm `offers` was used: a command that starts the program, a call to the tool or to one of the server, or a worktree that a hook gave with all that it was to have. Only there if the arm offers something, and unknown in a terminal. With 0 in all the runs of an arm, its numbers say nothing about what was offered |
| `team_members` | Members of a team that did some work. Teams are only there in the mode `interactive`, so the others do not have it |
| `terminal_cpu_ms` | Processor that the terminal or the multiplexer around Claude Code used while the clock ran, by all of its processes. Only there if the arm says a `terminal`. What the system does to put a window on the screen is not in it, nor our own programs in between. Of tmux and Zellij it is their server and whoever looks at it, and not the terminal outside, which is ours |
| `terminal_memory_bytes` | The memory of those same processes when the clock stopped. On a Mac it is their footprint, and on Linux what they have in memory, with what they share counted once for each one |
| `team_messages` | How many times an agent wrote to another one. Not what it said, and not how long the other one took to read it |
| `duplicate_tools` | Uses of a tool with exactly the same input as an earlier one by another agent |

## Where the time goes

Each instant of the critical path belongs to one phase, so these add up to the whole.

| Name | What it is |
|---|---|
| `phase_generation_ms` | The model writes |
| `phase_waiting_ms` | A request has left and nothing has come back: network, queue and reading the prompt. From here nobody can tell them apart |
| `phase_tools_ms` | A tool runs, that is none of the ones below |
| `phase_build_ms` | A compiler or a test runs |
| `phase_mcp_ms`, `phase_hooks_ms` | An MCP server or a hook works |
| `phase_permission_ms` | Something waits for a permission. Without anybody to ask, that is the few milliseconds that Claude Code takes to look at its rules |
| `phase_backoff_ms` | Claude Code waits before trying again |
| `phase_compaction_ms` | The conversation is being summarised |
| `phase_runtime_ms` | Claude Code itself: starting, and what is between one thing and the next |
| `phase_validation_ms` | The checks run |
| `phase_unknown_ms` | Nobody can tell |

## Interruptions

Only of an experiment that kills Claude Code in the middle of a task (`cuts` in an arm). `cuts.jsonl` in the folder of the run has a line for each one.

| Name | What it is |
|---|---|
| `cuts`, `cuts_missed` | How many times Claude Code was killed and went on, and how many cuts never came, because the file never had that many lines. A run without any cut was not interrupted, whatever its arm says |
| `recovery_ms_p50` | From when Claude Code was started again until the file had another line. If something that it had left at work goes on by itself, the line can be of that. The files are looked at every 20 ms |

## Tools

| Name | What it is |
|---|---|
| `tool_calls` | How many times all the agents called a tool, whatever tool it was. Those that launch an agent are in it, and those that were denied too. What several sources saw is one call. `cc-report run` has it for each agent |
| `tool_errors` | How many of those calls failed or were denied. An estimate if nobody says how some of them ended |
| `tool_ms_p50`, `tool_ms_p95`, `tool_ms_p99` | What one use of a tool took, with the wait for its permission. Those that launch an agent are not in it, and those that were denied are |
| `skills_used` | How many times Claude loaded a skill by itself. Not which one: its name can be private |

## Permissions and hooks

How often, where the phases say how long. These are 0 only if somebody who would have seen them was looking. If not, they are unknown and say why.

| Name | What it is |
|---|---|
| `permissions_asked` | For how many calls somebody had to be asked: a person, a tool of MCP in their place, a hook that gave the answer, the classifier of the mode `auto`, or nobody, because nobody was there to say yes. What a rule or the mode decides is asked of nobody, so it is not here, whether it was allowed or denied |
| `permissions_denied` | How many calls were denied, by anybody. A rule that denies is here |
| `denied_by_person`, `denied_by_hook`, `denied_by_classifier`, `denied_by_rule`, `denied_by_nobody` | The same, by who did it. The first one has the tool of MCP that answers for a person. That of the classifier has what the mode `auto` denies because its classifier could not answer. The last one is that somebody had to be asked and nobody was there, as with `-p` |
| `hooks_run` | How many times hooks ran, for each moment that calls them. If two hooks are called by the same moment, that is one |
| `hooks_failed` | How many of those failed and stopped nothing. Nobody has looked yet at how Claude Code counts a hook with `async` that fails after nobody waits for it |
| `hooks_blocked` | How many of those stopped what was going to happen |

- The telemetry calls a rule and nobody being there by the same name, `config`, and only the stream tells them apart. Without the stream, and for a rule about a part of a command of `Bash`, `permissions_asked`, `denied_by_rule` and `denied_by_nobody` are estimates that say how many denials have no owner.
- For most files that a rule does not let read or edit, the telemetry says nothing of the denial. If nobody says who decided about a call, all of these are estimates.
- Hooks are only counted from the telemetry: the stream shows those of the beginning of a session and not those of a tool. Our own are in it: in the modes `text`, `json` and `interactive`, `cc-bench` has some of its own to know when the work ends, and the profiler has more.

## Sessions of many hours

Of a session that gets one piece of work after another. Each number is of the whole session, and `pieces.jsonl` in the folder of the run has a line for each piece.

| Name | What it is |
|---|---|
| `pieces`, `pieces_accepted`, `pieces_per_h` | Pieces that ended, those that were accepted, and how many of those for each hour of the session |
| `piece_tvc_ms_p50`, `piece_tvc_cut_ms_p50` | From when Claude Code gets a piece until its checks have passed: of accepted pieces that nobody cut, and of those that were cut in the middle |
| `piece_first_request_ms_p50` | From when a piece is said until Claude Code sends the first request for it: of pieces that nobody cut. If a new process gets it, its start is inside |
| `drift_tvc_ratio`, `drift_cost_ratio`, `drift_requests_ratio` | How many times more the second half of the pieces of a task has than the first half, over all the tasks. 1 is that nothing changed. A task that comes back can also be easier, for whoever remembers it |
| `accepted_first_ratio`, `accepted_second_ratio` | The rate of accepted pieces in each half of the session |
| `memory_each_hour_bytes`, `piece_rss_bytes` | How much more memory Claude Code has after each hour, in one process, and the most that it had. Both are of the moment after a piece, with what it keeps running and without builds |
| `claude_cpu_ms` | [As in any other run](#programs-and-machine), of every process of Claude Code that the session had. Here it is unknown if one of them ended without anybody seeing it |
| `context_tokens` | The most tokens that there were in front of the model at the end of a piece |
| `cache_share_first`, `cache_share_second` | `cache_share` of each half of the session |
| `facts_right_first_ratio` | `facts_right_ratio` the first time that somebody asked, after the first cut. The other one is of the end |
| `ran_ms`, `cuts`, `lab_stops`, `processes`, `sessions_lost` | How long the session ran, the cuts of the experiment, the times that the lab itself was stopped, how many processes of Claude Code there were, and how often one did not find its session |

## Service

| Name | What it is |
|---|---|
| `rtt_ms`, `jitter_ms` | Of a run with the real provider: how far it was just before the run and just after it, by a few TCP handshakes, and how much each one differs from the one before. They are the ones of [`cc-net`](../crates/cc-net), and always estimates: nobody looked during the run, and with so few of them the jitter comes out lower than it is. What answers is the door of the provider, not the model. Unknown behind a proxy, with another cloud, and with our own provider |
| `requests`, `requests_failed` | Requests to the model, and those that failed for good. An answer that the model refused, or that had no room for its end, is no request that failed. A `400` Claude Code sends again up to three times, with less in it, and tells nobody: that is one here |
| `retries`, `throttled` | Times that a request was tried again, and those that were for a limit (429 or 529). One that fails for good at the first 429, as with a subscription that is used up, is only in `requests_failed` |
| `rpm_peak`, `itpm_peak`, `otpm_peak` | Requests with each of their tries, tokens in front of the model that did not come from the cache, and tokens written, in the busiest minute of the run. It is what the limits of a service are about, and it does not say how high those are |
| `limit_used_ratio` | The most of a limit of the account that was used, as the provider said it. Only of a subscription: what the provider says of the limits of a key, Claude Code tells nobody |
| `backoff_ms` | All the waiting before trying again |
| `compactions`, `compaction_ms` | How many times the conversation was summarised, and how long that took. One that failed is not counted, and its time is |

## What a server obeys

`cc-mcp probe obeys` has these, for each use of a tool of an MCP server. What could not be seen is not there, and a note says why.

| Name | What it is |
|---|---|
| `same_answers` | 1 if the same call twice gave the same answer, 0 if not |
| `call_ms` | What each of those two calls took |
| `cut_after_ms` | How long a call had been going on when it was cancelled, or when we stopped waiting for it |
| `next_ms` | From then until the server had answered another question, its list of tools |
| `next_call_ms` | What the same call took, asked again after we had stopped waiting for the first one |
| `late_answers`, `late_ms` | 1 if an answer to the call that was cut came all the same, 0 if not, and how long after |
| `listened_ms` | How long we listened for it, if none came |
| `cpu_after_ms` | Time of a processor that the server, with what it had started, used after the cancellation while we listened. Only if it is a program that we started, and no answer came |
| `alive` | 1 if it answers at the end of all that, 0 if it is not there |

## The way to a server

`cc-net probe route` has these. No record has the address of a hop, only a fingerprint with the key of the lab.

| Name | What it is |
|---|---|
| `hops` | How many there are until the server, with it. Only if the server answers |
| `last_hop`, `silent_hops` | The number of the last one that answers, and how many before it do not |
| `hop_ms` | There and back to one hop. One that is slow to answer can be quick to pass on what goes further |
| `other_way_ratio` | Of all the times, in how many some hop was not the usual one |

## What a wait is made of

Only `cc-report waiting` has these, from many requests to one model. They are **estimates**, with their interval, and no run has them: the queue of the provider is not a phase that anybody sees. [network.md](network.md#the-queue-guessed-from-many-requests) says how, and what makes them not valid.

| Name | What it is |
|---|---|
| `read_ms_per_1k`, `read_tps` | How much longer a request waits for each thousand tokens that the cache does not have, and the same as a speed. It is the slope of a line by least squares |
| `reading_ms` | What that was of the mean time to the first event |
| `fixed_ms` | Where the line begins: all that does not depend on the size. Network, queue, and whatever the provider does with any request |
| `rest_ms` | `fixed_ms` without one round trip of the network, as `cc-net` measured it. The queue is in here, and is not all of it |

## Programs and machine

| Name | What it is |
|---|---|
| `wall_ms`, `user_ms`, `system_ms` | Time of a program by the clock, and of the processor |
| `start_ms`, `own_ms` | What it costs to start a program that does nothing, and `wall_ms` without that |
| `page_faults` | How many times a program wanted a page of memory that was not there for it yet. It adds those that had to be read from the disk and those that did not, and nearly all are of the second kind. Of a run of Claude Code, with all that it started. There, a Mac does not add those of a process to its parent, so what ended between two looks is missing, and it can be less than the truth |
| `max_rss_bytes` | The most memory that a program had |
| `cpu_ratio`, `gpu_ratio` | How busy the whole machine was, from 0 to 1 |
| `cpu_performance_ratio`, `cpu_efficiency_ratio` | How busy the cores of each kind were, on average over the run, from 0 to 1. Unknown where all are the same or nobody says which is which, as in a virtual machine |
| `disk_waiting_ratio` | How much of the time was waiting for a disk, on average over the run. On Linux, for what share of the time some program waited (`/proc/pressure/io`). A Mac does not say that, and there it is worked out from what each operation took: the share that it waited behind others. So the two systems cannot be compared. Unknown on a kernel without that file |
| `claude_cpu_ms` | The time of the processor that Claude Code used with all that it started, builds too, from its start to its end. Two processors at work for a second are two seconds. An estimate if some of it was still there at the last look, because what came after is missing. What ended between two looks without anybody waiting for it is never in it |
| `itself_cpu_ms`, `compilers_cpu_ms`, `mcp_cpu_ms`, `others_cpu_ms` | `claude_cpu_ms` by [kind of program](#kinds-of-program). They add up to it. What a process used is of its own kind, and not of the one that waited for it |
| `itself_rss_bytes`, `compilers_rss_bytes`, `mcp_rss_bytes`, `others_rss_bytes` | The most memory that all the processes of each kind had at once, as somebody saw it. The four can be of different moments, so they do not add up to `max_rss_bytes` |
| `memory_used_bytes`, `swap_used_bytes` | Of the whole machine |
| `memory_compressed_bytes` | The most memory that the compressor of the system held. On Linux, only what is compressed on its way to swap (zswap) |
| `memory_pressure_worst` | How short of memory the system said that it was, at worst: 0 `normal`, 1 `warning`, 2 `critical` |
| `memory_pressure_ratio` | For what share of the time it was more than `normal`. What somebody saw holds until the next look |
| `thermal_worst` | How hot the system said that it was, at worst: 0 `nominal`, 1 `fair`, 2 `serious`, 3 `critical` |
| `thermal_ratio` | For what share of the time it was more than `nominal` |
| `temperature_c` | The highest temperature of the processor, in degrees Celsius |
| `energy_mj` | Millijoules |
| `io_read_bytes`, `io_write_bytes` | To and from the disk |
| `queue_ms` | How long a build waited for its turn of `cc-resources`. Unknown if none asked for one |
| `runs_per_s` | Under load: programs that ended well in each second |
| `climb_ended_at_copies` | With more and more at once, programs or runs of Claude Code: with how many it was given up in this block, because more of them did not get more done, none of them could work, or the machine was full. The levels after it did not run. The first of those has one run that was stopped, with the reason, and so does each run of a level that was cut in the middle |
| `failed_ratio` | Of the programs under load, or of the tries of a probe, how many failed. Their times are in no other number |

### Kinds of program

Each look at the processes says what each program used, by its name, and `cc-report run` has a table of them. To compare arms there are always the same four kinds:

| Kind | Which processes |
|---|---|
| `itself` | Claude Code, by its file and its name: also when it starts itself again, to search or as another session |
| `mcp` | Servers of MCP, with all that they start, compilers too. **Always an estimate** if there was any server, because nobody says which processes they are. It is what Claude Code started without a shell in between and that is no shell, compiler, server of a language or known tool such as `git` and `rg`. So a hook that starts without a shell counts as a server, and a server that is started with a shell does not. If its stream says that it has no servers, or its telemetry tells of none, it is 0 |
| `compilers` | Compilers, linkers and Cargo, by their names, whoever started them apart from a server. Not the tests nor the build scripts that Cargo starts |
| `others` | All the rest: shells, tests, tools, and whoever starts Claude Code in our place, such as Node.js with the Agent SDK. Also the time that nobody can give to a program |

- We look four times a second. What a process used between our last look and its end, or a process that nobody saw, is only in the time of whoever waited for it. That time is never given to a name: the table has it in a line of its own that says who waited. If that was a compiler, it is of `compilers`, and if it was a server, of `mcp`. If not, it is in `others`, and `compilers_cpu_ms` is an estimate that says how much that was, because some of it can be of compilers.
- After 256 programs in one process of Claude Code with all that it started, the next ones are together as `(others)`. They are in `others`, and then `compilers_*` and `mcp_*` can be too low, so they are estimates that say so.
- Memory that several processes share counts once for each one, as in `max_rss_bytes`.
- A name can be private, so it stays in the events and in the reports of this computer. No metric has it.

## Builds beside agents

`cc-resources probe beside` has these. Its own `wall_ms` is until everybody has ended.

| Name | What it is |
|---|---|
| `build_wall_ms`, `agent_wall_ms` | What each build took, with its wait for a turn, and each session of an agent |
| `build_alone_ms`, `agent_alone_ms` | The median of the same thing just before or after, without the others |
| `build_lost_ratio`, `agent_lost_ratio` | How much more it took with the others there, by the medians: 0.2 is a fifth more. Below 0, it took less |
| `rustc_ms`, `linker_ms` | What each compilation took without its linker, and each linker |
| `rustc_busy_ms`, `linker_busy_ms` | For how long there was at least one compiler, and at least one linker, over all the builds |
| `rustc_linker_ms` | For how long there were both at the same time |
| `rustc_peak`, `linker_peak` | The most that there were at once |
| `agents_compilers_ms` | For how long an agent had a session while a compiler or a linker worked |

A probe can have others, and its own documentation says what they are. They follow the same rules: a unit at the end, and every sample in the measure.

## Sessions that you already had

[`cc-past`](../crates/cc-past/README.md#what-each-number-is) reads what Claude Code left on the disk, and its README says what each of its numbers is. They are not of a run, and are never in a table with the ones above. Three of them have a name that is also here, and come from another place:

- `cost_usd` is worked out from the tokens and [a table of prices](../crates/cc-past/README.md#prices) that somebody wrote. It is not what Claude Code estimates.
- `requests` are the answers that are in those files. One that failed for good is not there, and neither are [some that Claude Code asks for by itself](../crates/cc-past/README.md#what-it-cannot-know).
- `agents` are those that have a file of their own in the session.

Its times are by the clock of the lines in those files, which has a day and an hour and can go back. There is no monotonic one.

## In Prometheus

[`deploy/`](../deploy) has other names for some of these, because Prometheus wants a unit in the middle and `_total` at the end of a sum. They are of everything that sends telemetry to it, and not of one run.

Those of Claude Code have the names [that it gives them](https://code.claude.com/docs/en/monitoring-usage), added up over all sessions:

| Name | What it is |
|---|---|
| `claude_code_token_usage_tokens_total` | Tokens, by `type`: `input`, `output`, `cacheRead` and `cacheCreation` |
| `claude_code_cost_usage_USD_total` | What it cost, as Claude Code estimates it |
| `claude_code_session_count_total` | Sessions that began |
| `claude_code_active_time_seconds_total` | Time in which somebody typed or Claude Code worked, by `type` |
| `claude_code_lines_of_code_count_total` | Lines added and removed |

Those that the Collector works out from the events of Claude Code:

| Name | What it is |
|---|---|
| `cc_lab_request_ttft_seconds` | From sending a request to its first event. A histogram |
| `cc_lab_request_duration_seconds` | From sending a request to the end of its answer. A histogram |
| `cc_lab_request_generation_seconds_total`, `cc_lab_request_output_tokens_total` | Time in which answers were being written, and their tokens. One divided by the other is `tps_active` |
| `cc_lab_requests_total` | Requests that ended, by `request_status` |
| `cc_lab_request_errors_total` | Requests that Claude Code gave up on, by `status_code` |
| `cc_lab_tool_duration_seconds` | What tools took. A histogram |
| `cc_lab_subagents_finished_total`, `cc_lab_compactions_total` | Subagents that ended, and conversations that were summarised |

Those that [`feed.py`](../deploy/feed.py) sends, from what our own programs say:

| Name | What it is |
|---|---|
| `cc_lab_agents_active` | Agents that are alive now, the main one too |
| `cc_lab_host_cpu_ratio`, `cc_lab_host_gpu_ratio` | How busy the machine is, from 0 to 1 |
| `cc_lab_host_memory_used_bytes`, `cc_lab_host_swap_used_bytes` | Of the whole machine |
| `cc_lab_builds_active`, `cc_lab_builds_waiting` | Builds that run, and that wait for their turn |
| `cc_lab_builds_granted_total`, `cc_lab_build_waited_seconds_total` | Builds that got their turn, and how long they waited for it, all together |
| `cc_lab_build_longest_wait_seconds` | How long the build that has waited most has been waiting |
| `cc_lab_tasks_total` | Runs of a task that ended with the real provider, by `outcome` |
| `cc_lab_tasks_cost_usd_total` | What they cost, failures too |

## Rules for publishing

- A percentile needs samples beyond it. We show p95 from 20 samples and p99 from 100, because with fewer it is only the largest one.
- Every median comes with its interval, the number of runs, and how many failed. With fewer than five blocks there is no interval, and that is said.
- A ratio between arms is worked out task by task, and then as a geometric mean.
- Nobody adds the improvements of two experiments. Whoever wants both measures both together.
- p50, p95 and the others are of accepted runs, and always next to the success rate.
