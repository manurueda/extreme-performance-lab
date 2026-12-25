# December 2026, the real model, on a Linux machine of GitHub

On 25 December 2026 the real Claude Code did [tasks of ours](../../docs/tasks.md) with the real model. It is the first time that this lab asks a real provider. It was Claude Code 2.1.358 with `claude-opus-5-6` and effort `medium`, fast mode off, everything allowed, and nobody's configuration. One run went after another, on a virtual machine with four processors that others share.

| Experiment | What | What came out |
|---|---|---|
| [EXP-0063](../../experiments/EXP-0063.toml) | [One line at the end in place of a summary](#one-line-in-place-of-a-summary), in two short tasks, ten times each | They take 15 % less (9 to 19 %). Every run was accepted, and that it does not fail more often is not shown yet |
| [EXP-0001](../../experiments/EXP-0001.toml) | [Where the time goes](#where-the-time-goes), in five tasks, three times each | Four fifths of it are the model writing. Every run was accepted |
| [EXP-0064](../../experiments/EXP-0064.toml) | [Asking for agents](#asking-for-agents), in the large task, five times each | It takes 39 % less (33 to 55 %), and costs 1.7 times as much, which is more than what we let a change cost. Every run was accepted |

## One line in place of a summary

When its work is done, Claude tells what it did, and nothing else goes on meanwhile. EXP-0063 puts this into the `CLAUDE.md` of the task, and changes nothing else:

> When the work is done, end with one line: that it is done, and what is not or is in doubt, if there is something. What you did can be read in the work itself.

| | A summary, as always | One line | How much less, at 95 % |
|---|---:|---:|---:|
| `EP-03`, ten bugs, median | 1m 17s | 1m 05s | |
| `EP-05`, a decision, median | 1m 10s | 1m 00s | |
| **Time of both** | | | **15 %, from 9 to 19 %** |
| What an accepted task costs | 0.333 USD | 0.303 USD | 9 %, from 6 to 12 % |
| Accepted | 20 of 20 | 20 of 20 | |

- **It was faster all of the ten times, in both tasks**, and by more than the 5 % that we had asked for before measuring.
- **Only half of that is the last answer**, that goes from 7.2 to 1.7 s. The other 5 s are before it: Claude also writes some 600 tokens less until then. Of those, some 250 are of reasoning. What the others were nobody can tell, because what Claude says is not kept.
- **What it delivers is alike**: the same files, as many tests (10.7 and 10.9 in `EP-03`, in the mean), and as many lines, give or take what two runs of the same arm differ.
- **That it is as good is not shown.** All were accepted, but to show that it does not fail 5 % more often takes 73 runs of each arm, and there are 20. So `cc-report` still answers "not enough to tell", and that is right: nobody should adopt it for this alone. The reserved task has not run either.
- **It is for short tasks.** The last answer takes the same whatever the task is, so in `EP-10` it is 1 % of the time. Nobody has compared long ones.
- **What you lose is the summary.** Whoever reads only the last answer knows less of what was done.

It took 40 runs, 45 minutes and 12.72 USD.

## Where the time goes

This is the arm `standard` of EXP-0001. **There is one arm, so nothing of it says what makes Claude Code faster.** It says how long five tasks take, where the time goes, how much two runs of the same thing differ, and so what it costs to see a difference.

- **All fifteen were accepted.** With so few, that only says that at least 80 % would be.
- **The model writes for most of the time**: 78 to 95 % of a task. Only `EP-07` is different, with 42 to 75 %. There, commands take 16 to 53 %: Claude compares its fast program with slow ones, and waits for them.
- **Apart from the commands of `EP-07`, how long a task takes is how much the model writes.** In all of them it wrote 126 to 149 tokens a second. What changes is how many: 8,373 in `EP-05` and 81,572 in `EP-10`, in the median. Of what it writes, 24 to 49 % is reasoning.
- **One or two answers have most of the work.** Claude reads what there is, writes, tries it and ends. In the two short tasks the longest answer alone is 47 to 81 % of the time. In `EP-10` there was one of 57,548 tokens, that took 7m 05s.
- **It never launched an agent**, neither here nor in the trials, and it could: the tool was there. Not even for the forty formats of `EP-10`, that need nothing from each other. So for minutes one writes, and nothing else goes on. [If the instructions ask for agents](#asking-for-agents), it launches them. What happens when they only say that parts can go at the same time is for [EXP-0002](../../experiments/EXP-0002.toml).
- **The last answer takes 6.5 to 9.5 s, whatever the task is.** It tells what was done, when all of it is done: some 800 tokens, and 9 to 11 % of the two short tasks. [If it is one line](#one-line-in-place-of-a-summary), they take less.
- **All the rest is little in tasks like these.** Apart from `EP-07`, commands take 0.3 to 11.1 % of the time and our checks 1 to 5 %. Claude Code itself works 0.5 to 3.3 s in a whole run. What takes long in those commands is compiling and testing, so a quicker shell, terminal or search would hardly be seen. These are small programs, that compile in a second or two. In a large repository it can be otherwise, and nobody has measured it.
- **The first word of an answer comes after 1.1 s** in the median, and all the waiting is 1 to 14 % of a task. In eight of the fifteen runs the last answer came all at once, when it was finished, so that these tables count its writing as waiting. Which part of it is a queue, nobody can tell from here: `cc-report waiting` tries, and says itself that its answer is not valid with these requests, because how much there is to read explains 4 % of the differences.
- **None of the 83 requests failed or was refused.** How much of a limit of the account they used is unknown: Claude Code does not show what the provider says about it.

### The five tasks

| task | accepted | median | min | max | cost/accepted | tokens written, median |
|---|---:|---|---:|---:|---:|---:|
| EP-01 | 3 of 3 | 2m 42s | 2m 33s | 3m 09s | \$0.6822 | 19,747 |
| EP-03 | 3 of 3 | 1m 20s | 1m 14s | 1m 23s | \$0.3750 | 8,729 |
| EP-05 | 3 of 3 | 1m 10s | 1m 07s | 1m 10s | \$0.2898 | 8,373 |
| EP-07 | 3 of 3 | 5m 50s | 3m 59s | 7m 29s | \$0.6838 | 22,572 |
| EP-10 | 3 of 3 | 10m 50s | 10m 34s | 13m 11s | \$2.46 | 81,572 |

Three blocks are too few for an interval, so there is none. Where that time went, in the mean of the runs:

| task | generation | waiting | tools | build | validation | the rest |
|---|---:|---:|---:|---:|---:|---:|
| EP-01 | 90.9% | 3.6% | 3.3% | 0% | 1.7% | 0.4% |
| EP-03 | 79% | 9.5% | 6.4% | 0.1% | 3.8% | 1.3% |
| EP-05 | 87% | 7% | 0.4% | 0% | 4.6% | 1% |
| EP-07 | 53.9% | 3.2% | 39.4% | 0% | 3.2% | 0.2% |
| EP-10 | 89.4% | 2.5% | 4.7% | 0% | 3.3% | 0.1% |

## Asking for agents

Alone, Claude writes the forty formats of `EP-10` one after another, and they need nothing from each other. [EXP-0064](../../experiments/EXP-0064.toml) puts this into the `CLAUDE.md` of the task, and changes nothing else. It says no number:

> When the work has parts that need nothing from each other, and all of them together are a lot to write, do not write them one after another: launch agents that write them at the same time. Launch them soon, because nobody writes while you prepare: read only what you need to divide the work, and put the parts that would share code in the same group. Launch all of them in one message, with a few lines for each: its goal, which files are its own, what to read, and how to know that it is done. Each one reads the details by itself, and does what was asked and no more. An agent that was given a group writes all of it itself, and launches nobody. When all of them have finished, check the whole once and mend what fails.

| `EP-10` | Nobody asks | Asked for agents | The difference, at 95 % |
|---|---:|---:|---:|
| **Time, median** | 11m 36s | 7m 06s | **39 % less, from 33 to 55 %** |
| Time, the least and the most | 11m 15s and 13m 45s | 5m 48s and 7m 45s | |
| What an accepted task costs | 2.50 USD | 4.25 USD | 1.70 times as much, from 1.59 to 1.85 |
| Tokens written, median | 81,413 | 131,297 | |
| Tests in the work, median | 43 | 169 | |
| Lines in the work, median | 3,619 | 6,036 | |
| Agents, in each run | none | 7, 7, 7, 5 and 4 | |
| Accepted | 5 of 5 | 5 of 5 | |

- **It was faster all of the five times**, and by more than the 20 % that we had asked for before measuring. The slowest run with agents took 3m 30s less than the fastest without them.
- **By our own rule the answer is still no.** An experiment that says nothing else lets a change cost 10 % more, and this one costs 70 % more, so `cc-report` answers "reject". We do not change the rule after seeing what came out. What it says is that this is not to be put in place for everything. Whoever is waiting for a task like this one can ask for it and pay for it: each minute less costs some 40 cents.
- **Half of what it costs more is what they write more**: four or five tests for each format, where the task asks for one. The other half is that each agent reads for itself what the others read too.
- **The writing is divided, and the beginning and the end are not.** The first agent began after 36 to 52 s, and the last one after 50 to 69 s. The one that took longest had finished after 4m 01s to 5m 56s. Then the main one compiled, tested and mended the whole in 43 to 199 s, and our checks took 25 to 31 s more. So it is not the 4 minutes that come out if all of that takes nothing.
- **Everybody waits for the longest part.** In the run with four agents one wrote 37,901 tokens and the others some 25,000, and the main one had nothing to do for more than a minute and a half.
- **In two of the five, something seems to have got stuck.** Commands took 60, 61 and 120 s, almost exactly, as if a limit had ended them. In the other eight runs none took more than 36 s. What they were nobody can tell, because what Claude runs is not kept. Without that, those two would have taken some one or two minutes less.
- **That it is as good is not shown.** All were accepted, but that takes 73 runs of each arm, and there are 5. And there is more to read for whoever reviews it.
- **It is one task**, and we chose it because its parts need nothing from each other. In a task of one minute there is nothing to gain, because the first agent begins when it would be done. Where the parts need each other nobody has measured it, and the reserved task has not run.

It took 10 runs, an hour and a half and 33.73 USD.

### One look before

Before paying for that we looked at one run of the same arm with another paragraph. It is in none of the numbers above. This is what it had:

> When the work has parts that need nothing from each other, and all of them together are a lot to write, do not write them one after another: launch agents that write them at the same time. First read what the parts have in common, and decide how to group them. Launch all the agents in one message. Tell each one its goal, what it needs of what you have read, which files are its own, and how to know that it is done. An agent that was given a group writes all of it itself, and launches nobody. When all of them have finished, check the whole and mend what fails.

It launched five agents, and took 7m 24s and 5.04 USD. They began late: the main one read all the pages and wrote what several formats share, and then what each agent had to know, one after another. So the first one began after 2m 03s, and the last one after 2m 41s. They wrote three or four tests for each format, where the task asks for one. That is why the paragraph says now to launch them soon, with a few lines for each one, and to do no more than what was asked. They do begin soon now. They still write too many tests.

## What a comparison would cost

Two runs of the same thing are not equal, and the more they differ, the more it takes to see what a change does. From how much they differ (one standard deviation) and what each one cost, this is what it would take to see a difference of so much between two arms, four times of five if it is there, with an interval of 95 %. It is arithmetic, and no measurement.

| What runs | Two runs differ by | A block of two arms | To see 5 % | To see 10 % | To see 20 % |
|---|---:|---:|---:|---:|---:|
| `EP-05` | 2.3 % | 0.58 USD | 6 blocks, 3 USD | 5 blocks, 3 USD | 5 blocks, 3 USD |
| `EP-03` | 6.0 % | 0.72 USD | 27 blocks, 19 USD | 9 blocks, 6 USD | 5 blocks, 4 USD |
| `EP-03` and `EP-05` | 4.6 % | 1.30 USD | 9 blocks, 12 USD | 5 blocks, 6 USD | 5 blocks, 6 USD |
| `EP-01` | 10.9 % | 1.34 USD | 81 blocks, 109 USD | 23 blocks, 31 USD | 8 blocks, 11 USD |
| `EP-10` | 12.1 % | 4.75 USD | 99 blocks, 471 USD | 28 blocks, 133 USD | 9 blocks, 43 USD |
| `EP-07` | 31.9 % | 1.37 USD | 673 blocks, 924 USD | 178 blocks, 244 USD | 50 blocks, 69 USD |

- Three runs say little about how much a task differs, so this only tells 10 USD from 500. In the ten runs of the first trial `EP-05` differed by 4.6 %, and here by 2.3 %. If the first is right, to see 5 % takes 17 blocks.
- An interval needs five blocks, so nothing is less than that.
- We tried it afterwards: the ten blocks of EXP-0063, with `EP-03` and `EP-05`, cost 12.72 USD, and their interval is some 5 % to each side. The five of EXP-0064, with `EP-10`, cost 33.73 USD, and not the 24 that come out of this table, because agents cost more. Their interval goes from 33 to 55 %, so with five blocks of that task only something large is seen.
- `EP-07` is no good to see small changes. It took from 3m 59s to 7m 29s, because its commands took from 38 to 220 s, as Claude chose to compare with more or with less.
- That is only for the time. **To adopt something it also has to be seen that it does not fail more often**, and for the 5 % that we ask for that takes 73 runs of each arm, if none ever fails.

## What went wrong, and what we changed

Before this there were two trials. They cost 2.82 and 4.88 USD, and they are in [`trials/`](trials) with what the tasks said then. Nothing of them is in the numbers above, apart from where it says so.

| Trial | What | Accepted |
|---|---|---|
| [The first one](https://github.com/manurueda/extreme-performance-lab/actions/runs/51773309960) | `EP-05`, ten times | 10 of 10, in 1m 07s [1m 06s to 1m 11s]. They differ by 4.6 % |
| [The second one](https://github.com/manurueda/extreme-performance-lab/actions/runs/51776047880) | The five tasks once, and `EP-03` again. We stopped it there | 5 of 6. `EP-10` was rejected |

- **The checks of eight of our ten tasks looked at things that the task did not say.** In the second trial 37 of the 40 formats of `EP-10` were right, and the pages of the other three did not say what their checks wanted. So four agents that had not written them went through every check of the ten tasks, and eight have other words now. [Whoever writes a task has that step too](../../docs/tasks.md).
- **A report of several tasks had one median for all of them**, which is of none. Now it has a table with each task, and one with where its time went. The two above are those.
- **A median of two runs had an interval**, and we called it one of 95 %, when it is right half of the times. Now there is none with fewer than five blocks.
- **What was kept of the work of a run had up to 9 MB that our checks had compiled.** Now it has only the work.
- **If somebody stopped a paid measurement, nobody wrote down what the last run had cost.** The one of the second trial is not in its records: it was less than 0.20 USD. Now it is.

## What is in here

- `EXP-0001.jsonl`, `EXP-0063.jsonl` and `EXP-0064.jsonl` have each run in a line. The `.md` of each one is what `cc-report` answers about it, the first with tables that we made after seeing its runs. `limits.md` says how much faster the five tasks would be if one part of them were.
- `trials/` has the records of the two trials, and `51835734054.jsonl`, the one look before EXP-0064.
- They ran on GitHub: [EXP-0001](https://github.com/manurueda/extreme-performance-lab/actions/runs/51783212928) at `2f4aa75` and [EXP-0063](https://github.com/manurueda/extreme-performance-lab/actions/runs/51794105221) at `98f0a81`, on an Intel Xeon 6973P-C, and [EXP-0064](https://github.com/manurueda/extreme-performance-lab/actions/runs/51840082200) at `d90a895`, on an AMD EPYC 7763. All had 16 GB, Ubuntu 26.04.1 with Linux 7.0, Rust 1.100.1 and Git 2.56.1. What a run cost is what Claude Code says that it cost. The name of the machine is a fingerprint. What Claude wrote and what was said is not in here: only numbers, labels and versions.

To do it again, start [`real-model.yml`](../../.github/workflows/real-model.yml) by hand, with a login of yours and a limit in dollars. The three blocks of EXP-0001 took 68 minutes and 13.48 USD.
