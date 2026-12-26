# cc-lab

The door of the lab, and the register of what was decided: which experiments there are, what came out, who approved what, and how to go back.

```sh
cc-lab init ~/lab            # a lab ready to work, also with what the models cost. --refer leaves the tasks in the repository
cc-lab doctor                # what is there and what is missing for each line of research. It changes nothing, and ends with 1 if something is missing
cc-lab bench run EXP-0001    # any other word is the program with that name: here, cc-bench
```

A sibling takes the place of `cc-lab` in the same process, so arguments, signals and what it ends with are its own. It is looked for next to `cc-lab` and then in the `PATH`.

## Experiments

```sh
cc-lab experiments                                   # all of them
cc-lab experiments backlog                           # what to do next, by its possible effect on TVC
cc-lab experiments list --state rejected --find mcp  # what did not work, and why
cc-lab experiments new --title "…" --line prompts --impact high --owner ada --tasks EP-01,EP-02
cc-lab experiments new --title "…" --line terminal --impact low --owner ada -- zsh -c true
cc-lab experiments show EXP-0001
cc-lab experiments check                             # ends with 1 if something is wrong
```

## The life of an experiment

```text
proposed → baseline → measured → reproduced → approved → adopted → rolled back
    └───────────┴──────────┴───────────┴──→ rejected
```

| Command | What it needs |
|---|---|
| `cc-lab propose EXP` | An experiment that can run. From here on its thresholds, arms, tasks and files are fixed. Only the title, the owner, the impact, the risks, the way back and the number of blocks can change |
| `cc-lab baseline EXP` | 5 blocks of the baseline that began after the proposal, all in the same conditions |
| `cc-lab measured EXP` | The baseline, and the blind review if the experiment wants one (`review = true` in `[decision]`). It writes down what comes out, good or bad |
| `cc-lab reproduced EXP --by NAME` | Other runs, on another computer or by another person, and their review if it wants one |
| `cc-lab change EXP --target ~/.claude --from new/` | Nothing. It makes the change set: only what is different, with SHA-256 before and after |
| `cc-lab approve EXP --by NAME --target ~/.claude` | Both comparisons say `adopt` with real numbers, there was a run over the reserved tasks and it does not say `reject`, there is a change set, and a person of `approvers` in `lab.toml` writes `approve EXP` at a terminal, and before it `security of EXP`, `network of EXP` or `computer of EXP` if it touches that, and `unchecked of EXP` or `combination of EXP` if [nobody has looked](#what-nobody-has-looked-at) |
| `cc-lab reject EXP --by NAME --why "…"` | The same person, at any moment before it is adopted. It is for good |
| `cc-lab adopt EXP --target ~/.claude` | An approval of exactly this change set, of all that it touches there and of what is in place already, with nothing measured since |
| `cc-lab rollback EXP --why "…"` | That it is adopted, on this computer |

If a step is missing, it says which ones and ends with 1. `--since` and `--host` choose runs, and how many they leave out is written down. With several candidates, `--arm` says which one, and each interval has to be surer.

What runs a program and no task cannot be adopted by itself, because it has no reserved tasks: an experiment of kind `claude` has to confirm it.

What wants a yes of its own, by the names of files and settings that we know ([`touches`](src/touches.rs)):

- **security**: permissions, the sandbox, hooks, plugins, servers of MCP, keys, programs, the tools of an agent, and a line of the instructions that goes and says something like `never`.
- **network**: proxies, certificates and addresses in `env`, servers on other computers, and files such as `hosts`.
- **computer**: what is for more than one project, such as `~/.claude`, and what every shell begins with.

A program can do anything, so a change without any of these is not proven to be harmless. Whoever approves sees all of it.

### What nobody has looked at

Two more things want a yes of their own. They forbid nothing: whoever approves has to know them.

- **unchecked**: no critical check took part, neither in the measurement nor in the reproduction. A task says `critical = true` in a check, or the experiment names it in `critical_checks`. A check that fails stops a change before anybody is asked. If there was none, nobody looked.
- **combination**: another change is in place already, and nobody has shown that this one was measured together with it. It says which, and why. One counts as measured together only if all the runs of the measurement, or all those of the reproduction, began after it was put in place, on this computer, and read the folder where it is as the one of the user. Each run says which folder that was, by a fingerprint: `CLAUDE_CONFIG_DIR` or `HOME` can say another one, in the shell or in the `env` of an arm, and a cold or simulated run has one of its own. The arm has to read all of it too: not without `user` in `setting_sources`, and not with an argument, a variable or a setting with which Claude Code reads less, such as `--bare`, `CLAUDE_CODE_DISABLE_CLAUDE_MDS` or `disableAllHooks`. Of a change that is in no such folder, such as one of a project, no run says whether it read it, so nobody knows. `cc-lab adopt` looks again, because something else can have been put in place since.

What was written down by an older `cc-lab` does not say when its runs began, which folder they read or how many critical checks there were. It is read as before, and then that is not known either.

Each step is a file, `decisions/EXP-0001/0003.json`, that is never written again and has the SHA-256 of the one before. Commit them: they are what others review. When they are read, every step is checked again.

### What this protects from, and what not

It protects from mistakes and from haste: a threshold that somebody moves after seeing the numbers, a comparison of two versions without noticing, a step that is forgotten, a file that is edited by hand in the middle, an agent that approves its own work because nobody stopped it.

It does not protect from somebody who wants to lie:

- Whoever can write in `decisions/` can write the whole chain again. Only the history of Git, on a computer of somebody else, shows it.
- Nobody checks a name. `--by` is what somebody says.
- The runs are files too. Somebody can make them up, and choose which ones to keep before they write them down.
- A program can make a terminal. We ask for one, and refuse if Claude Code says that it started us, and an agent that wants to deceive gets around both. Give it no permission to run `cc-lab approve`.

## Incidents

```sh
cc-lab incident add --from "2026-12-24 10:00" --to "2026-12-24 11:30" "many answers said that it was overloaded"
cc-lab incident add --from 2026-12-24T18:00:00Z --to now --about network "the cable was out"
cc-lab incident list
```

When something was wrong that no arm has to do with: the `service`, the `network` or the `machine`. They are in `incidents.toml` of the lab, which anybody can read and correct:

```toml
[[incident]]
from = "2026-12-24T10:00:00Z"
to = "2026-12-24T11:30:00Z"
about = "service"
what = "many answers said that it was overloaded"
```

`cc-report experiment` and `cc-report run` say which runs were in one. Nothing is left out because of that, neither there nor here: a person decides it, and says so.

## Adopting and going back

```text
experiments/EXP-0001/        in Git, or private/changes/EXP-0001/ with --private
  changes.toml               path, SHA-256 before and after
  after/CLAUDE.md            the new file, whole
```

- It shows what changes and asks. Secrets are hidden and have a number, so one sees that one has changed. A file with something that looks like a secret does not get into the change set without `--private`.
- Every file has to be the one that the change was made for. If not, nothing begins.
- What there was is kept in `private/adopted/`, only for its owner. New files are written next to their place first, and then they change their names one by one. If one fails, all go back.
- If the computer goes off halfway, `rollback` knows what was there. A file called `.cc-lab-…` or an empty folder can be left, and you can delete them.
- `rollback` refuses if somebody has changed the files since. With `--force` it keeps a copy of what they had.
- No link inside of the target is followed. If a file is one, say the folder where it really is.
- Files keep their permissions. They do not keep other attributes, such as access lists or labels of the Finder, because it is a new file with the old name.

## How it goes

```sh
cc-lab status                # the phases 0 to 4, what each one needs and what is missing
cc-lab stale                 # which baselines to repeat. Ends with 1 if there is one
cc-lab record EXP-0001       # everything about one, in Markdown
```

`status` goes by what there is: inventories in `private/` (JSON, by what they say and not by their name), runs, tasks and decisions. For what the profiler costs, it looks for a real run with what `cc-profiler probe overhead` prints, or for an experiment of the line `observability` that names `cc-profiler` in an arm.

`stale` asks `cc-host` for the system, the tools and Claude Code of today, and takes the model and the effort from the experiment. It does not look at the network, the place or the energy mode. It knows nothing about a baseline of another computer, and says so. It cannot know either whether the provider has changed something behind the same name of a model.
