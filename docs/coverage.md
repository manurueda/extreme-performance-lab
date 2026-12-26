# What was asked of this lab, and where it is

The plan of the lab asks for many things. This is the list, by theme, with where each one is and how sure we are of it. It was made by reading the code, and not what the code says of itself.

| It says | It means |
|---|---|
| **works** | There is code, and the test that is named would fail if it did not do it. Tests run on GitHub, on Linux |
| **seen on a Mac** | It ran on a virtual Mac of GitHub, and somebody read [what it said](../results/2026-12-github-mac/README.md). So it works there, and that says little about how fast a real Mac is |
| **unseen** | There is code, and it has not been seen where it counts: on a real Mac, or with the real provider |
| **measured on Linux** | There are figures in [results/](../results), of virtual machines of GitHub that others share. They say in which order things are there, and nothing about a Mac or about a real model |
| **seen with the real model** | It was in the runs of [five tasks](../results/2026-12-real-model/README.md) on a machine of GitHub, and somebody read what it said |
| **to measure** | The tool is there. The answer needs somebody to start it, with time, a machine or money |
| **unknown** | It happens where this computer cannot look. What was asked is to say so and never to guess, and the lab does: `unknown` and the reason, where the number would be |
| **missing** | There is no code for it, and the reason is next to it |

A lab without results is only a lab. What costs no money is [measured on Linux](../results/2026-12-github-linux/README.md). [Five tasks with the real model](../results/2026-12-real-model/README.md) say how long they take with a clean Claude Code. Of what could make them faster, two things have been compared, [one line in place of a summary](../results/2026-12-real-model/README.md#one-line-in-place-of-a-summary) and [asking for agents](../results/2026-12-real-model/README.md#asking-for-agents), and the others are still **to measure**. [What remains, and the command for each](#what-remains-to-measure), is at the end.

## The aim and the rules

| What is asked | Where | How it is |
|---|---|---|
| Time from the prompt until independent checks pass, with everything inside | [`cc-bench`](../crates/cc-bench/src/claude/mod.rs), `tvc_ms` | **works**: `work_that_is_right_has_a_time_and_work_that_is_wrong_has_none` |
| First delivery and validation, each apart | `first_delivery_ms`, `validation_ms` | **works**: the same, and `one_agent` in `lab-trace` |
| A limit of time that is fixed before, and failures that are never left out | `timeout_s`, [`RunRecord::restricted`](../crates/lab-core/src/run.rs) | **works**: `whatever_goes_wrong_is_written_down`, `a_failure_is_never_a_fast_run` |
| Rate of success next to every time, and a restricted mean time with one horizon | [`lab_stats::compare`](../crates/lab-stats/src/compare.rs) | **works**: `the_restricted_mean_is_correct_with_censoring`, `failing_fast_does_not_help` |
| Fast mode always off | `cc-bench`, and commands that start `claude` too | **works**: `fast_mode_is_off_whatever_somebody_says`, `nobody_turns_fast_mode_on`, `a_command_that_starts_claude_code_costs_money_too` |
| The same model and effort in every arm | [`Experiment::problems`](../crates/lab-core/src/experiment.rs), and what was really seen | **works**: `a_task_for_claude_has_to_say_model_and_effort`, `another_model_effort_version_or_speed_is_a_problem` |
| Claude decides agents and plan, and we only count | No program has an option for it | **works**: `it_writes_a_file_runs_a_command_and_launches_three_agents`, with the real Claude Code and our provider |
| No credential read, no TLS opened | `cc-net`, `cc-sim` | **works**: `a_credential_does_not_even_get_in`, `a_key_that_looks_real_is_refused_and_written_nowhere` |
| Limits of the service respected, and a stop when failures go on | `schedule.stop_after_failures`, `--limit-usd` | **works**: `whoever_fails_is_written_down_and_what_never_starts_ends_it`, `whoever_needs_more_money_than_there_is_ends_it` |
| Accept by thresholds written before, with whole intervals | [`decide`](../crates/lab-stats/src/decide.rs) | **works**: `what_is_faster_and_as_good_is_adopted` and the ones around it |
| A security or integrity check that fails blocks, however fast the arm is | `critical` in a task, `critical_checks` in an experiment | **works**: `what_a_task_calls_critical_is_critical_though_the_experiment_forgets_it`, `one_critical_failure_is_enough` |

## Terminal, shell and runtime

| What is asked | Where | How it is |
|---|---|---|
| Shells: zsh with and without configuration, bash, dash, fish, nushell | `cc-term probe shells`, [EXP-0028](../experiments/EXP-0028.toml) | **works**: `all_take_turns_and_those_that_are_not_there_are_said`. **Measured on Linux**: [EXP-0028](../results/2026-12-github-linux/EXP-0028.md) |
| Recordings that are replayed the same in each terminal, and can be shared | `cc-term record`, `sanitize`, `synth`, `replay` | **works**: `a_replay_ends_when_the_terminal_has_read_it`, `nothing_that_it_said_is_left_and_everything_looks_the_same` |
| Rio, both Terns, Ghostty, Alacritty and the Terminal of Apple with the same output | `cc-term probe terminals --open-windows`, [EXP-0027](../experiments/EXP-0027.toml) | **Seen on a Mac**, [all six](../results/2026-12-github-mac/README.md#the-terminals): it opens a window of each, and each one draws. **To measure** on a real one |
| Processor, memory and graphics of a terminal | The same. The graphics are those of the whole machine, in `gpu_ratio` | Processor and memory, **seen on a Mac**. Graphics, **unseen**: a virtual one does not say how busy they are |
| Latency of a terminal | `cc-term probe latency` | **works**: `round_trips_are_measured_from_inside` |
| A key, until the program has it | `cc-term probe keys --open-windows`, [EXP-0047](../experiments/EXP-0047.toml) | **works** without what the system does in between: `a_key_is_timed_from_whoever_posts_it_to_who_reads_it`. **Seen on a Mac**, with three terminals. On yours, a person has to give it the permission of Accessibility. Until the letter is on the screen, only a camera sees it |
| Without a multiplexer, tmux, Zellij, seen and hidden | `cc-term probe mux` | **works** with tmux: `a_multiplexer_is_compared_with_nothing`. Zellij is young there: see [its README](../crates/cc-term/README.md). **Measured on Linux**: [EXP-P01](../results/2026-12-github-linux/EXP-P01.md) |
| From 1 to 100 sessions and more, until it is too much | `cc-term probe scale` | **works**: `more_and_more_terminals_until_somebody_says`. **Measured on Linux**: [EXP-P03](../results/2026-12-github-linux/EXP-P03.md) |
| From 1 to 100 windows of a real terminal at once | `cc-term probe terminals --windows`, [EXP-0046](../experiments/EXP-0046.toml) | **works** on Linux with a stand-in: `several_windows_do_the_same_at_once_in_both_ways`, `a_window_that_nobody_heard_of_is_asked_for_again`. **Seen on a Mac** with up to ten windows of each terminal. With more, and with a real graphics processor, **to measure** |
| A window of a real terminal that nobody sees, against one in front | `cc-term probe terminals --seen front,hidden`, [EXP-0062](../experiments/EXP-0062.toml) | **works** on Linux with Alacritty, whose window is unmapped, which is not the same as hidden on a Mac: `a_real_window_is_unmapped_and_reads_everything`, `a_window_that_does_not_hide_or_comes_back_is_a_failure_and_not_a_number`. **Seen on a Mac**, where the application really hides, [with all six](../results/2026-12-github-mac/README.md#the-terminals). **To measure** on a real one |
| A whole task inside of each terminal and multiplexer | `terminal` in an arm, [EXP-0057](../experiments/EXP-0057.toml), [EXP-P25](../pieces/experiments/EXP-P25.toml) | **works** with the real Claude Code and our provider, in tmux, in Zellij and in a window of Alacritty on Linux: `interactive_in_tmux`, `interactive_in_zellij`, `interactive_in_a_window_of_alacritty`, `nobody_is_left_of_a_window_if_somebody_ends_us`. There is a socket and a program of ours in between, that a person has not got. tmux and Zellij, **measured on Linux**: [EXP-P25](../results/2026-12-github-linux/EXP-P25.md). **Seen on a Mac** in [the six terminals, tmux and Zellij](../results/2026-12-github-mac/README.md#the-terminals), one task in each. **To measure** on a real one |
| A light renderer of ours | `cc-term render` | **works**: `a_real_terminal_ends_the_same_with_us_and_without_us`. **Measured on Linux**: [EXP-P02](../results/2026-12-github-linux/EXP-P02.md) |
| The same renderer in a window of a real terminal | `cc-term probe terminals --ways pass,render`, [EXP-0027](../experiments/EXP-0027.toml) | **works** on Linux with a stand-in: `one_window_through_the_renderer_and_without_it`. **Seen on a Mac**: it helps the Terminal of Apple, and not Ghostty |
| Cold and warm start of Claude Code | [B01](../suites/B01.toml), [B02](../suites/B02.toml) | **Measured on Linux** with our provider, also with the program out of memory: [EXP-P10](../results/2026-12-github-linux/EXP-P10.md). **To measure** with the real one, where cold is only about caches |
| Interactive, headless with a stream or only with a log, and the SDK | `mode`, [EXP-0021](../experiments/EXP-0021.toml) | **works** with our provider: `headless`, `text`, `json`, `interactive`, `sdk`. **Measured on Linux** so: [EXP-P16](../results/2026-12-github-linux/EXP-P16.md). **To measure** with the real one |
| A process that stays, or a new one for each message | `process`, [EXP-0051](../experiments/EXP-0051.toml) | **works** with our provider: `one_conversation_in_one_process_or_in_several`. **Measured on Linux** so: [EXP-P21](../results/2026-12-github-linux/EXP-P21.md). **To measure** with the real one |
| Hooks that Claude waits for, or not | `cc-audit hooks`, [EXP-0015](../experiments/EXP-0015.toml) | **works** as an audit: `events_say_what_hooks_cost`. **Measured on Linux** with our provider: [EXP-P15](../results/2026-12-github-linux/EXP-P15.md). **To measure** in tasks |
| Which shell makes a task faster | [EXP-0022](../experiments/EXP-0022.toml), [EXP-0048](../experiments/EXP-0048.toml) | **to measure** |

## The Mac

| What is asked | Where | How it is |
|---|---|---|
| Processors by kind, memory, pressure, swap, heat, energy, disks | [`cc-host`](../crates/cc-host) | **works**: `how_the_machine_is`. **Seen on a Mac**, without what a virtual one has not got: efficiency cores, energy, a battery, and the sensors that say the temperature |
| Processes with all that they start | `cc-host watch`, `TreeSampler` | **works**: `nothing_is_lost_and_nothing_is_counted_twice` |
| How much processor Claude Code uses in any run, with all that it starts, builds too | `claude_cpu_ms` | **works**: `the_processor_of_every_process_of_claude_code_is_added_up` |
| Processor and memory of Claude Code itself, of compilers, of servers of MCP and of the rest | `itself_*`, `compilers_*`, `mcp_*`, `others_*` | **works**: `each_kind_of_program_has_its_processor_and_its_memory`, and with the real Claude Code `a_tool_of_mcp_says_yes_and_no_after_a_while`, `builds_of_several_sessions_take_turns`. Which processes are servers is an estimate |
| What each program used in a run, by its name: processor, memory, how many | `programs` of a `process_sample`, `cc-report run` | **works**: `the_time_of_a_compiler_is_not_of_whoever_waited_for_it`, `a_program_keeps_its_time_if_nobody_waits_for_it`, `each_program_has_its_name_and_says_where_it_comes_from`, `each_program_has_its_processor_and_its_memory_and_the_largest_goes_first` |
| Compressed memory, each kind of core and page faults of a run | `memory_compressed_bytes`, `cpu_performance_ratio`, `cpu_efficiency_ratio`, `page_faults` | **works**: `the_kinds_of_core_and_the_compressed_memory_are_there_if_the_machine_says_them`, `each_kind_of_program_has_its_processor_and_its_memory`. The first three only with samples that we made up |
| Sustained speed, and the power modes | `cc-host probe sustained`, [EXP-0039](../experiments/EXP-0039.toml) | **works**: `work_for_a_while_and_with_each_priority`. **Seen on a Mac**. The power modes are **unseen**: the experiment changes them if a person lets it, and puts back the one that there was |
| Priorities | `cc-host probe qos`, [EXP-0024](../experiments/EXP-0024.toml) | **seen on a Mac**: the lowest ones wait even at rest. **Unseen** with efficiency cores |
| Memory until it hurts, and not more | `cc-host probe memory` | **works**: `memory_until_the_limit` |
| Internal and external disks | `cc-disk probe io`, [EXP-0040](../experiments/EXP-0040.toml) | **works**: `reading_and_writing_are_measured_and_nothing_stays`. **Measured on Linux**: [EXP-P04](../results/2026-12-github-linux/EXP-P04.md). **Seen on a Mac**, with its cache turned off and with `F_FULLFSYNC`. An external one is **unseen** |
| Clones, worktrees, sparse ones, and the room that they really take | `cc-disk probe clone`, `probe worktree`, `space` | **works** on Linux: `ways_to_copy_are_compared_and_the_repository_stays_as_it_was`, and several at once: `a_worktree_that_somebody_else_is_making_is_waited_for`. **Measured on Linux**: [EXP-0023](../results/2026-12-github-linux/EXP-0023.md), and with Btrfs [EXP-P05](../results/2026-12-github-linux/EXP-P05.md), [EXP-P06](../results/2026-12-github-linux/EXP-P06.md). **Seen on a Mac**: a clone on APFS takes no room, and it is told so |
| What Spotlight does | `cc-disk probe search`, [EXP-0025](../experiments/EXP-0025.toml) | **seen on a Mac** |
| Known profilers, such as samply and Instruments | `cc-host probe deep` | **seen on a Mac** with `sample`, that every Mac has, with samply and with Instruments |
| Metal for tools of ours | `cc-host probe gpu` | **seen on a Mac**: it searches there, and says that the processors are faster. That was a virtual graphics processor, so with a real one it is **to measure** |
| The Neural Engine for tools of ours | `cc-host probe neural`: ranking pieces of code by similarity, with a model that is made at run time | **unseen**: a virtual Mac has none, and it says so. That the model says what Apple asks for, and what counts as worth it, are tests: `the_model_says_what_apple_asks_for`, `worth_it_only_where_it_wins_and_was_there`. No tool of ours ranks like that today, so it says whether one should. [Where it ran](../crates/cc-host/README.md#the-neural-engine), nobody says |

## Network

| What is asked | Where | How it is |
|---|---|---|
| DNS, TCP, TLS, HTTP, connections that are used again | `cc-net probe` | **works**: `a_connection_is_used_again_only_where_it_says_so`, `a_handshake_with_a_ticket_is_told_from_a_whole_one` |
| The way to a server, hop by hop, and whether it changes | `cc-net probe route` | **works**: `a_router_in_the_middle_is_a_hop`. **Seen on a Mac**, with the `traceroute` that it has |
| Distance, jitter, losses, stability | `cc-net probe path`, `cc-net watch` | **works**: `round_trips_have_a_distance_and_a_loss` |
| Cable, Wi-Fi, a VPN, routes, resolvers, taking turns | `cc-net compare`, [EXP-0031](../experiments/EXP-0031.toml), [EXP-0032](../experiments/EXP-0032.toml), [EXP-0049](../experiments/EXP-0049.toml) and [EXP-0061](../experiments/EXP-0061.toml) for two routes | **unseen** on a Mac with several ways out, and then **to measure** |
| The first token by each way out, taking turns with whole requests of Claude Code | `cc-net tunnel`, [EXP-0042](../experiments/EXP-0042.toml) | **works**: `a_tunnel_carries_everything_and_only_to_where_it_may`, `a_program_goes_through_the_tunnel_and_says_how_it_ends`. **To measure** |
| How far the provider was, before and after each run | `rtt_ms` and `jitter_ms` in the record | **works**, always as an estimate: `a_run_says_how_far_the_provider_was`. **Seen with the real model**: 2 to 9 ms from machines of GitHub |
| Two providers of the connection | `isp` in `lab.toml`, [EXP-0049](../experiments/EXP-0049.toml) | **works**: `who_gives_the_connection_does_not_go_into_git`. **To measure**: it needs two lines, or a line and a VPN |
| Two cities | `site` in `lab.toml`, `varies`, [EXP-0042](../experiments/EXP-0042.toml) | **to measure**: it needs somebody in each one |
| Writing, sending and reading an answer in pieces | `cc-net probe stream`, `probe upload` | **works**: `every_event_of_a_stream_is_seen_and_gathering_shows`. **Measured on Linux**: [EXP-0033](../results/2026-12-github-linux/EXP-0033.md) |
| Time to the first event, gaps, and how sure they are | `ttft_ms_*`, `chunk_gap_ms_*` | **works**: `three_sources_of_one_run_are_one_run` |
| 429, tries and waits | `throttled`, `retries`, `backoff_ms` | **works**, with the real Claude Code: `it_tries_again_after_what_fails`, and until it gives up, `a_provider_that_says_no` |
| A run that the provider ends: 400, 401, 529, a refusal, an answer without room | `Failed` in [`cc-bench`](../crates/cc-bench/src/claude/mod.rs), `requests_failed` | **works**, with the real Claude Code, without a terminal and in one: `a_request_that_is_wrong`, `a_key_that_opens_nothing`, `a_provider_with_no_room`, `a_model_that_refuses`, `an_answer_without_room` |
| Requests and tokens in a minute, and how much of a limit is used | `rpm_peak`, `itpm_peak`, `otpm_peak`, `limit_used_ratio` | **works**: `the_busiest_minute_is_what_a_limit_would_see`. Of a subscription, with the real Claude Code and headers of ours: `limits_of_a_subscription`, `a_subscription_that_is_used_up`. Of a key it is **unknown**, and the lab says so: `limits_of_a_key`, and also in the runs with a real one. The provider tells it in each answer, Claude Code puts it neither in its stream nor in its telemetry, and nobody here opens TLS to look. The notices of a real account are **unseen** |
| The queue of the provider, the reading of the prompt and the network, that nobody can tell apart from here | `phase_waiting_ms`, whole. Apart, `cc-report waiting`, an estimate from many requests | **works**: a run has one phase for the three and names none of them, `one_agent`. In one request the queue is **unknown**. The estimate is marked as one: `the_parts_come_back_from_a_queue_that_changes`, `our_own_provider_waits_as_the_line_says`, and [network.md](network.md#the-queue-guessed-from-many-requests) says what it is worth. **Seen with the real model**: it says that its own estimate is not valid with 83 requests, because their size explains 4 % of the differences |

## Tokens, context and tools

| What is asked | Where | How it is |
|---|---|---|
| Tokens of each kind, counted once, with those of the cache | [`lab-trace`](../crates/lab-trace) | **works**: `one_agent`, `a_session_that_goes_on_says_its_total_each_time` |
| Reasoning apart from what is seen | `thinking_tokens` | **works**: `reasoning_is_counted_apart_only_if_somebody_does`. **Seen with the real model**: 24 to 49 % of what it wrote |
| Prefixes that stay the same, and what breaks them | `cc-prompt prefix` | **works**: `a_time_at_the_top_costs_everything_below` |
| Requests that lost what they had in the cache | `cache_lost` in `lab-trace` | **works**: `a_summary_that_three_saw_is_one_and_explains_the_cache` |
| Only writing, and a large context, cold and warm: tokens, speed and first token | [B03](../suites/B03.toml), [B04](../suites/B04.toml) | What they count, **works**: `tokens_and_times_come_from_the_last_word_too`. **To measure** |
| Summaries of a conversation: how often, what they cost and what they lose | `compactions`, `compaction_ms`, `session` with `facts` | **works**, with the real Claude Code: `a_conversation_without_room_is_summarised`, `a_provider_says_that_there_is_no_room`, `somebody_asks_for_a_summary`, `a_summary_that_fails`. What a summary loses, with a stand-in: `a_session_with_something_before`. **Unseen** with a summary that a model wrote |
| A new session, one that goes on, and one that was summarised | `session` in an experiment, `conversation` in a long one, [EXP-0044](../experiments/EXP-0044.toml) | **works** with a stand-in: `a_session_with_something_before`, `one_piece_after_another_with_a_cut_in_the_middle`. **To measure** |
| Old values that come back from a stale conversation | `cc-prompt recall change`, `facts_stale_ratio`, [EXP-0045](../experiments/EXP-0045.toml) | **works**: `what_changed_is_told_from_what_is_wrong`. **To measure** |
| Index of the code for each revision, and other ways to search | [`cc-index`](../crates/cc-index) | **works**: `no_file_is_left_out_and_no_line_is_missing`, `the_same_questions_to_everybody`. The other ways, **measured on Linux**: [EXP-0029](../results/2026-12-github-linux/EXP-0029.md) for text and [EXP-0038](../results/2026-12-github-linux/EXP-0038.md) for the names of files |
| rust-analyzer, checked against the revision | `cc-index compare`, [EXP-0011](../experiments/EXP-0011.toml) | **works** if it is installed: [`real-tools.yml`](../.github/workflows/real-tools.yml) asks the real one. **To measure** in tasks |
| Read, Grep and Glob against the shell | [EXP-0012](../experiments/EXP-0012.toml) | What a round costs without a model, **measured on Linux**: [EXP-P12](../results/2026-12-github-linux/EXP-P12.md). In tasks, **to measure** |
| Calls of tools, and how many of them failed | `tool_calls`, `tool_errors`, and for each agent in `cc-report run` | **works**: `a_call_that_two_saw_is_one_and_one_that_launches_an_agent_counts`, `each_agent_has_its_calls_or_why_nobody_knows_them` |
| Short outputs that hide no failure, with the whole one at hand | `cc-resources digest` | **works**: `a_real_cargo_in_short`, `what_is_said_and_what_is_kept` |

## Builds, tests and what is shared

| What is asked | Where | How it is |
|---|---|---|
| Turns for builds, by processors, memory, heat, room on the disk and how busy it is | [`cc-resources`](../crates/cc-resources) | **works**: `many_at_once_never_more_than_there_is`, `the_machine_decides_too`, `a_busy_disk_holds_the_next_one_and_never_the_first`. How busy a disk is has to be worked out on a Mac. **Seen on a Mac**: `whoever_writes_next_to_many_others_waits_for_the_disk` |
| One jobserver for all | The same | **works** with real Cargos on Linux |
| What a run keeps is only of that run, and those at once wait for their builds in one queue | `cc-bench run` | **works**: `each_run_has_a_lab_of_its_own_and_those_at_once_share_the_turns` |
| What rustc, the linker and agents take from each other | `cc-resources probe beside`, [EXP-P19](../pieces/experiments/EXP-P19.toml) | **works**: `builds_and_agents_alone_and_at_once_and_what_is_built_is_the_same`, `the_linker_that_somebody_chose_is_the_one_that_links`. **Measured on Linux**, with agents that wait for no model: [EXP-P19](../results/2026-12-github-linux/EXP-P19.md) |
| What the queue is worth | `cc-resources probe contention`, [EXP-0018](../experiments/EXP-0018.toml) | **works** as a probe: `with_the_queue_and_without_it`. **Measured on Linux**: [EXP-P09](../results/2026-12-github-linux/EXP-P09.md), [EXP-0018](../results/2026-12-github-linux/EXP-0018.md). **To measure** on the Mac |
| Results by their content, that are not old | [`cc-cache`](../crates/cc-cache) | **works**: `any_change_is_another_key_and_it_says_which`, `what_cargo_starts_is_in_the_key_without_a_name`, `nobody_starts_what_nobody_named`, `two_places_that_say_the_same_name_are_two_programs`, `what_is_in_the_place_of_rustc_counts_by_its_content`, `a_damaged_result_is_a_miss_and_changes_nothing`. A file or a tool that nobody names can change without anybody seeing it, so some hits run again and are compared: [what it cannot know](../crates/cc-cache/README.md#what-it-cannot-know) |
| sccache and fewer jobs, from nothing | [EXP-0026](../experiments/EXP-0026.toml), [EXP-B08](../experiments/EXP-B08.toml), and [EXP-0004](../experiments/EXP-0004.toml) in tasks | Alone, **measured on Linux**: [EXP-0026](../results/2026-12-github-linux/EXP-0026.md), [EXP-B08](../results/2026-12-github-linux/EXP-B08.md). In tasks, **to measure** |
| Incremental builds, with sccache and without it: after a small change, and back to what was there before | [EXP-0058](../experiments/EXP-0058.toml), [EXP-0059](../experiments/EXP-0059.toml) | Alone, **measured on Linux**: [EXP-0058](../results/2026-12-github-linux/EXP-0058.md), [EXP-0059](../results/2026-12-github-linux/EXP-0059.md). In tasks, **to measure** |
| Tests chosen by what changed, and all of them before the end | `cc-resources affected`, [EXP-0003](../experiments/EXP-0003.toml) | **works**: `whoever_uses_it_too`. **To measure** in tasks |
| Worktrees that begin warm and do not share `target/` | `cc-disk worktree add --warm`, and for those that Claude Code makes, `cc-disk worktree hook` | **works**: `a_worktree_is_warm_and_shares_nothing_that_changes`, `the_worktrees_of_claude_code_are_warm`. With only some folders of the repository too, `--sparse`: `a_sparse_worktree_has_only_what_was_asked` |
| Four ways to find something in the code, in the same tasks: the shell, Grep and Glob, rust-analyzer, our index | `offers` in an arm, [EXP-0060](../experiments/EXP-0060.toml), and which questions were answered wrong in `cc-report experiment` | **works** with the real Claude Code and our provider: `each_way_to_search_is_there_and_answers`. **To measure** |
| Our own pieces in whole tasks: turns, short outputs, the index, warm worktrees, results that are not worked out twice | `offers` in an arm, [EXP-0019](../experiments/EXP-0019.toml), [EXP-0052](../experiments/EXP-0052.toml) to [EXP-0055](../experiments/EXP-0055.toml) | **works** with the real Claude Code and our provider: [`pieces.rs`](../crates/cc-bench/tests/pieces.rs) runs each of those files. Each run says whether anybody used the piece. **To measure** |
| Services that are shared, and end when nobody needs them | `cc-resources services` | **works**: `a_service_is_one_for_all_and_ends_with_the_last` |
| Tools on other machines, and from when it is worth it | [`cc-remote`](../crates/cc-remote) | **works**: `it_goes_and_comes_back_whole`, `a_real_server`. **Unseen** between two Macs |
| Tests that are built once and run in parts on several machines | `cc-remote spread tests` | **works**: `nextest_shares_an_archive`, `test_programs_run_on_all_of_them_and_once`, `a_machine_that_dies_gives_its_part_to_another`, `two_real_servers` |
| A build spread over several machines at once | `cc-remote spread build`, [EXP-0037](../experiments/EXP-0037.toml) | **works** for whole programs: `programs_made_elsewhere_are_good_here`, `a_program_with_a_place_inside_is_made_here`. **Measured on Linux** with two halves of one machine: [EXP-P22](../results/2026-12-github-linux/EXP-P22.md), [EXP-P23](../results/2026-12-github-linux/EXP-P23.md), [EXP-P24](../results/2026-12-github-linux/EXP-P24.md). **Unseen** between two Macs. **To measure** between two real machines |
| Single crates of a build on several machines | `cc-remote spread crates`, [EXP-0037](../experiments/EXP-0037.toml) | **works**: `libraries_made_elsewhere_are_good_here`, `both_make_libraries_at_once`, `what_does_not_come_back_well_is_made_here`, `whoever_compares_libraries_sees_a_difference`, `two_real_servers`, and [`real-tools.yml`](../.github/workflows/real-tools.yml) makes every library of this repository twice and compares them. **Measured on Linux** in the same three: a build for release takes up to a sixth less, and one of every day as long as before. **Unseen** between two Macs. **To measure** between two real machines |

## What is configured

| What is asked | Where | How it is |
|---|---|---|
| Versions, settings, who wins, instructions, skills, agents, hooks, plugins, permissions | `cc-audit claude` | **works**: `every_level_has_its_place_and_the_highest_one_wins` and the ones around it. The profile of an organisation on a Mac is **unseen** |
| No secret in what is exported | `cc-audit export` | **works**: `no_secret_gets_out_of_any_surface` |
| Repeated, contradictory and old instructions | `cc-audit instructions`, `cc-prompt lint` | **works**: `instructions_are_compared_with_each_other_and_with_what_is_there`. It looks at words and not at meaning |
| What is in front of the model from the start | `cc-audit context` | **works**, as an estimate: `the_context_is_counted_from_the_largest` |
| How often a skill is used | `skills_used`, that [EXP-0001](../experiments/EXP-0001.toml), [EXP-0009](../experiments/EXP-0009.toml) and [EXP-0050](../experiments/EXP-0050.toml) ask for | **works**: `how_long_tools_take_does_not_count_agents`. Which one it was is not written down |
| What plugins cost, none against some, and yours | `plugins` in an arm and in `lab.toml`, [EXP-0050](../experiments/EXP-0050.toml) | **works** with our provider: `a_session_has_the_plugins_that_an_arm_says`. **Measured on Linux** so: [EXP-P20](../results/2026-12-github-linux/EXP-P20.md), with small ones of ours. **To measure** with yours and the real one |
| What skills and plugins need: programs, servers of MCP, other plugins | `cc-audit claude` | **works**: `what_skills_and_plugins_need_is_looked_for`. It says whether each one is there, or why nobody knows. A version that is asked for is shown and not compared |
| The tools that Claude Code itself has | `cc-audit claude`, `export`, `diff` | **works**: `the_tools_of_claude_code_come_from_the_last_record`, with its version. `diff` says which ones came and went |
| A guide that is always there, a skill, or a rule for some files | `cc-prompt ablate --do to-rule`, [EXP-0009](../experiments/EXP-0009.toml) | **works**: `a_part_goes_to_a_rule_only_with_its_files`. **To measure** |
| The same rules several times, once, with a structure, or for each kind of task | [EXP-0008](../experiments/EXP-0008.toml) | **to measure** |
| A summary at the end, or one line | [EXP-0063](../experiments/EXP-0063.toml) | **Seen with the real model**: with one line, [two short tasks take 15 % less](../results/2026-12-real-model/README.md#one-line-in-place-of-a-summary), from 9 to 19 %. That it does not fail more often is **to measure** |
| Whether each instruction was kept, apart from whether the work is right | `[[rule]]` in an experiment, `rules_kept`, `rules_broken`, [`kept.py`](../experiments/files/kept.py) | **works**: `a_rule_is_kept_or_broken_whatever_the_checks_say`, `how_often_each_rule_was_broken_counts_the_work_that_was_rejected_too`, `each_rule_can_be_broken`. Only what a program can look at. **To measure** |
| The machine: heat, watts, start-up files, tools, disks, network, resolvers, what else runs | `cc-host inventory`, `cc-audit machine` | **works**: `this_machine_can_be_told` |
| What the installed version can be asked for, and what of it we do not know | `cc-audit claude`, `diff` | **works**: `another_version_than_the_one_that_we_know_is_said`, `the_options_that_we_know_are_those_that_it_tells`. Only what `claude --help` tells |
| Whether the installed version has the options that we use | `cc-profiler env --check` | **works**: `it_knows_every_name_that_we_use` |
| Drafts of experiments, by what they could give | `cc-audit backlog` | **works**: `the_backlog_can_be_read_as_experiments` |

## MCP

| What is asked | Where | How it is |
|---|---|---|
| A catalogue: schemas, transport, what each tool may do, size, start | `cc-mcp catalog` | **works**: `a_catalog_starts_only_what_it_may`, `plugins_and_organisations_bring_servers`, and with [the reference servers](../.github/workflows/real-tools.yml) of both ages |
| Use, failures, size and tokens of the answers and real times of each tool, and what each server needs | `cc-mcp audit --usage` | **works**: `each_use_counts_once`, `a_tool_has_its_sizes_and_its_times`, `an_audit_says_how_tools_were_used_and_what_a_server_needs` |
| Origin, limits of time, text that gives orders to the model, and what to do with each server | `cc-mcp audit` | **works**: `an_audit_finds_what_lies`, `proposals_have_their_reasons` |
| Latencies with load, with p99 only if there are enough | `cc-mcp load`, `probe start` | **works**: `a_load_uses_only_what_it_may`, `percentiles_need_samples`. **Measured on Linux**: [EXP-P07](../results/2026-12-github-linux/EXP-P07.md), [EXP-P08](../results/2026-12-github-linux/EXP-P08.md) |
| Servers that stay and are shared, without mixing identities | `cc-mcp proxy` | **works**: `the_same_identity_shares_and_another_does_not`, and with the real Claude Code, `two_sessions_share_a_server_and_the_profiler_sees_it`. **Measured on Linux** with 1 to 32 sessions at once: [EXP-P14](../results/2026-12-github-linux/EXP-P14.md) |
| Stdio against HTTP, new sessions against one that is kept, and several processes of one server | `cc-mcp probe session`, `processes` in `mcp.toml` | **works**: `a_server_with_several_processes_uses_the_free_ones`, `a_session_is_measured_by_both_ways`. **Measured on Linux**: [EXP-P17](../results/2026-12-github-linux/EXP-P17.md) |
| A server as it is, well configured, and written again in Rust | `cc-mcp archive-server`, [EXP-P18](../pieces/experiments/EXP-P18.toml) | **works**: `the_archive_in_rust_answers_as_the_original`. **Measured on Linux**: [EXP-P18](../results/2026-12-github-linux/EXP-P18.md) |
| A task that brings its servers | `servers` in [`task.toml`](tasks.md) | **works**, with the real Claude Code: `a_task_brings_its_server_headless` and in a terminal. A run without them does not count: `a_server_that_does_not_start_is_a_problem` |
| A cache only for what somebody names, and no write that is tried again blindly | The same | **works**: `only_what_somebody_says_is_kept`, `a_server_that_dies_comes_back` |
| Whether a server stops when it is told to, goes on when nobody waits any more, and does the same when it is asked twice | `cc-mcp probe obeys` | **works**, in both ages, by stdio and by HTTP: `a_good_server_obeys`, `one_that_does_not_listen_is_seen`, `one_that_dies_when_it_is_cancelled_is_seen`, `an_answer_that_passes_for_another_is_seen`, `whoever_says_that_it_can_be_repeated_has_to_do_the_same`, `what_writes_is_called_once_and_its_work_is_seen`. Whether it goes on with something that only waits, nobody can see from outside. What Claude Code itself tries again is [read in its documentation](../crates/cc-mcp/README.md#whether-it-obeys) and not measured |
| What nobody may try again when an answer is lost | `cc-mcp audit` | **works**: `what_nobody_may_try_again_is_said_once` |
| Tools with large answers and nothing to ask for less, answers that the model saw only in part, tools that do not say how their answers are, and schemas that several tools repeat | `cc-mcp audit --start NAME --usage` | **works**: `large_answers_are_said_with_what_would_help`, `what_the_model_saw_only_in_part`, `what_several_tools_have_is_said_once_and_whole`, `large_answers_and_what_is_said_twice_have_their_place_in_the_proposal`. The last two also with [the reference servers](../.github/workflows/real-tools.yml). The limits of Claude Code are [read in its documentation](../crates/cc-mcp/README.md#what-its-answers-cost) and not measured. Whether an answer was a picture, the records do not say |
| From how many calls at once a server gets no faster or begins to fail | `cc-mcp load`, `cc-mcp audit --load` | **works**: `an_audit_knows_what_a_load_found`, `where_more_at_once_does_not_help`, `where_it_begins_to_fail`, `whoever_was_not_measured_hears_how`, and with the reference servers |
| Whether one server can take the place of another | `cc-mcp compare` | **works**: `one_in_place_of_another` |
| A server in Rust that stays | `cc-mcp serve` | **works**: `our_own_server_says_which_revision_it_is_about` |
| Tools on demand, or all from the beginning | [EXP-0005](../experiments/EXP-0005.toml) | **to measure** |
| The servers that somebody has, one by one | `cc-mcp audit --start NAME` | **to measure**: their owner has to do it. Those with OAuth say 401 to us |

## Prompts

| What is asked | Where | How it is |
|---|---|---|
| Taking out or moving one instruction for each arm | `cc-prompt ablate`, and `cc-bench` runs what it writes | **works**: `the_experiment_can_run_and_points_to_the_variants` |
| Goals and criteria without a number of agents | [EXP-0002](../experiments/EXP-0002.toml) | **to measure** |
| Asking for agents, without saying how many | [EXP-0064](../experiments/EXP-0064.toml) | **Seen with the real model**: [a large task takes 39 % less](../results/2026-12-real-model/README.md#asking-for-agents), from 33 to 55 %, and costs 1.7 times as much, so the answer is "reject". That it does not fail more often is **to measure** |
| Reviews without knowing whose the work is | `cc-prompt review collect`, `make`, `open` | **works**: `what_both_delivered_is_there_and_the_rest_is_said`, `nothing_that_the_reviewer_gets_says_whose_it_is`. One that was begun before there were criteria is opened too, and says that it does not count for an experiment: `a_review_from_before_there_were_criteria_opens_and_does_not_answer_an_experiment`. A person has to look |
| A review that an experiment cannot do without | `review` in `[decision]`, [EXP-B09](../experiments/EXP-B09.toml) | **works**: `an_experiment_that_wants_a_review_is_not_whole_without_it`. Nobody has reviewed anything yet |
| Tasks to develop with, and tasks kept apart | `cc-prompt split`, `split` in a task | **works**: `each_candidate_has_to_be_surer_and_each_group_of_tasks_has_its_verdict` |
| Versions, changes and the way back | `cc-prompt version`, `cc-lab rollback` | **works**: `a_version_goes_there_and_back`, `from_an_idea_to_its_place_and_back` |

## Agents

| What is asked | Where | How it is |
|---|---|---|
| How many, how many at once, how long each one lives, what it waits for | `agents*`, `parent_wait_ms`, and each agent in `lab-trace` | **works**: `three_agents_at_once`, `an_agent_inside_of_an_agent`. What several at once cost to Claude Code itself, **measured on Linux**: [EXP-P13](../results/2026-12-github-linux/EXP-P13.md). **Seen with the real model**: [four to seven at once](../results/2026-12-real-model/README.md#asking-for-agents) |
| From launching to the first event, and the time to put it together | `agent_first_event_ms_p50`, `consolidation_ms` | **works**: the same |
| Work that is done twice | `duplicate_tools` | **works**: `the_same_question_by_two_agents` |
| Unknown is said, and not made up | `Observed` | **works**: `nothing_at_all_is_not_a_run_of_zeros` |
| Agents apart from processes and from machines | A process is never an agent | **works**: `a_process_is_not_an_agent` |
| The Agent SDK, against the program itself | `mode = "sdk"`, [EXP-0036](../experiments/EXP-0036.toml) | **works**: `sdk`, with the real SDK, the real Claude Code and our provider. **To measure** with the real one |
| Agents in the background, or that somebody waits for | [EXP-0034](../experiments/EXP-0034.toml) | **to measure** |
| Profiles of our own, what they say of themselves and what they begin with | [EXP-0010](../experiments/EXP-0010.toml) | **to measure** |
| Teams of agents | `team_members`, `team_messages`, [EXP-0035](../experiments/EXP-0035.toml) | **works**: `team`, with the real Claude Code and our provider, and one member. **To measure** with the real one. What members say to each other, and how long one waits for another, nobody sees from here |

## Seeing it

| What is asked | Where | How it is |
|---|---|---|
| Stream, hooks, telemetry and machine in one file | [`cc-profiler`](../crates/cc-profiler) | **works**: `every_source_sees_what_really_happened`, with the real Claude Code and our provider |
| No prompts and no results | [A list](../crates/cc-profiler/src/otlp/allow.rs) of what may stay | **works**: `nothing_private_of_the_real_one_stays` |
| What was said to Claude Code goes when its run ends, or is encrypted | `cc-bench run`, `cc-report prune` | **works**: `nothing_that_was_said_outlives_a_run`, `if_somebody_can_open_it_what_was_said_is_encrypted`, `what_a_program_that_was_killed_left_goes_with_the_next_run`, `whoever_comes_later_ends_what_a_killed_program_left`. [Where that ends](../crates/cc-bench/README.md#what-stays-of-a-run) |
| Timeline by agent, and a critical path that does not add up what overlaps | `cc-report run` | **works**: `the_phases_add_up_and_the_path_has_no_holes` |
| What each agent took, asked and wrote, in a table | `cc-report run` | **works**: `each_agent_has_its_figures_and_the_longest_ones_go_first` |
| How long the machine was hot or short of memory in a run | `thermal_ratio`, `memory_pressure_ratio` | **works**: `a_moment_of_pressure_or_heat_is_seen_and_has_its_share_of_the_time`, `one_run_that_was_hot_or_short_of_memory_is_not_hidden_by_the_others`. Heat is **unseen** on a real Mac |
| MCP servers, as a real session tells them | `cc-profiler` | **works**: `two_sessions_share_a_server_and_the_profiler_sees_it` |
| Permissions and nested agents, as a real session tells them | `cc-profiler` | **works**, with the real Claude Code: `nobody_allows_it`, `a_hook_allows_it_after_a_while`, `a_tool_of_mcp_says_yes_and_no_after_a_while`, `an_agent_inside_of_an_agent`, `an_agent_that_fails_and_one_that_is_stopped`. A person who answers in a terminal, and what the classifier of the mode `auto` decides when it is there, are **unseen** |
| How often somebody was asked, who denied it, and how often hooks ran, failed or stopped something | `permissions_asked`, `permissions_denied`, `denied_by_*`, `hooks_run`, `hooks_failed`, `hooks_blocked` | **works**, with the real Claude Code: `a_rule_denies_a_file`, `a_hook_stops_one_tool_and_fails_with_another`, `the_mode_auto_denies_in_the_name_of_its_classifier`. `nobody_was_asked_is_a_zero_only_if_somebody_would_have_seen_it` |
| What measuring costs | `cc-profiler probe overhead`, [EXP-0020](../experiments/EXP-0020.toml) | **works** as a probe: `what_measuring_costs_is_a_measure`. **Measured on Linux** with our provider: [EXP-P11](../results/2026-12-github-linux/EXP-P11.md). **To measure** with the real one |
| Where the time and the money of sessions that somebody already had went, from the files that Claude Code leaves | [`cc-past`](../crates/cc-past) `list`, `show`, `cost`, `compare` | **works**: `a_session_is_told_from_the_outside_to_the_inside`, `the_end_waits_for_the_last_one_and_so_inside_of_it`, `the_money_is_added_up_by_what_somebody_says`, `a_cost_without_a_price_is_said_and_is_never_a_zero`, `the_json_has_every_field_with_its_type`. The format has no documentation, and the sessions of the tests are invented after what was seen in 2.1.358. **Unseen** with those of anybody |
| A session that goes on in another one, counted once | `cc-past cost` | **works**: `a_session_that_was_taken_up_again_is_whole_in_a_list_and_counted_once` |
| Nothing that was said in a past session, nor a path, in any answer or error | `cc-past`, and `--no-names` | **works**: `nothing_that_was_said_gets_out_of_any_command`, `no_error_says_a_secret_or_a_path`, `with_numbers_in_place_of_names_it_can_be_shown` |
| The files of Claude Code are only read | `cc-past` | **works**: `no_command_changes_anything_in_the_folder` |
| A page about a past session | `cc-past page` | **works**: `a_page_is_written_whole_or_not_at_all`, `everything_that_the_drawing_says_is_in_a_table`, `a_long_wait_is_a_cut_that_says_how_long_it_was`, `a_name_is_only_text`, `with_numbers_in_place_of_names_nobody_reads_one`, `it_is_one_file_that_asks_for_nothing_and_always_the_same`, `it_opens_by_itself_fits_and_can_be_read` |
| Latency of tools, p50, p95 and p99 | `tool_ms_*` | **works**: `how_long_tools_take_does_not_count_agents` |
| The return code of a command that fails | `cc-report run`, `lab-trace` | **works**, as an estimate, because Claude Code says it only in words: `a_command_that_fails_says_its_return_code` |
| Collector, Jaeger, Prometheus and Grafana | [`deploy/`](../deploy) | **works**: [`check.py`](../deploy/check.py) asks every panel, on GitHub. The builds of a run that has ended go to Jaeger too, under the agent that asked for them, if somebody says so: `a_run_that_has_ended_goes_to_jaeger_with_its_agents_and_what_they_did` |
| A dashboard with agents, tokens, machine, builds, tasks for each hour and cost | `cc-report dashboard` | **works**: `it_opens_by_itself_fits_and_can_be_read`, `it_follows_a_run_while_it_goes_on` |
| SQLite, JSON lines, and tables for others | [`lab-store`](../crates/lab-store) | **works**: `the_database_can_be_made_again`, `whatever_is_in_a_cell_comes_back`. There is no Parquet: the plan asked for one or the other |
| Incidents of the service, the network or the machine, next to the runs that were in them | `cc-lab incident`, `cc-report experiment` | **works**: `who_ran_in_an_incident_is_said_and_stays` |
| Encrypted results, and an end for what is kept | `cc-report archive`, `prune`, and [a list](../crates/lab-core/src/kept.rs) of all that our programs write | **works**: `what_is_put_away_can_be_opened_by_its_owners`, `what_is_not_of_a_run_has_an_end_too`, `what_is_not_of_a_run_can_be_put_away_too`, `every_place_that_a_program_writes_has_an_end_or_a_reason`. Nothing goes by itself, and [some things stay in plain text](../crates/lab-store/README.md#what-is-deleted) |

## Numbers

| What is asked | Where | How it is |
|---|---|---|
| Blocks, an order that is drawn, cold and warm apart | [`design`](../crates/lab-stats/src/design.rs) | **works**: `every_arm_runs_once_with_every_task_in_every_block` |
| A standard installation, a change, and what somebody has today, in the same blocks | [EXP-0002](../experiments/EXP-0002.toml), and `--with "as it is today"` in the others that run whole tasks. The two factorials have no such arm, because theirs are combinations | **works** as an experiment that can run: `whole_tasks_can_be_put_against_what_somebody_has_today`. **To measure** |
| Medians, p95 and p99 only with enough, intervals, geometric mean of the tasks | `lab-stats`, `cc-report experiment` | **works**: `a_percentile_with_too_few_samples_is_unknown`, `the_mean_of_the_tasks_is_the_geometric_one` |
| How many blocks are needed, from how much they differ | In each verdict that is not sure | **works**: `a_result_that_is_not_sure_says_how_many_blocks_would_be` |
| Factors, and what they do together | `cc-report factorial`, [EXP-0017](../experiments/EXP-0017.toml) | **works**: `a_factorial_finds_what_each_factor_does`. Terminal, shell, MCP, cache and builds together are [EXP-0048](../experiments/EXP-0048.toml), **to measure** |
| The most that a part could give (Amdahl) | `cc-report limits` | **works**: `each_part_of_a_task_has_a_limit` |
| A model of calls, and which limit of an account binds | `cc-report capacity` | **works**: `an_account_has_room_for_so_many_agents` |
| Accepted tasks for each hour, by how many run at once | `cc-report experiment` | **works**: `more_at_once_is_only_better_while_more_gets_done`, `who_can_take_more_does_not_lose_for_it` |
| Tokens per second of all that run at once, and the slowest requests at each level | `cc-report experiment`, [EXP-B10](../experiments/EXP-B10.toml) | **works**: `a_level_says_what_all_of_them_wrote_together_and_its_slowest_requests`. **To measure** |
| Whether two arms had the same plan: as many agents and requests | `cc-report experiment`, `cc-lab` | **works**: `arms_that_did_not_launch_as_many_agents_say_so_beside_the_verdict`, `a_plan_that_was_another_one_is_shown_and_written_down` |
| What got worse after a version, and what nobody has measured since | `cc-report regressions`, `cc-lab stale` | **works**: `what_got_worse_is_told_apart_from_noise`, `a_new_version_makes_a_baseline_old` |
| Invented numbers that nobody takes for real | `cc-report demo` | **works**: `the_demo_says_that_it_is_invented_wherever_it_is` |

## Tasks and suites

| What is asked | Where | How it is |
|---|---|---|
| Fresh copies, hidden checks, a beginning that fails and a reference that passes | `cc-bench check` | **works**: `a_good_task_fails_before_and_passes_after`, `what_is_hidden_is_not_shown` |
| Tasks to develop with, and reserved ones that nobody looks at until the end | [`fixtures/`](../fixtures), `cc-bench run --reserved` | **works**: `the_reserved_tasks_wait_until_somebody_says_it`, and `cc-lab` approves nothing without them. Every experiment that proposes something has one: `whole_tasks_with_something_to_adopt_have_a_reserved_one` |
| Small, medium and large tasks, cold and warm, alone and several at once | [EXP-0056](../experiments/EXP-0056.toml) | **to measure** |
| B01 to B12 | [`suites/`](../suites) | **to measure**, apart from B08, that asks no model. That each one can run is a test: `every_one_can_run_as_it_is_written` |
| EP-01 to EP-05: a feature, a refactoring, several bugs, an application, and a decision with its sources | [`fixtures/`](../fixtures) | **works** as a task: on GitHub, a [workflow](../.github/workflows/fixtures.yml) sees that where each one begins fails, that its reference passes twice, and that wrong solutions are rejected. The real model has done [EP-01, EP-03 and EP-05](../results/2026-12-real-model/README.md#the-five-tasks). EP-02 and EP-04 are reserved, and nobody has run them |
| EP-06 to EP-10: MCP, speed, several repositories, hours, tens of parts | [`fixtures/`](../fixtures) | **works** as a task, as the first ones. The real model has done [EP-07 and EP-10](../results/2026-12-real-model/README.md#the-five-tasks). EP-06 and EP-08 are reserved, and nobody has run them. EP-09 is **to measure** |
| A job of hours that is interrupted, and goes on | `cuts` in an arm, [EXP-0043](../experiments/EXP-0043.toml) | **works**, with the real Claude Code and our provider: `a_task_that_is_cut_goes_on`. With the real one, **to measure** |
| Exploring code that somebody else wrote, with answers that can be proved | [`dardo-questions`](../fixtures/examples/dardo-questions), [EXP-B06](../experiments/EXP-B06.toml) | **works** as a task: on GitHub, a [workflow](../.github/workflows/answers.yml) works the answers out with the code itself. No model has done it |
| A pipeline for video whose picture got worse when it got faster | [`video`](../fixtures/examples/video), [EXP-B12](../experiments/EXP-B12.toml) | **works** as a task: the same [workflow](../.github/workflows/fixtures.yml) sees that it begins badly, that its reference passes twice, and that eleven wrong solutions are rejected. It measures the picture and counts the work, and trusts nothing of what it checks. It is small and invented: one of a real product needs a commit that its owner chooses. No model has done it |
| Tasks of real repositories, with a commit that does not move | [`task.toml`](../crates/lab-core/src/task.rs), `private_fixtures` | **works**: `a_commit_comes_once_and_leaves_no_history`. One is of a public repository, for [EXP-0041](../experiments/EXP-0041.toml). Those of private ones are for whoever has them |
| 1, 2, 4… 128 programs or runs at once, little by little, until something is full | `load`, `copies` | **works**: `load_grows_until_programs_fail`, `more_run_at_once_only_while_somebody_can_work`, `a_level_that_fills_the_machine_is_cut_and_the_rest_goes_on`. **Measured on Linux**, sessions with our provider and builds: [EXP-P14](../results/2026-12-github-linux/EXP-P14.md), [EXP-0018](../results/2026-12-github-linux/EXP-0018.md). **To measure** with the real one |
| Sessions of 8 to 24 hours, with cuts, and what changes with their time | `kind = "long"`, [B11](../suites/B11.toml) | **works** in seconds: `long`, with the real Claude Code and our provider, `the_lab_can_be_stopped_in_any_way_and_goes_on`, `a_session_that_gets_slower_is_told_from_tasks_that_are_longer`. **Unseen** for hours, and then **to measure** |

## Deciding

| What is asked | Where | How it is |
|---|---|---|
| Hypothesis, baseline, variant, thresholds, risks and way back, before measuring | [`experiments/`](../experiments), `cc-lab propose` | **works**: `a_threshold_that_changes_after_measuring_is_noticed` |
| Somebody else gets the same | `cc-lab reproduced` | **works** as a step: `to_reproduce_is_for_somebody_else_with_other_runs`. **To measure**: it takes another person |
| A person approves, and no program does | `cc-lab approve` | **works**: `an_agent_does_not_approve` |
| What touches security, the network or the whole computer, with a yes of its own | [`touches`](../crates/cc-lab/src/touches.rs), `cc-lab approve` | **works**: `what_touches_more_than_it_seems_wants_a_yes_of_its_own` |
| What nobody has looked at, with a yes of its own: no critical check took part, or something else is in place and was not measured together with it | [`unseen`](../crates/cc-lab/src/unseen.rs), `cc-lab approve`, `cc-lab adopt` | **works**: `whoever_approves_knows_that_no_critical_check_looked`, `what_is_in_place_and_was_not_measured_with_it_wants_a_yes_too` |
| What is in place counts as measured together only if the runs read the folder where it is | [`unseen`](../crates/cc-lab/src/unseen.rs), and `claude.user_folder` in each run | **works**: `runs_that_read_another_folder_did_not_have_what_is_in_place`, `together_is_only_what_the_runs_really_had`, `a_run_says_which_folder_of_the_user_claude_code_was_given`, `a_folder_of_the_user_is_known_by_its_real_path_and_does_not_say_it` |
| Putting it in place, and going back | `cc-lab adopt`, `rollback` | **works**: `there_and_back`, `somebody_pulled_the_plug_halfway` |
| What did not work stays | `cc-lab experiments list --state rejected` | **works**: `a_bad_answer_is_kept_and_cannot_be_approved` |
| The phases, and what each one lacks | [programme.md](programme.md), `cc-lab status` | **works**: `an_empty_lab_has_everything_to_do` |
| The risks, and what stands in between | [risks.md](risks.md) | **works**: what it names has its tests above |

## What remains to measure

Where `--spend` is, somebody pays: `cc-bench plan` says first how much at most, and Claude Code may do anything there, so read [this](../experiments/README.md#before-running-one).

| What | What it needs | Command |
|---|---|---|
| The same pieces on a Mac | A Mac, some hours, and nobody using it. `pieces/prepare.sh` before. EXP-P10 and EXP-P01 have arms to leave out if there is no `sudo` or no Zellij | `for one in $(seq -w 1 21) 25; do cc-bench --lab pieces run EXP-P$one; done` |
| Shells, search, builds, incremental or not, sccache and load on a Mac | A Mac, and the programs that each file names | `cc-bench run EXP-0028 EXP-0029 EXP-0033 EXP-B08 EXP-0026 EXP-0058 EXP-0059 EXP-0018` |
| Clones of APFS, priorities, Spotlight | A Mac, plugged in | `cc-bench run EXP-0023 EXP-0024 EXP-0025` |
| The energy mode of a Mac | A Mac, plugged in, two hours without anybody, and `pmset` with `sudo` | `cc-bench run EXP-0039` |
| Another disk | A computer with two, and a folder on the other one | `LAB_OTHER_DISK=FOLDER cc-bench run EXP-0040` |
| Builds and tests that two Macs share | Two Macs with the same toolchain, and the other one in `hosts.toml`. `cc-remote check` before | `cc-bench run EXP-0037`, and `cc-bench --lab pieces run EXP-P22 EXP-P23 EXP-P24` |
| Terminals | A Mac, and somebody who does not type meanwhile | `cc-bench run EXP-0027 EXP-0046 EXP-0047 EXP-0062`, and with Claude Code in them and our provider, `cc-bench --lab pieces run EXP-P25 --with ghostty` |
| The network to the service | Any computer. No credential, but it asks a real provider, so no machine of GitHub does | `cc-bench run EXP-0030 EXP-0031 EXP-0061`, and EXP-0032 and EXP-0049 with your own interfaces |
| The start of Claude Code and what measuring costs, with the real provider | Money: 150 short runs | `cc-bench run B01 B02 EXP-0020 --spend --limit-usd 40` |
| The baseline with what you have today. [Without it, it is there](../results/2026-12-real-model/README.md) | Money, and your own computer. On a machine of GitHub, with [`real-model`](../.github/workflows/real-model.yml), nobody has a configuration of today | `cc-bench run EXP-0001 --spend --limit-usd 40 --without-permissions` |
| Everything else that is **to measure** in a task, by its id: hooks, tools, ways to search, agents, MCP on demand, sccache, teams, the SDK, terminals | Money, and a machine that can be thrown away, as the one of [`real-model`](../.github/workflows/real-model.yml) | `cc-bench run EXP-0015 --spend --limit-usd 40 --without-permissions` |
| A change against what you have today, in the same blocks | The same, and an experiment with that arm. `cc-bench plan EXP` names it | `cc-bench run EXP-0015 --with "as it is today" --spend --limit-usd 40 --without-permissions` |
| The reserved tasks, once, when what is going to be adopted does not change any more | The same | `cc-bench run EXP-0015 --reserved --spend --limit-usd 40 --without-permissions` |
| Hours in one session | Money, and a machine for 80 hours | `cc-bench run B11 --spend --limit-usd 200 --without-permissions --work FOLDER` |
| Two cities, and somebody else who gets the same | Another person, or another place | The same command there, and `cc-lab reproduced EXP` |

## What nobody has seen yet

All of these are ready, and only somebody with the right thing in front can say that they are right:

- **On a real Mac:** the Neural Engine, efficiency cores, power modes, energy and heat, terminals and Metal with a real graphics processor, and the profile of an organisation. [What a virtual one has proved](mac.md).
- **With the real provider:** anything but [a clean Claude Code in five tasks, and two changes in its instructions](../results/2026-12-real-model/README.md). Every test uses [our own provider](../crates/cc-sim), so in them what a model writes in a summary, the limits of a real account, agents and MCP servers in front of a real model are only recordings or a script. That Claude Code acts on them, and what it says then, [is seen](../crates/cc-profiler/tests/seen.rs) with the real program.
