# cc-report

Answers: what a run did, what an experiment says, what got worse, and all of it as a page. It reads what `cc-bench` leaves in `data/runs/` and changes nothing there.

Three things hold in every answer:

- Real, simulated and demo numbers are never in the same table. Each kind gets an answer of its own, and those that are not real say it on top and in the name of every table.
- Next to a time there is always how many runs were accepted, of how many. What failed is listed.
- What nobody knows is said with its reason. It is never a zero, and an estimate begins with `~`.

Every command answers for a terminal, with `--json` as one object for each line, or with `--markdown` for a pull request. In Markdown and in a terminal, names that somebody else wrote are only text: no links, no HTML, no `@name`, no control characters.

| Command | What it does |
|---|---|
| `cc-report import` | Reads what has changed in the folders of the runs. The others do it too. `--rebuild` makes the database again |
| `cc-report run last` | One run: the timeline by agent with the critical path in capitals, what each agent did, the commands, builds and checks that failed with their return code, the phases with their sum, what each program used of processor and memory, every metric, and what is unknown and why. It also takes a run that goes on |
| `cc-report experiment EXP-0001` | Each arm, the verdict with its reasons, task by task, and every run. With `--gate` it ends with 1 if there is nothing to adopt |
| `cc-report compare RUN RUN` | Two runs, metric by metric, and what was not the same where they ran |
| `cc-report compare EXP-0001/A EXP-0002/C` | Two arms, by the thresholds of the first experiment |
| `cc-report scoreboard` | Every arm of every experiment |
| `cc-report regressions --metric tvc_ms` | What got worse when a version changed, and what nobody has measured since. It ends with 1 if something got worse |
| `cc-report factorial EXP-0007` | What each factor does, and what two of them do together that each alone does not |
| `cc-report limits EXP-0001 --faster build=5` | The most that the whole task could gain from each phase of its critical path, by Amdahl's law, and what several faster parts would give together. It takes a run too |
| `cc-report capacity last --otpm 80000` | With how many agents at once a limit of the account has no more to give: `--rpm`, `--itpm`, `--otpm`. A model, with the calls of a run or those that you say |
| `cc-report waiting EXP-0001 --net path.jsonl` | What the wait for the first event is made of, for each model, as an estimate: reading what the cache does not have, one round trip of the network, and the rest, where the queue of the provider is. It ends with 1 if it is valid for no model |
| `cc-report dashboard serve` | The page on `http://127.0.0.1:8787/`, live while runs go on |
| `cc-report dashboard export page.html` | The same page as one file that opens by itself |
| `cc-report demo` | Writes invented runs into the lab, to see what all of this looks like. `demo --remove --yes` takes them out |
| `cc-report metrics` | The latest results for Prometheus |
| `cc-report table runs` | Rows for a spreadsheet, as CSV: `runs`, `metrics`, `measures`, `experiments`, or `events --run last`. With `--json`, everything, one object on each line |
| `cc-report prune` | Says what is older than `keep` in `lab.toml`, of the runs and of [all else in `data/`](../lab-store#what-is-deleted), how large the caches are, and which conversations a `cc-bench` that was killed left there. With `--yes` they go. While somebody runs an experiment, it leaves the conversations alone |
| `cc-report archive --older-than 7` | Says which raw results, logs, profiles and events would be encrypted for `encrypt_to`. With `--yes` it does it. With the name of a run, only that run |

## An experiment

- The arms are compared by [`lab_stats::decide`](../lab-stats), with the thresholds that were written before measuring. `cc-bench` leaves the experiment in the folder of each run. If its file says other thresholds or another metric now, the old ones decide, and the answer says what changed.
- A run made somewhere else, or with other versions than most, is left out and listed with what was different. What the experiment changes on purpose goes in its `varies`.
- If there are several tasks, a table has each one by itself, because the median of all of them is of none. Another one says what each phase was of the time of the accepted runs, in the mean: writing, waiting for the model, tools, and so on.
- With several candidates, each one has to be surer, so that all of them together are as sure as was asked (Bonferroni). Every candidate that the experiment has counts, also those that have not run.
- Tasks to develop with and tasks kept apart have a verdict each. An arm is only to be adopted if both say so.
- [`cc-lab`](../cc-lab) decides in the same way. It also leaves out what ran before the experiment was proposed, which only its register knows, and where this leaves out the runs that differ, it refuses all of them.
- `accepted/hour` counts the time of the runs and not the rests between them. A failure whose time is in no record counts as all the time that it had, so it is an estimate.
- If it is not sure yet, the verdict says about how many blocks would be, from how much these ones differ. More blocks than were written down are another experiment.
- If more than one number of runs went at once, there is a table by that: accepted work for each hour, and what tells that the service or the machine is full. For Claude Code it also has the tokens that all of them wrote together, by the time from when the first one began until the last one ended, and the median and the p95 of a request and of its first event, over all the requests of that level. With fewer than 20 requests there is no p95, and it says how many there are. The requests are in the raw events, so the runs whose events were deleted are not in those, and that is said.
- Where an arm stopped going up is in a table of its own, with the reason and in how many blocks. A verdict only compares the levels that both arms tried in the same block. Whoever can take more would have the worst moments for itself if not, and it says how many runs that leaves out.
- Claude chooses how many agents it launches. When both arms did not launch as many, or did not ask the model as often, the first note of the verdict says "the plans were not the same", with both numbers, and how the arms compare in the runs of the same task that had as many agents, or that there are not enough of those. It decides nothing: whoever decides has to read it. With `--json` it is in `plans` of the verdict.
- If the experiment wants a review (`review = true` in `[decision]`), the notes say if it was done, how often each arm was the better one and its scores by each criterion, or for how many pairs it is missing and the command that begins it. The reviews are the ones that [`cc-prompt review open`](../cc-prompt) keeps in `data/reviews/`. With `--json` they are in `reviews`. They do not change the verdict.
- If the file of the experiment is not in `experiments/` any more, the one of the runs is used. If they do not have it either, there are numbers and no verdict.

- If the experiment has rules, a table says in how many runs each arm broke each one, of those where it applied and somebody could look. It counts every run that counts, also the rejected ones, and the medians only have the accepted ones. The report of a run has its rules one by one.
- How the machine was during each arm is in a table: processors, memory, its pressure and the heat. Of these two it has the worst of all the runs that count, failures too, and in how many it was over normal, because a median hides the one run that was hot.

## The agents of a run

`cc-report run last` has a row for each one: who launched it, whether it is a native agent or a process of its own, how long it lived, how many times it called a tool, how long it worked with tools, waited and wrote, its tokens, and its tokens for each second of writing. The main one goes first, and then the longest lives. A terminal shows 20, `--json` has 100, and the page shows 12 until somebody asks for more. All of them say how many are left.

## Incidents

What [`cc-lab incident add`](../cc-lab#incidents) wrote down is in the answers. `experiment` has a table with the runs of each arm that were in each incident, and says how many there are. `run` says those of one run. A run was in one if it overlaps with it. If its record does not say how long it took, it has a `perhaps` when it could have reached the incident in the time that it had.

They stay in every number. If all of them are of one arm, that comparison is worth little, and a person decides what to do.

## Regressions

The runs of one arm are put in groups with the same versions of Claude Code, the system, the model and the tools (`--by` chooses others), and each group is compared with the one before, task by task. To say that something got worse, the whole interval has to be beyond `--margin` (5%), with five blocks on each side, and with a confidence shared among all the comparisons. A rate of accepted work that surely fell counts too.

`--now claude.version=2.1.360` says what there is now, and what was last measured with something else is listed.

What was measured before a change was measured on other days. If the service was slower that week, this cannot tell: an experiment with both versions at once can.

## The wait for the first event

Nobody outside sees the queue of the provider, and `run` never shows one. `waiting` guesses from many requests instead: it draws a line through the time to the first event of each one, against the tokens that the cache does not have.

- **The slope** is reading the prompt. `read_tps` is the same as a speed, and it can go into `capacity --prefill-tps`.
- **Where the line begins** is all that does not depend on the size: network, queue, and what the provider does with any request.
- **`--net FILE`** takes one round trip from that, as `cc-net probe path SERVER > FILE` measured it. It is the least that the network takes, so what is left is not the queue but the most that the queue can be, in the mean.
- Each model has its own line, with the requests that one source timed. What failed or was tried again is left out and counted.
- **It is not valid**, and then there are no numbers, with fewer than 30 requests, with sizes that are alike, if the slope can be zero, if one request decides it, or if what comes from the cache goes along with what does not. Each reason is said.
- With fewer than five runs the interval is too narrow, and it says so.

What nobody can correct here: if large requests are sent at other hours than small ones, the queue of that hour looks like reading.

## The dashboard

One page without anything from outside: no fonts, no libraries, no requests but to its own server. It has a light and a dark side, works with the keyboard (the arrows go from value to value in each chart), and every chart has its numbers as a table. No meaning is only in a colour, and `Patterns` adds a drawing to each one.

- The server listens on 127.0.0.1, only answers `GET` and `HEAD`, and only to who calls it `127.0.0.1` or `localhost`, so a page of somebody else cannot reach it through a name of its own.
- Its Content-Security-Policy lets only its own script and style run, by their SHA-256. Whatever comes with the data is text.
- It looks for something new each second and says it with server-sent events. If working it out takes long, it rests longer.
- A file has the timelines of the newest 30 runs of each kind (`--timelines`), and says which ones it does not have. It has the names and numbers of your experiments: look at it before you give it to anybody.

## Prometheus

`cc-report metrics --out FILE` writes a file for the textfile collector of `node_exporter`. It is of one dataset, the real one unless you say another, because whoever adds them up would mix them.

| Name | What it is |
|---|---|
| `cc_lab_tasks_total` | Tasks that ended, by `outcome`: what the dashboards of `deploy/` ask for |
| `cc_lab_tasks_cost_usd_total` | What they cost, failures too |
| `cc_lab_tasks_without_cost` | Tasks that do not say what they cost, and are not in the sum |
| `cc_lab_result_runs`, `cc_lab_result_accepted`, `cc_lab_result_left_out` | Of each arm, by `experiment` and `arm` |
| `cc_lab_result_success_ratio`, `cc_lab_result_speedup_ratio` | With `bound`: `estimate`, `low` and `high` |
| `cc_lab_result_median_tvc_seconds` | The median of what decides, by its name, with the same `bound` |
| `cc_lab_result_rmst_seconds`, `cc_lab_result_cost_per_accepted_usd`, `cc_lab_result_tokens_per_accepted` | Of each arm, failures inside |
| `cc_lab_result_answer` | 1 for the `answer`: `adopt`, `reject` or `not_enough` |
| `cc_lab_result_last_run_timestamp_seconds` | When its last run began |

The totals are of the runs that the lab still has, so they go down when `prune` deletes some, and Prometheus takes that for a start from zero. If something else already sends `cc_lab_tasks_total` to the same Prometheus, use only one of them.

## What it cannot know

- What a real run spent on the network or in the terminal. From outside, the network is part of waiting for the model and the terminal is part of Claude Code. Only the demo tells them apart, because somebody made it up.
- Whether a run that goes on is real, until it ends, unless the simulated provider takes part in it.
- Whether what was measured is a good task. That is in the fixtures.
