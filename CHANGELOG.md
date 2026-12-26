# Changes

What changes for whoever uses the lab, newest first. The format is that of [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow [Semantic Versioning](https://semver.org/spec/v2.0.0.html). Until 1.0, anything can change between 0.x versions.

A change that makes old numbers not comparable with new ones, such as another way to work out a metric, says so in bold.

## [Unreleased]

### Added

- **A new program, [`cc-past`](crates/cc-past), says where the time and the money of the sessions that you already had went**, from the files that Claude Code leaves and without running anything again. `list` has how long each one took, worked and waited for you, `show` has one from the inside, with its rounds, its agents, its tools and for whom the end was waiting, `cost` adds up by day, project, model or type of agent, `compare` puts two next to each other, and `page` writes one as a file to look at. Nothing that was said comes out, nor any path, and with `--no-names` no name either. The prices are in a table of yours, `prices.toml`: nobody ships one.
- [The first comparison with the real model](results/2026-12-real-model/README.md#one-line-in-place-of-a-summary): with one line at the end in place of a summary, two short tasks take 15 % less.
- [The second one](results/2026-12-real-model/README.md#asking-for-agents): when its instructions ask for agents, a large task of parts that need nothing from each other takes 39 % less, and costs 1.7 times as much.

### Fixed

- `cc-report` said "1 blocks".

## [0.1.0] - 2026-12-25

The first version. What is under "Changed" and "Fixed" is for whoever used `main` before it.

### Added

- [The first measurement with the real model](results/2026-12-real-model/README.md): five tasks, three times each, with a clean Claude Code. It says how long they take, where the time goes and what a comparison costs.
- [`real-model`](.github/workflows/real-model.yml) runs experiments with the real model on a machine of GitHub. A person starts it, with a login of theirs and a limit in dollars. What the first block says is there before the others end.
- `cc-bench run --blocks 1` runs one block, to look at it. `--resume` goes on with the others.
- Every run says how much processor and memory Claude Code itself, compilers, servers of MCP and the rest used: `itself_*`, `compilers_*`, `mcp_*`, `others_*`. `cc-report run` has a table by program. Also new for a run: `memory_compressed_bytes`, `cpu_performance_ratio`, `cpu_efficiency_ratio` and `page_faults`. Runs of before do not have them.
- `cc-mcp audit` says which tools give large answers and have nothing to ask for less, which answers the model saw only in part, how many tools do not say how their answers are, and what several tools of a server repeat.
- `cc-mcp audit --load FILE` takes what `cc-mcp load` printed, and says from how many calls at once each server gets no faster or begins to fail. Without it, it says how to measure that.
- `cc-term probe terminals --seen front,hidden` measures each terminal with its window in front and where nobody sees it, also with `--windows`. On a Mac it hides the application that it started, and under X11 it unmaps the window with `xdotool`. A window that does not hide, or comes back, is a failure and not a number. [EXP-0062](experiments/EXP-0062.toml) asks it of each terminal.
- **Eight tasks say all that their checks look at** (EP-02 to 06 and EP-08 to 10). In EP-10 the first work of the real model was rejected for three things that our pages did not say. Runs of before do not count with new ones.
- **`cc-bench run` leaves the reserved tasks out**, and says which. `--reserved` runs those and no others, once, when what is going to be adopted does not change any more.
- Every experiment of whole tasks can have another arm in the same blocks, with what you have today: `--with "as it is today"`. Only factorials have none. [EXP-0056](experiments/EXP-0056.toml) has small, medium and large tasks, cold and warm, alone and four at once.
- `cc-lab approve` says what a change touches of security, of the network and of the whole computer, and wants a yes for each. `cc-lab adopt` puts nothing in place that nobody said yes to.
- Every run says how many times tools were called and how many of those calls failed, also for each agent, and how much processor Claude Code used: `tool_calls`, `tool_errors`, `claude_cpu_ms`. `cc-mcp audit --usage` says the tokens of the answers, as an estimate.
- `cc-mcp probe obeys` says whether a server stops when a call is cancelled, what it does when nobody waits any more, and whether the same call twice gives the same answer. `cc-mcp audit` names the tools that nobody may try again when an answer is lost, and those that contradict themselves.
- **Each run has an empty lab of its own**, with its cache and its services. Those that run at once share only the turns for builds, and `queue_ms` is known when a build asks for one.
- `cc-report run` has a table with what each agent took, asked and wrote, and another with the commands that failed and their return codes. It says for how long the machine was hot or short of memory.
- `cc-report experiment` has a table with each task by itself, if there are several, and one with where the time of the accepted runs went.
- `cc-report experiment` says the tokens per second of all that run at once, and the slowest requests, at each level. It warns when two arms did not have the same plan, and says which checks said no and how often, so that work that was nearly right can be told from work that was all wrong.
- `cc-net probe route` says the way to a server, hop by hop, with the `traceroute` of the system.
- `isp` in `lab.toml` says who gives each connection, and two of them can be compared ([EXP-0049](experiments/EXP-0049.toml)).
- `cc-resources probe beside` measures what builds and agents take from each other, and tells rustc from the linker ([EXP-P19](pieces/experiments/EXP-P19.toml)).
- An arm can say its plugins, one process for a whole conversation or a new one for each message, and to print only a log (`mode = "text"` or `"json"`): [EXP-0050](experiments/EXP-0050.toml), [EXP-0051](experiments/EXP-0051.toml), [EXP-0021](experiments/EXP-0021.toml).
- `cc-bench run --with ARM` also runs what is too much for most machines, and an arm can say what it `needs`, so that it is left out where that is not installed. `cc-term probe terminals --installed` says whether a terminal is there, and opens nothing.
- An arm says what it `offers` to Claude Code, such as `cc-cache`. Nothing runs if that is not installed, and `offered_uses` says how often somebody used it. It can be a tool of Claude Code itself too, such as `tool:Grep`. With it, our own pieces can be measured in whole tasks: [EXP-0052](experiments/EXP-0052.toml) to 0055.
- Experiments for the build after a small change, in parts or whole ([EXP-0058](experiments/EXP-0058.toml)), for going back to what was compiled before ([EXP-0059](experiments/EXP-0059.toml)), for four ways to find something in the code with the same tasks ([EXP-0060](experiments/EXP-0060.toml)), and for two routes to the service ([EXP-0061](experiments/EXP-0061.toml)). A VPN and both terminals called Tern are arms of those that there were.
- **An experiment can have rules, and a program says of each run which ones were kept** (`[[rule]]`), apart from whether the work is right: `rules_kept`, `rules_broken`, and a table in `cc-report experiment`. **The rules of EXP-0008 and EXP-0009 are others now, so do not compare their old runs with new ones.**
- Every run says for how many calls somebody had to be asked, how many were denied and by whom, and how often hooks ran, failed or stopped something: `permissions_asked`, `permissions_denied`, `denied_by_*`, `hooks_run`, `hooks_failed`, `hooks_blocked`.
- `cc-lab approve` also wants a yes when no critical check looked at a change, and when something else is in place that nobody measured together with it. `cc-lab adopt` looks at that again. Each run says which folder of the user it read, by a fingerprint, because what is in another one was not measured. Runs from before do not say it, so for them it asks too.
- Whoever does a blind review judges by criteria that are written before (`criteria` in `[decision]`), with a score for each one. `cc-report` and `cc-lab` say the scores.
- **`cc-report prune` and `archive` look at all that is in `data/`,** and not only at the runs: logs, profiles, telemetry and events. [One list](crates/lab-core/src/kept.rs) says until when each thing stays.
- `cc-resources` does not begin another build while everybody waits for the disk (`serve --disk-waiting`), and every run says how much that was: `disk_waiting_ratio`.
- `cc-audit claude` says when your Claude Code is another version than the one that it knows, with the options that are new and those that are gone. `cc-host inventory` says how hot the machine is and what it draws.
- `cc-disk worktree hook --sparse FOLDER` gives the worktrees of Claude Code only some folders.
- `deploy/feed.py --run last` puts a run that has ended into Jaeger, with its builds.
- An arm can put Claude Code in a real terminal or in a multiplexer for a whole task: `terminal = "ghostty"`, or `rio`, `tern`, `tern-stencil`, `alacritty`, `apple-terminal`, `tmux` or `zellij`. Each run says how much processor and memory it used, `terminal_cpu_ms` and `terminal_memory_bytes`: [EXP-0057](experiments/EXP-0057.toml), and [EXP-P25](pieces/experiments/EXP-P25.toml) without a model.
- `cc-disk worktree hook` makes the worktrees of Claude Code warm.
- A task about code that somebody else wrote: six questions about a real program, whose answers are proved. **EXP-B06 and EXP-B12 have it, so do not compare their old runs with new ones.**
- A task with video that looks worse since somebody made it faster. Its checks measure the picture and count the work. **EXP-B12 has it, so do not compare its old runs with new ones.**
- `cc-net tunnel` takes a program out through the interface that somebody says, without opening what it says. With it, the first token of Claude Code can be compared between ways out ([EXP-0042](experiments/EXP-0042.toml)).
- A command that starts Claude Code, as in B01 to B04, says its tokens, `cache_share`, and with only one request also `ttft_ms_p50` and `tps_active`, and not only its cost.
- `cc-host` says the temperature of the hottest core of a Mac and what the whole machine draws, without root. Nobody has seen it on a real one yet.
- Experiments for finding files, the power modes, another disk, a real repository, and terminal, shell, MCP, cache and builds together: [EXP-0038](experiments/EXP-0038.toml) to 0042, and [EXP-0048](experiments/EXP-0048.toml).
- `cc-term probe terminals` opens many windows of a terminal at once (`--windows`), puts our renderer in them (`--ways`), and says how busy the graphics are (`gpu_ratio`). `cc-term probe keys` times a key until the program has it.
- `cc-mcp audit` says how each tool was used and what each server needs. `cc-mcp proxy` can keep several processes of a server, and `cc-mcp probe session` measures one by stdio and by HTTP ([EXP-P17](pieces/experiments/EXP-P17.toml), [EXP-P18](pieces/experiments/EXP-P18.toml)).
- A task can say which servers of MCP it brings. A run without them does not count.
- Each run with the real provider says how far it was, before and after: `rtt_ms` and `jitter_ms`.
- An arm can interrupt a task at a line of a file (`cuts`), and take it up again. [EXP-0043](experiments/EXP-0043.toml) does it with a job of hours.
- An experiment can ask for a review by somebody who does not know whose the work is (`review` in `[decision]`). `cc-report` says whether it is there, and `cc-lab` waits for it.
- `cc-audit` says what skills and plugins need, and which tools Claude Code itself has.
- `cc-lab incident` writes down when the service, the network or the machine was wrong, and `cc-report` says which runs were in it.
- `cc-prompt` can change facts that it planted and count the old values that come back, and move a part of the instructions to a rule for some files.
- Experiments for sessions that go on, for stale ones, and for many windows and keys: [EXP-0044](experiments/EXP-0044.toml) to 0047. EXP-0008, 0009, 0010 and 0027 have more arms.
- `cc-report table` gives runs, metrics, samples, events and experiments to other programs, as CSV or as JSON lines.
- `cc-remote spread` runs the tests of a workspace in parts, and makes its programs, on several machines at once. `cc-remote spread crates` is for one build that you wait for: Cargo builds here as always, and the others make the code of its libraries.
- The first version: sixteen programs that measure, compare and decide, ten tasks with hidden checks, twelve benchmarks and an initial list of experiments. [docs/architecture.md](docs/architecture.md) has the parts, and [docs/coverage.md](docs/coverage.md) what is missing.
- [`pieces/`](pieces): experiments that cost nothing, also the real Claude Code with our provider, and [what came out of them on Linux](results/2026-12-github-linux/README.md). For them, `simulate` and `select` in a command or a probe.

### Changed

- `cc-cache` no longer starts linkers, the words of `CC` or `cargo-…` programs to ask for their version: their content and their place count. Two configurations with the same relative linker are two programs, and `RUSTC`, `RUSTDOC` and the wrappers count by their content. What it kept before is not found any more, and `cc-cache gc` makes room.
- When several sources say how large an answer of an MCP tool was, `cc-mcp audit --usage` counts the largest, because the stream only has what Claude Code put in place of one that was cut. An answer in blocks is as large as its text, without the JSON around it. So the sizes can be a little higher or lower than before.
- `cc-mcp load` refuses an `--at-once` that is 0 or larger than `--calls`, because there would never be so many at once.
- **`cc-bench` no longer leaves the conversation in the folder of a run that has ended.** It is deleted, or encrypted for `encrypt_to`. With `--keep-conversation` it stays.
- **How many runs of Claude Code go at once is not drawn any more: it goes up in each block**, and stops when more of them get no more done, none can work, or the machine is full. The report says where and why. So an experiment with several numbers in `copies` that was left in the middle cannot go on, and `cc-bench` says it.
- **`min_improvement` is 0 when an experiment does not say it, and it was 0.05.** So an experiment without that line can be adopted now with less than 5% better. Each of ours says its own in its file, nearly always 0.05, and so does the draft of `cc-lab propose`.
- **`drain_ms` of `cc-term probe terminals` ends with another question to the terminal**, so do not compare it with older numbers.
- **Two arms are compared only in the levels that both of them tried in the same block.** Before, one that could take more runs at once lost for it.
- **The key of `cc-cache` has the C compiler, the linkers, the SDK of a Mac and the program of a subcommand of Cargo**, so what it kept before is not found any more. `cc-cache gc` makes room.
- Every experiment that proposes something has a reserved task, because nothing is approved without one.
- In the mode `interactive`, Claude Code does not hear any more in which terminal whoever measures is.
- `cc-lab propose` begins with three arms: how it is now, what is proposed, and a third way.

### Fixed

- **A median has no interval with fewer than five blocks.** Reports showed one from two on and called it 95 %, and with two it is right half of the times.
- `cc-term probe terminals` opened the Tern of Stencil with the settings and the sessions of its owner. Now it has its own, new each time, leaves no link to itself in their home and nothing in their logs, and shows none of the cards of its first start. With the same ones it took our windows, which are there for some seconds, for a fault of its own, and one of every three only offered to bring back what it had. It is still not opened while its owner has it open, and `cc-bench run` says so before anything is spent. If its owner opens it halfway, the experiment stops there and that run is no failure.
- `cc-term` said that a terminal did not answer if it leaves a number out when it says what it is, as kitty and the Tern of Stencil do. So nothing of that Tern was ever measured.
- `cc-term probe terminals` waited two minutes for a terminal that had ended already, and did not say what it had said. Now it says so at once. One that does nothing is still waited for, and then its last words are told. On a Mac this is only so for the Tern of Stencil, because the system starts the others.
- `cc-term probe terminals` and `probe mux` could end another window or session of the same program that a person had opened meanwhile. Now they measure and end only what they started.
- What macOS keeps for the copy of a terminal stayed in `~/Library` for ever if somebody killed `cc-term`. Now the next one takes it away.
- A level that was too much for one arm of an experiment could end it for the others, and one that was cut while it was written down counted twice.
- A log could be turned over while somebody wrote to it, and two programs that did it at once could lose a whole one.
- `cc-report dashboard serve` did not end with 130 if somebody pressed Ctrl-C just when it said its address, and the daemon of `cc-mcp` could miss a Ctrl-C.
- If `data` or `private` of a lab was a link to another disk, Git did not ignore the link. `cc-lab init` now writes the rule without a `/` at its end.
- **Do not compare a task in a terminal, with `mode = "interactive"`, with those from before: they were up to 0.4 s longer, and that was us.** Our terminal never answered when Claude Code asked which one it is, and Claude Code then takes longer to leave. In every terminal we also waited longer than we had to before the key that ends the session.
- What Claude Code had started just before a cut went on, and could still write in the copy when the work was checked. Now somebody looks for it before Claude Code ends, and ends it with the rest.
- After a `cc-bench` that somebody had killed, its Claude Code went on, on a Mac also next to the one that took the session up. Now the next `cc-bench run` first ends all that was left.
- `cc-resources` and `cc-term` said "invalid argument" on a Mac, and the shim of `cc-mcp` did without the daemon, when the other side of a socket had just gone.
- `cc-report` said zero builds where nobody had looked. Now it says that it is unknown, and why.
- `cc-term probe terminals` with several windows failed on a Mac with Alacritty 0.17, which sometimes hangs up on whoever asks for one more. Now it asks again.
- The same with the Terminal of Apple, where several copies at once ended with an error. Now all the windows are of one copy.
- `cc-bench check` and an arm with `mcp_config` did not find their files if `--lab` was a relative path, and two labs that were both said as `.` shared their sockets.
- `cc-disk worktree add` failed if somebody was making another worktree at that moment, and could leave its branch behind.
- `cc-bench` measured for hours with a program that did not say the number that decides. Now that is a failure.
- `cc-report` judged an experiment by what its file says now. What was written before measuring decides, and the answer says what has changed since.
- `cc-bench` did not notice that somebody had built the program that it measures again, halfway. The runs of the new one are left out, and they say why.
- `cc-mcp proxy` kept in memory whatever a client did not read. Now that has a limit, and such a client is hung up on.
- `cc-bench` waited until the time was over for a session in a terminal that had ended with an error. Now it is a failure at once, and every failure says what the provider answered.
- `cc-bench` with `--only` said how many runs the whole experiment has. Now it says those that it is going to start, and `cc-bench plan` takes `--only` too.
- **`agents`, `compactions` and `requests_failed` can be lower than before.** Whoever writes a summary for Claude Code is no agent, a summary that failed is none, and an answer that the model refused or that had no room for its end is not a request that failed.
- `cc-host probe qos` could take more than an hour on a busy Mac, because the lowest priorities hardly get a processor there. Now a priority that needs more than 30 seconds is not asked again, and that is said.
- `cc-disk probe search` never knew whether Spotlight was on, because it asked about the folder and not about its volume.
- `cc-term probe shells --interactive` took a shell for a failure if the last line of somebody's configuration was a condition that was not true.
- `cc-host` and `cc-audit machine` say sizes and shares as people read them, and leave out the volumes that macOS and Xcode have for themselves. With `--json`, numbers are as they were measured.
- `cc-term` and `cc-disk` say times, sizes and shares as the other programs do: MiB and not MB, and 79.4% and not 0.794.
- `cc-term probe scale` took longer for each terminal than for the one before, because of the memory of our own screens.
- `cc-host probe deep --with xctrace` found no program that was only in the PATH.
- `cc-mcp` said that a variable was missing although it had a default.
- `cc-mcp shim` gave up if it came in while the daemon was ending. Now it asks the next one.

[Unreleased]: https://github.com/manurueda/extreme-performance-lab/compare/v0.1.0...main
[0.1.0]: https://github.com/manurueda/extreme-performance-lab/releases/tag/v0.1.0
