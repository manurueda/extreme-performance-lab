# Risks, and what the lab does about them

A lab that makes things faster can also make them wrong, and a wrong result that comes fast is the worst of all. These are the ways in which that can happen, what stands in between, and what is left.

| Risk | What stands in between | What is left |
|---|---|---|
| **Results that are out of date** | [`cc-cache`](../crates/cc-cache) finds a result by the content of what it depends on: command, inputs, commit, toolchain, configuration and variables. If one changes, there is no result. One of every 50 hits runs again and is compared. [`cc-index`](../crates/cc-index) has one index for each revision. A run says [its environment](../crates/lab-core/src/environment.rs), and two that differ in something that the experiment does not name are not compared | A command that reads something that nobody named: the network, the time, a file outside. Until a comparison finds it out, the old result is given |
| **Races between worktrees** | Each run gets [a copy of its task](../crates/lab-core/src/task.rs), and nobody shares `target/`. What is shared is written whole, under another name, and then renamed. [`cc-resources`](../crates/cc-resources) gives turns | Two programs that are not ours and write to the same place |
| **A disk that is full or worn** | [`cc-disk`](../crates/cc-disk) measures how much a copy really takes. The cache has a limit, `cc-report prune` deletes [what is older](../crates/lab-store#what-is-deleted) than [`lab.toml`](../crates/lab-core/src/lab.rs) says, of the runs and of all else that we write, and the [stack](../deploy/compose.yaml) keeps a week of traces and at most 2 GB of metrics. [`cc-resources`](../crates/cc-resources#turns) lets nobody else begin while a build of ours has a turn and the disk is what programs wait for | Nothing is deleted until somebody says `prune --yes`, and the caches have a `gc` of their own. Clones take no space until somebody changes them, so what is free today is not a promise. How busy the disk of a Mac is, is worked out and not said by the system, and nobody has tried that limit there. Some kernels of Linux do not say it: then nobody waits because of it |
| **A cache that does not fit** | Architecture, system, toolchain, flags and versions are in the key. Between machines, [`cc-remote`](../crates/cc-remote) says what it can move and what has to stay on the Mac | A tool that behaves in another way with the same version |
| **Claude Code changes** | Its version is in every run, and two versions are not in one table unless [that is the question](../crates/lab-core/src/experiment.rs). What it says and we do not know is kept as it came, and is not a mistake. After an update, the baseline runs again: [programme.md](programme.md) | Its telemetry of traces is a beta, and names can change. Then a number becomes unknown, and not zero |
| **Limits of the service** | We wait what the service says, [count the retries](metrics.md#service), and an experiment [stops by itself](../crates/lab-core/src/experiment.rs) after some failures in a row that are not of the work. Nobody avoids a limit | A limit slows both arms, but not always by as much. That is why they take turns |
| **Secrets that get out** | Sizes and [sealed fingerprints](../crates/lab-core/src/private.rs) are kept, not content: [what was said goes when its run ends](../crates/cc-bench/README.md#what-stays-of-a-run), apart from the work that was delivered. No program reads a credential or opens TLS. What is measured is [never in Git](../.gitignore), has [an end](../crates/lab-store#what-is-deleted), and can be [put away encrypted](../crates/lab-store#put-away). The [Collector](../deploy/collector.yaml) only lets through what is on a list, and [a test](../deploy/check.py) plants secrets and looks for them | The logs of `cc-resources digest` and of services, and the results in `cc-cache`, have what the programs printed, as it came: [which ones stay in plain text](../crates/lab-store#what-is-deleted). What Claude Code itself keeps in its own folder is its own business. And in a task with a private repository, its checks print what they print |
| **Worse work because something was compressed** | Whoever makes an output shorter keeps the whole one, and says where. Each arm has its rate of accepted work, and [a limit written before](../crates/lab-core/src/experiment.rs) on how much worse it may be. A critical check that fails blocks a candidate, however fast it is. The last word is of [tasks that nobody looked at](../crates/lab-core/src/task.rs) while they optimised | Tests see what they test. That is why some reviews are blind, and why a person decides |

## Risks of measuring

| Risk | What stands in between |
|---|---|
| Measuring changes what is measured | An experiment compares with the profiler and without it. What it takes is written next to the results |
| Choosing the threshold after seeing the numbers | It is in the file of the experiment, that is in Git from before |
| Looking until it looks good | The number of blocks is written before. More blocks are another experiment |
| Only showing what went well | Failures are in every table, and an experiment that finds nothing stays in the register |
| Learning the tasks by heart | Some of them are reserved for the end, and `cc-bench` leaves them out until somebody says `--reserved` |
| The machine gets hot, or somebody uses it | Arms take turns, in an order that is drawn. Heat, power and load are in the record |
| A run that somebody killed goes on beside the next one | The next `cc-bench run` first [ends what it left](../crates/cc-bench/README.md#what-it-cannot-know) |
| Adding up improvements | The combination is measured. Nobody adds percentages |

## Risks of the lab itself

It starts programs with the permissions of whoever starts it. A task, an experiment and a scenario are commands, so read those of somebody else before running them, as you would read a script. Most experiments with tasks let Claude Code do anything without asking, and the copy of a task does not hold it: with the real provider they only run with `--without-permissions`, and their place is a container, a virtual machine or a user of its own. Nothing listens outside of this computer, but the ports of the [stack](../deploy) have no password: on a computer with several users, any of them can look.

What is not in this list and should be is [a problem that we want to hear about](../CONTRIBUTING.md), and if it is about security, [in private](../SECURITY.md).
