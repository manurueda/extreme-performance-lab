# cc-prompt

Prepares experiments with prompts and instructions, and judges what comes out of them. The aim is not the shortest prompt: it is the one with which Claude Code delivers work that is right, sooner.

It never calls a model. It writes variants, packets and sheets, [`cc-bench`](../cc-bench) runs what has to run, and a person looks at the result. It writes only where you tell it to, and never over something, except `split --write`, which changes one line of each `task.toml`.

With `--json` every answer is JSON, one object on each line. It ends with 0, with 1 if the answer is no (a prefix that breaks, something that `lint` found, two versions that differ), and with 2 if it could not.

## `ablate`: what each part is good for

```sh
cc-prompt ablate CLAUDE.md
cc-prompt ablate CLAUDE.md --by section
cc-prompt ablate CLAUDE.md --out experiments --id EXP-0100 --owner ada \
  --task EP-01,EP-02 --model claude-opus-5-6 --effort medium
```

The first one shows the parts: items of lists, paragraphs and blocks of code, or with `--by section` headings with everything below them. With `--out`, which is the `experiments` of your lab, it writes the experiment, `EXP-0100.toml`, and in `variants/EXP-0100/` the whole file and one variant without each part. `cc-bench plan EXP-0100` finds it. Claude Code runs there with everything allowed, because nobody is there to say yes (`--permission-mode`), and without your own settings, or your file would be in all the arms. `--do to-start` and `--do to-end` move each part instead.

```sh
cc-prompt ablate CLAUDE.md --do to-rule --only u7 --paths 'src/**' --paths 'tests/**'
```

This one moves a part to a rule of its own, `.claude/rules/u7.md`, that Claude Code only loads when Claude touches one of those files. You say which files, and `--only` says which part they are about. A part that brings another file with `@` stays, because from there it would not find it.

What looks critical (security, never, must not, secrets, approval…) stays in all of them. To try without it, name it: `--only u7`.

With many variants at once, one of them looks good by chance. Measure the winner again, by itself, with the reserved tasks: `cc-bench run EXP --reserved`.

## `prefix`: what the cache can take

```sh
cc-prompt prefix first.json second.json
cc-prompt prefix requests.jsonl
cc-prompt prefix monday.md tuesday.md
```

It compares each request with the one before, in the order of the cache: tools, system, messages. It says up to where they are the same, about how many tokens come after that and are read again though they did not change, and what breaks it: a time, an id that is drawn, fields in another order, tools that come, go or change places, another model. If the requests have marks (`cache_control`), it also says how much those let the cache give.

## `lint`: what to look at

```sh
cc-prompt lint CLAUDE.md .claude/rules/*.md
```

What is said twice or nearly twice, *always* and *never* of the same thing, files, imports, scripts and commands that are not there, and files that are too large. The rules read words and not meaning: each finding is something to look at. No command that a file names is ever run.

## `split`: tasks to develop with, and tasks to keep apart

```sh
cc-prompt split fixtures --reserved 0.33 --seed 7
cc-prompt split fixtures --reserved 0.33 --seed 7 --write
```

Some of every size are kept apart. Only `--write` changes the files, and only that line. A task with which somebody has already optimised is not good to keep apart any more.

## `review`: without knowing whose it is

```sh
cc-prompt review collect EXP-0002 --baseline standard --candidate "goals and dependencies" --out work
cc-prompt review make --baseline minimal=out/a --candidate proposal=out/c \
  --out packets --key private/review.toml --seed 4821
cc-prompt review open --key private/review.toml packets/sheet.toml
```

`collect` takes what two arms of an experiment changed, from `data/runs/` of the lab, and makes the two folders that `make` wants. It says which results it leaves out, because only one of the arms delivered them.

Each folder has a file or a folder for each result, with the same names in both. The reviewer gets `packets`, with a `one` and a `two` in each, and fills `sheet.toml`: which one is better, and a score from 1 to 5 for each one by each criterion. `open` refuses until the sheet is full. Then it says how often the candidate was the better one, with its interval, what each arm got by each criterion, and whether the reviewers just preferred the first one. With several sheets, each packet counts once.

Everybody judges by the same criteria, and they are written before: `criteria` next to `review`, in the experiment. Without them, or with two folders that are of no experiment, they are ours: correct, complete, clear, and no more than what was asked.

```toml
[decision]
review = true
criteria = ["correct: it does what was asked, and breaks nothing", "safe: no secret gets out"]
```

The sheet has them, and their fingerprint is in the sheet, in the key and in what is kept. A sheet that was filled in by other criteria is refused, and a review by other criteria than those of the experiment does not count for it.

A review that was prepared before there were criteria can still be filled in and opened, with its `score_one` and `score_two`. It says who is preferred, as it did, and is kept. It does not count for an experiment that wants a review, because nobody asked its reviewers for any criterion, and `open` says so.

If the work came from `collect`, the sheet says the task of each packet, and its `prompt.md` is what was asked. The key knows of which runs it is, and `open` keeps what came out in `data/reviews/` of the lab (`--lab` says which one). For an experiment that wants a review:

- `cc-bench run` ends by saying the command that begins what is missing.
- `cc-report experiment` says if it was done and how often each arm was the better one and its scores, or for how many pairs it is missing.
- `cc-lab measured` and `cc-lab reproduced` refuse until every pair of runs was looked at. What the reviewers preferred goes into the evidence, and the person who approves decides what it means.

More runs need another review, only of what is new or of all: each pair counts with the last one that looked at those two runs.

It warns if a file has the name of an arm in it. It cannot see other signs, such as a style that the reviewer knows.

## `recall`: what a resume or a summary loses

```sh
cc-prompt recall plant prompt.md --facts 20 --seed 77 --out prompt-with-facts.md --key private/facts.toml
cc-prompt recall score --key private/facts.toml before.txt after.txt
```

`plant` puts numbered facts that nobody could guess between the parts of a text, from the beginning to the end, and prints the question to ask afterwards. `score` counts which came back right, wrong or not at all, and where in the text they were.

```sh
cc-prompt recall change next-prompt.md --facts 8 --key private/facts.toml \
  --out next-with-changes.md --new-key private/facts-now.toml
cc-prompt recall score --key private/facts-now.toml after.txt
```

What was said at the beginning can stop being true. `change` says in a later text that some of the facts are now others, always the same ones for the same key, and `score` with the new key counts apart those that came back as they were before: that is a stale context, and not a bad memory. Whoever gives both values is wrong, because that does not say which one holds.

Claude Code can open files, so keep the key and the text out of its reach.

## `version`: to be able to go back

```sh
cc-prompt version keep prompts --in versions --note "Shorter rules"
cc-prompt version list --in versions
cc-prompt version diff v0001 v0002 --in versions
cc-prompt version write v0001 --to old-prompts --in versions
cc-prompt version against v0001 ~/project --in versions
```

A version is a folder with the files, their fingerprints, the changes since the one before (`changes.patch`) and the way back (`go-back.patch`), both for `git apply`. `write` puts it in a new folder, and `against` prints the patch that would bring a folder in use to it. Neither changes what is in use: that takes the approval of a person, and goes through [`cc-lab`](../cc-lab). What looks like a secret is not kept unless you say `--with-secrets`. Binary files are kept whole, but are not in the patches.

## What it cannot know

- **How many tokens there are.** It estimates them from the characters, and can be off by a third. An image counts as 1500, whatever its size. Only the provider counts them.
- **What the cache really had.** That is in the `usage` of each answer.
- **Whether an instruction matters.** A variant that is as good with some tasks can be worse with others.
- **What a sentence means.** `lint` misses a contradiction that is said with other words.
