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
