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
- The hidden files are put over the copy just before the check that wants them. Whatever has the same name is replaced, a link is never followed, and what was not as in the beginning is written down.
- A test that somebody adds next to the hidden ones stays there. So name the tests that decide, or hide the file that lists them.

## Running an experiment

```console
$ cc-bench list                                      # the experiments, the suites and the tasks
$ cc-bench plan EXP-0001 --limit-usd 40              # the order, how long and how much at most, without running anything
$ cc-bench run EXP-0033                              # what costs nothing: programs of this machine, or our provider
$ cc-bench run EXP-0020 --spend --limit-usd 40       # the real provider, which somebody pays
$ cc-bench run EXP-0001 --spend --limit-usd 40 --without-permissions   # and Claude Code may do anything: read below
$ cc-bench run EXP-0033 --resume                     # goes on with what is missing, in the same order
$ cc-bench run B01 --only "zsh -f"                   # a suite, and only one arm; it takes tasks too
```

An experiment is a TOML file in `experiments/` ([its fields](../lab-core/src/experiment.rs)), and a suite is a file in `suites/` with `id`, `title` and `experiments`, a list of ids. In each block every arm runs once with every task, in an order that is drawn from the seed.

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
| `command` | A program, from outside: `wall_ms`, `user_ms`, `system_ms`, `max_rss_bytes`, `page_faults`, and `energy_mj` on a Mac. `start_ms` is what it costs to start a program that does nothing, and `own_ms` is `wall_ms` without that. If it takes longer than a second, also `cpu_ratio`, `gpu_ratio`, `memory_used_bytes` and `swap_used_bytes` of the whole machine meanwhile |
| `probe` | A program that prints [measures](../lab-core/src/measure.rs). The number of a run is the median of the samples. If several measures have the same metric, what tells them apart is in its name: `wall_ms{shell=zsh}`. The machine is looked at as with `command` |
| `load` | More and more copies of a program at once: `runs_per_s`, `failed_ratio`, `cpu_ratio` and the ones of `command`. It ends when two levels in a row do not get 5% more done, when they fail, or when the machine is full, and the next level is written down as stopped, with the reason. It says nothing about the agents of Claude Code |
| `claude` | Claude Code with a task |

A cold run gets caches of its own, that are empty. Nobody empties yours.

### Claude Code

t0 is when it gets the prompt, and t1 is when the last check has passed. Both are in `events.jsonl`, with what the stream, the telemetry and the machine say, and the numbers come from [`lab-trace`](../lab-trace).

- **Set up by flags.** Model and effort are always said. Fast mode is off with its variable and with both settings, also if an arm says something else. Variables that would win over the flags are taken away, and it does not update itself.
- **Two modes.** `headless` is `claude -p`. `interactive` is Claude Code in a terminal of ours, that answers whether the folder can be trusted and leaves when a hook says that the work is delivered. They are different variants.
- **Permissions.** Without `permission_mode`, Claude Code asks and nobody answers, so hardly anything is allowed. An experiment should say it.
- **When its time is over** it gets what Ctrl-C sends, then `SIGTERM`, and at last `SIGKILL`. Then whatever it had started is ended, also outside of its group, before anything is checked.
- **What was seen against what was asked.** Another model, effort, version or speed is in the `problems` of the run, and so is any difference with the first runs that `varies` does not say. Such a run stays in the records and out of the statistics.
- **Work goes back** only if the workload says `send_back`: Claude Code is told which checks failed, with the end of what they wrote. Those checks run in another copy, so that nothing hidden stays where it goes on.
- **Nobody tells it where the lab is.** The hidden checks and the records are there. If its settings have the hook of `cc-profiler`, that writes next to the copy, and we take it from there.
- **If the money ends in the middle of a run**, that run does not count and the experiment ends there. With less and less for each run, only the cheap ones would be left. Whatever ran at once with a run that we stopped runs again with it.
- **A task that changes is another task.** Its fingerprint is in each record, and `--resume` does not go on with another one.
- **Critical checks.** Each record has the checks that its task calls `critical`, and they decide in every experiment, also in one whose `decision.critical_checks` does not name them.
- **What was said before** the task goes in `session = { before = ["a.md"], then = "resume" }`, or `compact`, or `fresh`. With `facts = 20`, so many facts that nobody could guess are planted there, and `facts_right_ratio` says how many came back after the work.

A real run uses the login that you have, as Claude Code finds it by itself. We never read it. A simulated run, and a cold one, have a folder of configuration of their own. In there is no login, so a cold real run needs one in a variable, such as `CLAUDE_CODE_OAUTH_TOKEN`.

## What it cannot know

- **Every way to allow everything.** `--without-permissions` is asked for `bypassPermissions` and `--dangerously-skip-permissions`. A rule that allows all of `Bash`, a hook that says yes to everything, a profile that a task brings, or your own settings when a command starts `claude` without `--permission-mode`, can give as much, and nobody asks you then.
- **What a real run costs before it runs.** So it wants a limit. Claude Code gets what is left as its own limit, and the last answers can go over it. A run that does not say what it cost counts as much as the dearest one.
- **Whether two runs had the same instructions**, if somebody changed their own configuration meanwhile and the size and the date of its files stayed the same. It never looks inside.
- **When the main agent delivered, if agents of the background went on.** Headless, Claude Code says it only when they have ended. Then `first_delivery_ms` is also among the metrics, as an estimate.
- **Who a check leaves behind outside of its group.** Of the setup and the checks only the group of processes is ended, so a service that they start in another one goes on.
- **Whoever left between two looks.** We look four times a second at what Claude Code has started. A program that left its group and its parent sooner than that is not ended.
- **What a clever cheat did around the hidden files.** They are replaced, and what is next to them is not. What decides how tests run, such as their configuration, should be hidden too.
- **If this program itself is ended with `SIGKILL`**, a Mac leaves what it had started running. Linux does not.

The streams that are kept in the folder of a run have the whole conversation. They stay in `data/`, which is never in Git, for as long as `lab.toml` says.
