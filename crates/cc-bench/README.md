# cc-bench

Prepares tasks, runs experiments and checks the work. It starts Claude Code as a person would and does not steer it: how many agents there are, and what each one does, is for Claude to decide and for us to count.

## Is a task good for measuring?

```console
$ cc-bench check EP-01
good EP-01
  beginning: fails 1 of 3 (hidden tests), 12.4 s
  reference: passes 3 of 3, 11.9 s
```

For each task it looks at three things, every time in a fresh copy:

- **The beginning alone fails** at least one check. If it does not, there is nothing to do.
- **With the reference everything passes.** If it does not, nobody can.
- **Nothing that is hidden is shown**: not the hidden files, not the reference, not under another name.

It also reads the prompt, the limits and what a tool may have left in the beginning. It ends with 0 if all are good, 1 if one is not and 2 if it could not look.

| Option | What for |
|---|---|
| `--read-only` | Only what can be seen without running anything |
| `--beginning-only`, `--reference-only` | Only one half |
| `--repeat 5` | The reference has to pass every time. It finds checks that fail now and then |
| `--keep` | Leaves the copies there and says where, to look at them |
| `--work FOLDER` | Makes the copies there, and not where the system has what is temporary |

Tasks are said by their id or their folder. Without any, all those in `fixtures/` and in the `private_fixtures` of `lab.toml` are looked at.

### What a task can count on

- The copy is outside of any other repository. It is one of its own, with one commit, no remote and no history. The same task always gives the same commit. If it begins in several folders and none is the working directory itself, each folder is a repository.
- The setup and the checks run without a shell, in a group of processes of their own, with our environment except for what looks like a secret or is for Claude Code. When one ends, whatever it left running is ended.
- The hidden files are put over the copy just before the check that wants them. Whatever has the same name is replaced, a link is never followed, and what was not as in the beginning is written down. Before the work is kept they go, with every folder that has come since the checks began, such as what they compiled.
- A test that somebody adds next to the hidden ones stays there. So name the tests that decide, or hide the file that lists them.

## Running an experiment

```console
$ cc-bench list                                      # the experiments, the suites and the tasks
$ cc-bench plan EXP-0001 --limit-usd 40              # the order, how long and how much at most, without running anything
$ cc-bench run EXP-0033                              # what costs nothing: programs of this machine, or our provider
$ cc-bench run EXP-0020 --spend --limit-usd 40       # the real provider, which somebody pays
$ cc-bench run EXP-0001 --spend --limit-usd 40 --without-permissions   # and Claude Code may do anything: read below
$ cc-bench run EXP-0033 --blocks 1                   # one block, to look at it before the others
$ cc-bench run EXP-0033 --resume                     # goes on with what is missing, in the same order
$ cc-bench run EXP-0028 --only zsh --only "zsh -f"   # only two arms; it takes tasks too
$ cc-bench run EXP-0046 --with "50 windows"           # and what only runs if somebody asks
$ cc-bench plan EXP-0004 --reserved                  # the tasks that are for the end, and no others
$ cc-bench run B08                                   # a suite
$ cc-bench run EXP-0033 --keep-conversation          # leaves what was said in the folders of the runs: see below
```

An experiment is a TOML file in `experiments/` ([its fields](../lab-core/src/experiment.rs)), and a suite is a file in `suites/` with `id`, `title` and `experiments`, a list of ids. In each block every arm runs once with every task, in an order that is drawn from the seed.

**The reserved tasks wait for the end.** An experiment names tasks of [both halves](../../docs/tasks.md#development-and-reserved), and `run` leaves the reserved ones out and says which. With `--reserved` it runs those and no others: once, when what is going to be adopted does not change any more. They are a measurement of their own, so `--resume` never mixes the two halves.

Each run has a folder, `data/runs/<run>/`. `run.json` is written last, so a folder without one is of a run that nobody finished. Runs that fail, that do not end in time and that somebody stops are written down too.

**A command can cost money too.** If one starts `claude` by itself, as in `sh -c "claude -p …"`, it also wants `--spend` and `--limit-usd`. It has to print JSON (`--output-format json` or `stream-json`), because that is where Claude Code says what it cost, and if a run does not say it, the experiment ends there. Fast mode is off for it too.

**A copy of a task is no sandbox.** Most experiments with tasks have `permission_mode = "bypassPermissions"`, because nobody is there to say yes. Then whatever the model decides runs as you, and it can read, change, delete or send anything that you can, also outside of the copy. So with the real provider such an arm does not run unless you say `--without-permissions` as well as `--spend`. `plan` says which arms they are, and `--resume` asks again.

Do it in a container, in a virtual machine, or as a user of its own that has nothing of yours. There, give Claude Code a login that you can take away.

It is asked for the mode wherever an arm says it: in its field, its arguments, its settings, its variables, a profile that it puts in `.claude/`, and in a command that starts `claude` by itself. A simulated run does not need it, because there what runs is what the scenario says.

Only the files right in `experiments/` are experiments. What is in folders inside is of one of them.

It ends with 0 if everything ran, 1 if it ended early and says why, 2 if it could not begin, and 130 after Ctrl-C. It ends early if:

- so many runs in a row fail for something that is not their work (`schedule.stop_after_failures`);
- the money that was said is spent;
- the machine is out of memory, too hot, or its disk is full.

### What can run

| Workload | What is measured |
|---|---|
| `command` | A program, from outside: `wall_ms`, `user_ms`, `system_ms`, `max_rss_bytes`, `page_faults`, and `energy_mj` on a Mac. `start_ms` is what it costs to start a program that does nothing, and `own_ms` is `wall_ms` without that. If it takes longer than a second, also `cpu_ratio`, `gpu_ratio`, `memory_used_bytes` and `swap_used_bytes` of the whole machine meanwhile. If it starts Claude Code with `--output-format json`, what that says of itself too: the cost, the tokens and `cache_share`, and with only one request also `ttft_ms_p50` and `tps_active`, as estimates |
| `probe` | A program that prints [measures](../lab-core/src/measure.rs). The number of a run is the median of the samples. If several measures have the same metric, what tells them apart is in its name: `wall_ms{shell=zsh}`. The machine is looked at as with `command` |
| `load` | More and more copies of a program at once: `runs_per_s`, `failed_ratio`, `cpu_ratio` and the ones of `command`. It ends when two levels in a row do not get 5% more done, when they fail, or when the machine is full, and the next level is written down as stopped, with the reason. It says nothing about the agents of Claude Code |
| `claude` | Claude Code with a task. With several numbers in `copies`, so many runs begin at once, and in each block they go up as with `load`: an arm gets no more of them with a task when two levels in a row do not get 5% more done, when none of them can work, or when the machine has been full for 10 s, and then that level is cut in the middle. How many agents each run launches is for Claude |
| `long` | Claude Code for hours in one session, with one task after another. [See below](#a-session-of-many-hours) |

A cold run gets caches of its own, that are empty. Nobody empties yours.

A task can bring MCP servers (`servers = ".mcp.json"` in its `task.toml`). Then Claude Code gets them in every arm, with all of their tools allowed. An arm with a `mcp_config` has its own servers and those of the task, and if two have the same name, the one of the arm. If one of the task was not connected, the run says so in its `problems` and does not count. A session of `long` cannot have such a task.

Fields for a `command` or a `probe`:

```toml
[workload]
kind = "probe"
command = ["cc-term", "--json", "probe", "mux", "--rounds", "1"]
select = { mux = "{mux}", session = "{session}" }   # of all that it compares, each arm is one thing
simulate = "scenario.toml"                          # for one that starts `claude`: our provider answers, and nobody pays
needs = ["cc-term", "probe", "terminals", "--installed", "--only", "{terminal}"]   # only for a probe
```

- **`select`** keeps the measures that have these labels. A probe that compares several things by itself becomes an experiment with an arm for each one. Each run still measures all of them.
- **`needs`** is a command that opens and changes nothing, and is asked once for each arm before anything runs. If it does not end with 0, that arm is left out, and `run` says so with the last line that it printed. So an experiment can name four terminals, and run with the ones that are here.
- **`simulate`** starts [our provider](../cc-sim) for each run and gives its address to the program, with a key that is none and a folder of configuration that is not yours. The runs of an experiment share that folder, as yours would be, and a cold run has a new one. The results are `simulated`. If the program does not ask what the scenario expects, that is in the `problems` of the run.

[`pieces/`](../../pieces) has experiments with `select` and `simulate`, and [EXP-0046](../../experiments/EXP-0046.toml) has `needs`.

**What is too much for most machines** has `if_asked = true`, in an arm or in a level of a factor:

```toml
[[factor]]
name = "windows"
levels = [
  { name = "1 window", vars = { windows = "1" } },
  { name = "100 windows", vars = { windows = "100" }, if_asked = true },
]
```

It only runs with `--with "100 windows"`, which adds it to the rest, or if `--only` names it. `plan` says what is waiting, and `--resume --with "100 windows"` adds it to what was already measured. The first level, or the baseline, always runs.

### Claude Code

t0 is when it gets the prompt, and t1 is when the last check has passed. Both are in `events.jsonl`, with what the stream, the telemetry and the machine say, and the numbers come from [`lab-trace`](../lab-trace).

- **Set up by flags.** Model and effort are always said. Fast mode is off with its variable and with both settings, also if an arm says something else. Variables that would win over the flags are taken away, and it does not update itself.
- **Five modes.** `headless` is `claude -p` with `--output-format stream-json`. `text` and `json` are `claude -p` with those formats, written to a file: [see below](#only-a-log). `interactive` is Claude Code in a terminal of ours, that says which kind of terminal it is as a real one does, answers whether the folder can be trusted, and leaves when a hook says that the work is delivered, or that the turn ended with an error, which is a failure. `sdk` is the official Agent SDK, that starts the same Claude Code. They are different variants.
- **A real terminal around it**: `terminal = "ghostty"` next to `mode = "interactive"`, or `rio`, `tern`, `tern-stencil`, `alacritty`, `apple-terminal`, `tmux`, `zellij`. A window, or a session of a multiplexer in a terminal of ours, opens before the clock runs and closes after it. Claude Code stays our child, with the size and the variables of that window, and what it writes [goes there through a socket and a program of ours](../cc-term#a-window-for-whole-tasks): one hop more than a person has. It waits while the terminal does not read, but for some kilobytes that fit in between. The hop is in every one of them and not in our terminal that draws nothing, so what one takes more than ours is the terminal and the hop together.
  - One that is not installed, a Tern of Stencil that its owner has open, or a machine without a screen, leaves its arm out before anything runs. If that changes halfway, the experiment stops there, and `--resume` goes on. A window that does not open, or that goes away in the middle, is a run that `failed`, and says why.
  - Windows take the keyboard, and what somebody types there goes to Claude Code. If the terminal gives another size than 120x40, the events of the run say so. If somebody changes it later, Claude Code does not hear of it.
  - The record has its name and its version. `terminal_cpu_ms` and `terminal_memory_bytes` are of its processes.
- **The Agent SDK** has to be there already: `sdk = { folder = "../private/sdk", version = "0.3.358" }`, and `npm install --prefix private/sdk @anthropic-ai/claude-agent-sdk@0.3.358` puts it there. Nothing here installs it, and with another version nothing runs. A [driver](src/claude/sdk.mjs) of ours gives it the same instructions, tools and settings, and prints its messages, which are the lines of `claude -p`. It is the one for TypeScript, because the one for Python gives objects that have lost names, such as those of the requests.
- **Agents, their profiles and teams** are what an arm says with variables, settings and files, as Claude Code takes them: `CLAUDE_CODE_DISABLE_BACKGROUND_TASKS`, `.claude/agents/NAME.md`, `CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS`. No option here says how many. Teams only exist in the mode `interactive`: there, `team_members` and `team_messages` say what there was, and a run ends when the main agent has had the last word and every member rests. `first_delivery_ms` is there the first time that the main agent stops, which can be only to wait for the others.
- **What an arm only offers** is in its `offers`: the name of a program that a paragraph or a hook names, `mcp__SERVER` for a server of its `mcp_config`, or `tool:NAME` for a tool of Claude Code itself, such as `tool:Grep`. If it is not installed, nothing runs and nothing is spent. rustup puts a name in the `PATH` for each of its tools, also for those that it has not got, so a tool of rustup is started once in the folder of the task before Claude Code is, and if it does not start, the experiment stops there and says why. Each run says in `offered_uses` how often it was used, by agents too. A run where nobody used it counts like the others, and `cc-report` says how many those were. A server that did not start, or a tool that the session did not have, is a problem of the run.

  ```toml
  [[arm]]
  name = "cc-cache"
  offers = ["cc-cache"]
  claude = { files = { "CLAUDE.md" = "files/cc-cache.md" } }
  ```
- **Permissions.** Without `permission_mode`, Claude Code asks and nobody answers, so hardly anything is allowed. An experiment should say it.
- **When its time is over** it gets what Ctrl-C sends, then `SIGTERM`, and at last `SIGKILL`. Then whatever it had started is ended, also outside of its group, before anything is checked.
- **What was seen against what was asked.** Another model, effort, version or speed is in the `problems` of the run, and so is any difference with the first runs that `varies` does not say. Such a run stays in the records and out of the statistics.
- **Work goes back** only if the workload says `send_back`: Claude Code is told which checks failed, with the end of what they wrote. Those checks run in another copy, so that nothing hidden stays where it goes on.
- **Whether the rules were kept** is asked after the checks, out of the time of the task, by the commands of the `[[rule]]` of the experiment. The record has each one in `rules` as kept, broken, not applying or unknown with its reason, and nothing of that changes the outcome. [How to write one](../../experiments/README.md#rules-that-a-program-can-look-at).
- **Nobody tells it where the lab is.** The hidden checks and the records are there. If its settings have the hook of `cc-profiler`, that writes next to the copy, and we take it from there.
- **If the money ends in the middle of a run**, that run does not count and the experiment ends there. With less and less for each run, only the cheap ones would be left. Whatever ran at once with a run that we stopped runs again with it.
- **A task that changes is another task.** Its fingerprint is in each record, and `--resume` does not go on with another one. The same goes for the program that a `command`, a `probe` or a `load` starts: if somebody builds it again halfway, the runs of the new one are left out, and they say why. It is the file of the program, and not what it reads or starts.
- **Critical checks.** Each record has the checks that its task calls `critical`, and they decide in every experiment, also in one whose `decision.critical_checks` does not name them.
- **What was said before** the task goes in `session = { before = ["a.md"], then = "resume" }`, or `compact`, or `fresh`. With `facts = 20`, so many facts that nobody could guess are planted there, and `facts_right_ratio` says how many came back after the work. With `changed = 8`, the last turn says that eight of them are now others, and `facts_stale_ratio` says for how many of those the old value came back.

A real run uses the login that you have, as Claude Code finds it by itself. We never read it. A simulated run, and a cold one, have a folder of configuration of their own. In there is no login, so a cold real run needs one in a variable, such as `CLAUDE_CODE_OAUTH_TOKEN`.

### The lab of a run

What runs inside of a run can use our programs: Claude Code, the servers of a task, its setup and its checks. All of them hear this, the same in every arm, whatever an arm says:

| Variable | What it says |
|---|---|
| `CC_LAB_HOME` | An empty lab that is only of this run, in a folder apart from the copy |
| `CC_RESOURCES_LAB` | Who gives the turns to all the copies that run at once |
| `CC_LAB_RUN_ID` | Which run it is |

- **`cc-cache` and `cc-index` are cold in each run, and shared inside of it.** What one agent built the others find, and the next run does not. The copies that run at once do not see each other's. An arm that wants them warm has to warm them in the setup of the task.
- **The turns are of the machine.** With `copies = [4]` the four copies ask the same server of [`cc-resources`](../cc-resources), as they would on the computer of somebody who has four windows open. It has all the processors, it is new each time, also with one copy, and it is a part of `cc-bench`. A command only has to say `cc-resources run -- cargo test`, without `--lab`.
- **When the run ends**, what the server said of it goes to its `events.jsonl`, so `queue_ms` is how long its builds waited. Only the turns that were asked for between the prompt and the last check count, and those of the setup do not. If nothing asked for a turn, `queue_ms` is unknown.
- **Then whoever listens in that lab is ended**, with all that they started, also a server that had left its group. The folder goes, and so do the sockets.
- **A session of hours** has one lab for all of it, through its cuts, and also when `--resume` goes on another day. Who gives the turns is new each time that `cc-bench` starts. If `cc-bench` itself is killed, the turns of that time are lost.
- **`cc-bench check`** gives a lab of its own to each copy too.
- **A `command`, a `probe` and a `load`** run in the folder of the lab that measures, and find that one, because what they measure can be about it. They do not get these variables.

### Only a log

With `mode = "text"` or `mode = "json"`, Claude Code prints its answer once, at its end, into `claude.log.txt`. It is what a script does that keeps a log, and there the lab knows less:

- **When it delivers** is said by a hook of ours for `Stop`, as in a terminal. With a stream there is no such hook, so an arm with a log has one short program more, at the end.
- **The model, the tokens, the cost and the tools** come from the telemetry. If it says nothing, they are unknown and the run says so.
- **What only the stream says is unknown**: which tools, servers and plugins the session had, how the text came piece by piece, and what the harness said between requests. So `plugins` cannot be asked for in these modes.
- **How it ended** is its exit code, with the last line of the log as the reason. That the money was over is read in there too.

### Plugins

An arm can say which plugins its session has, without installing any:

```toml
[workload.claude]
setting_sources = ["project"]        # the settings of the user can bring others

[[arm]]
name = "no plugins"
role = "baseline"
claude = { plugins = [] }

[[arm]]
name = "one of a folder, and one of mine"
claude = { plugins = ["files/my-plugin", "@reviewer"] }
```

A folder is said from where the experiment is. `@NAME` is one of those in `plugins = ["../my-plugins/reviewer"]` of `lab.toml`, by the name in its `plugin.json`, and `@*` are all of them. So [EXP-0050](../../experiments/EXP-0050.toml) can measure yours, and nobody has to write them there.

- **They are looked at before anything is spent**: that the folder and its manifest are there, that no two have the same name, and that no link goes out of it.
- **Claude Code gets a copy**, with `--plugin-dir`, or `plugins` in the Agent SDK. Their settings and hooks are the ones of the copy.
- **The record has the name and the SHA-256 of what is inside**, and never where it was. If one changes halfway, the runs after it do not count.
- **The session has to have had exactly those.** It says so when it begins. If one is missing, did not load, or there is one more, that is in the `problems` of the run. Those that Claude Code brings itself do not matter.
- **A plugin is a program of somebody.** Its hooks and servers run as you, as the ones of an installed one do.

### A task that is interrupted

An arm can say at which lines of a file of the copy Claude Code is killed:

```toml
[[arm]]
name = "interrupted twice"
env = { PRESS_PACE_MS = "15000" }   # for what the task brings, and the same in all arms
cuts = [{ file = "shop/ledger.log", lines = 60 }, { file = "shop/ledger.log", lines = 160 }]
```

When the file has that many lines, the group of processes of Claude Code gets `SIGKILL`. Another process goes on at once with `--resume`, in the same folder, with the same flags and what is left of the time and the money. It hears that it was stopped, and the whole task again. This goes on until the work is done, and t0 is the one of the first process.

- **A line is the same moment of the work in every arm**, which a number of seconds is not. The file is looked at every 20 ms, so there can be some more lines.
- **Recovery** goes from the new start to the first new line. `cuts.jsonl` in the folder of the run has each cut, and [these](../../docs/metrics.md#interruptions) are the metrics.
- **Whoever has a group of their own goes on** through the cut, as after a real one. Before the checks we end whoever is left.
- **A file that gets shorter** makes the run one that does not count, in every arm of the experiment, also in the ones without cuts.
- **A cut that never comes** is a note in `events.jsonl` and counts in `cuts_missed`, not in `cuts`.
- **What it cost is at least that much.** Who is killed never says its last number. If nobody can tell what was spent before a cut, the run ends there, because nobody could hold the limit.

It is only for `kind = "claude"`, without a `session`, in the modes without a terminal. A session of hours has cuts of its own, by the clock.

### The network around a run

Just before each run with the real provider, and just after it, there are eight TCP handshakes with its address, in no more than two seconds each time and outside of what is measured. No TLS, no HTTP and no credential. `rtt_ms` and `jitter_ms` go into the record, so that a slow evening of the network is not taken for a change of ours. The address is the one of `ANTHROPIC_BASE_URL` in the arm, its settings or the environment, and if not `api.anthropic.com`. They are unknown, with the reason, if nobody answers, behind a proxy, with Bedrock, Vertex or another cloud, and with our own provider.

### An experiment that wants a review

With `review = true` in `[decision]`, `run` ends with the command that begins [the blind review](../cc-prompt#review-without-knowing-whose-it-is) of what is missing. Until somebody has done it, `cc-report` says so and `cc-lab` does not take the comparison.

### A session of many hours

```toml
[workload]
kind = "long"
tasks = ["EP-01", "EP-03", "EP-07"]   # one after another, and then again from the first one
for_s = 28800                          # no piece begins later than this
cuts_s = [7200, 18000]                 # Claude Code is stopped then, whatever it does, and another process goes on
facts = 20                             # said at the beginning, and asked after each cut and at the end
pieces = 6                             # and no more than these, if it is said
```

One process of Claude Code stays, with one conversation, and gets each task as a message. Each piece is a fresh copy in a folder of its own. It is checked in another copy, so nothing hidden stays where the session goes on. With `conversation = "each"` in an arm, each piece begins another conversation in another process, and the difference is what the conversation costs. With `process = "each"`, each piece goes to another process that takes up the same conversation with `--resume`, as a script does that calls `claude -p` for each message, and the difference is what the process costs: `piece_first_request_ms_p50`, `piece_rss_bytes` and `claude_cpu_ms`.

- **It can be stopped at any moment**, with Ctrl-C, with `SIGKILL` or because the money is over, and `--resume` goes on in the same session. The time without the lab does not count. Its files are in a folder outside of the lab, where `--work` says or where the system has what is temporary. For hours, use `--work`: a restart of the computer can empty the other one.
- **A session is only given up if Claude Code says that it is not there.** If a process ends for another reason, the next one takes up the same session. Whoever goes on hears the whole piece again, because nobody knows how much of it was kept. If a conversation was lost all the same, that is in `sessions_lost` and in the `problems` of the run, which then does not count.
- **`pieces.jsonl`** has a line for each piece: its time, what it cost, how many tokens there were in front of the model, the memory of Claude Code once it had delivered, and how often it was cut. The [metrics](../../docs/metrics.md#sessions-of-many-hours) say how the second half differs from the first one, task by task.
- **The facts are asked in a copy of the session** (`--fork-session`), so the session itself never hears the question.

## What it cannot know

- **When somebody has seen it.** With a real terminal we know when it has read what Claude Code wrote, and not when it was on the screen. What Claude Code draws while it leaves is not shown, and by then the work is delivered.
- **Whether a task that comes back is faster because it is remembered.** In a long session that goes against what gets slower. With `conversation = "each"` nothing is remembered.
- **What the members of a team say to each other**, and how long one waits for another. Which requests were of whom is only known if the telemetry of that version names them. Nor when a member has nothing more to do for good: it is there until the end.

- **Every way to allow everything.** `--without-permissions` is asked for `bypassPermissions` and `--dangerously-skip-permissions`. A rule that allows all of `Bash`, a hook that says yes to everything, a profile that a task brings, or your own settings when a command starts `claude` without `--permission-mode`, can give as much, and nobody asks you then.
- **What a real run costs before it runs.** So it wants a limit. Claude Code gets what is left as its own limit, and the last answers can go over it. A run that does not say what it cost counts as much as the dearest one.
- **Whether two runs had the same instructions**, if somebody changed their own configuration meanwhile and the size and the date of its files stayed the same. It never looks inside.
- **Whether your own settings move your configuration.** Each run says in `claude.user_folder` which folder it took for the one of the user: one `made` for it, or one that was `there`, with a fingerprint of its path and never the path. For that we look at `CLAUDE_CONFIG_DIR` and `HOME`, in the shell and in the `env` of the arm. A `CLAUDE_CONFIG_DIR` in the settings of the arm, or one that is not a whole path, leaves it unknown. One in your own `settings.json` is not seen, because we do not open it.
- **When the main agent delivered, if agents of the background went on.** Headless, Claude Code says it only when they have ended. Then `first_delivery_ms` is also among the metrics, as an estimate.
- **Who a check leaves behind outside of its group.** Of the setup and the checks only the group of processes is ended, so a service that they start in another one goes on, unless it listens in the lab of the run.
- **Whoever left between two looks.** We look four times a second at what Claude Code has started. A program that left its group and its parent sooner than that is not ended.
- **How the network was during a run.** We look before and after it, and what answers a handshake is the door of the provider. An address that your own settings bring is not seen, because we do not open them.
- **What a clever cheat did around the hidden files.** They are replaced, and what is next to them is not. What decides how tests run, such as their configuration, should be hidden too.
- **What goes on when somebody ends this program with `SIGKILL`.** On Linux Claude Code goes with it. On a Mac it goes on, and with the real provider that costs money. A real window closes by itself, because its program goes when we do. The next `cc-bench run` in that lab, whatever it runs, first ends whoever is in `data/processes.jsonl` and still there, and whoever listens in the folders that were left. So nobody else works where a session goes on. A setup or a check that ran then goes on until it ends by itself.

## What stays of a run

While a run goes on, its folder in `data/runs/` has what Claude Code was told, what it answered and what it wrote. When there is a record, that goes. `files` in the record keeps the SHA-256 of each file, and `gone` the size of those that went.

| In the folder of a run with Claude Code | What for | Until when |
|---|---|---|
| `run.json` | The record. A failure has the last line of what was written as an error in it, 500 characters at most and without what looks like a secret | `runs_days` of `lab.toml` |
| `events.jsonl`, `before.jsonl`, `facts.jsonl`, `recall.jsonl`, `sim.jsonl`, `sim-report.json`, `measures.jsonl` | What happened and when, with sizes, fingerprints, numbers and names, and no text of a prompt, an argument or a result. A hook of yours that writes a `note` there says what it wants | `raw_days` |
| `experiment.json`, `task.txt` | The experiment as it was then, and the fingerprint of the task | `raw_days` |
| `long.json`, `pieces.jsonl`, `recalls.jsonl`, `facts.json` | Where a long session was, its pieces, and how many facts came back. The facts are made up | `raw_days` |
| `gone.jsonl` | The size and the SHA-256 of what went before there was a record | `raw_days` |
| **`work.patch`, `work-*.patch`** | **The work that was delivered, in clear: it is code.** A [blind review](../cc-prompt) reads it | `raw_days` |
| `*.stream.jsonl`, `*.log.txt`, `*.screen.bin` | The conversation, as it was printed or on the screen | The end of the run |
| `*.stderr.txt`, `setup.txt`, `piece-*.setup.txt`, `check-*.txt`, `piece-*-check-*.txt`, `rule-*.txt` | What Claude Code wrote as an error, and what the setup, the checks and the rules printed | The end of the run |
| `piece-*.patch` | The work of each piece of a long session, that nobody reads later | The end of the run, or of the day if the session is stopped |
| `stdout.txt`, `stderr.txt`, `prepare.txt` of a command, a probe or a load that starts `claude` by itself, or has `simulate` | What it printed, once its cost was read | The end of the run |
| Any other file that is not `.json` or `.jsonl` | | The end of the run |

- **With somebody in `encrypt_to`** of `lab.toml`, what goes at the end of the run is there as `NAME.age`, until `runs_days`. `age -d -i key.txt claude.stream.jsonl.age` opens it. If a file cannot be encrypted, it is deleted and that is said. A key that is wrong is said before anything runs.
- **To look for a problem**, `cc-bench run EXP-0001 --keep-conversation` leaves everything as it is for the runs of that time, and `keep = { conversation = true }` in `lab.toml` for all. Then it stays until `raw_days`, in clear, also if there is somebody in `encrypt_to`.
- **`raw_days` and `runs_days` are not by themselves**: `cc-report prune --yes` deletes what is older.
- **If `cc-bench` is killed**, its files stay until the next `cc-bench run` in that lab, whatever it runs, or until `cc-report prune --yes`. Both also take away the folders outside of the lab that it left, with the copy of the task and the configuration of a simulated run, which are written down in `data/scratch.jsonl`. The folder where a long session goes on stays until that session ends.
- **A command that does not start `claude`** keeps what it prints, as a probe of the network does. We go by its words, so if a script of yours starts it inside and nobody sees that, what it prints stays: call `claude` in the command, or delete it.
- **In your own configuration of Claude Code** there can be transcripts, and `cc-bench` never touches that. Only [`cc-past`](../cc-past) reads them, when you ask it to, and it changes nothing there. A headless run with the real provider asks Claude Code not to write any. It has to if the run goes on with a session (`session`, `send_back`, a long one) or is `interactive`, and then they stay for as long as your `cleanupPeriodDays` says, 30 days if it says nothing.
- **Runs from before this was so** still have their files, and go with `cc-report prune --yes` after `raw_days`.
- Deleting a file does not wipe the disk: snapshots and backups can have it.
