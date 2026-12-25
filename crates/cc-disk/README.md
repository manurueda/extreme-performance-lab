# cc-disk

Measures disks, clones and worktrees, says how much room trees really take when they share blocks, and makes worktrees of Git that are ready to work.

## Measuring

```sh
cc-disk probe io ~/work --name internal                      # reading, writing, and being sure that it is written
cc-disk probe io /Volumes/Other --size 1g --blocks 4k,1m --depths 1,16
cc-disk probe clone ~/work/project                           # clone, copy, worktree, and worktree with some folders
cc-disk probe worktree ~/work/project --at-once 1,2,4,8      # each step, one alone and several at once
cc-disk probe search ~/work --files 5000                     # what Spotlight does with many new files
```

Each one prints a [`Measure`](../lab-core/src/measure.rs) for each way of doing it, as a line of JSON on standard output, and the same in a few words on standard error. What is compared takes turns in an order that is drawn again in each round (`--seed` draws the same ones).

What a probe writes is in a folder called `.cc-disk-…` that goes when it ends, and also after Ctrl-C. Only a program that is killed at once leaves it, and the next one says so. No probe begins if it would leave less than 512 MiB or 2% of the volume free.

| Probe | Its numbers |
|---|---|
| `disk.io` | `latency_ms` (up to 1000 drawn from all) and `latency_ms_p50`, `latency_ms_p95`, `latency_ms_p99`, `latency_ms_p999` (of all, each only if there are samples beyond it), `operations_per_s` and `bytes_per_s` for each round, `operations`. By `does`, `order`, `sync`, `block`, `depth` and `cache` |
| `disk.clone` | `wall_ms`, `status_ms` (the first `git status`), `remove_ms`, `files`, `du_bytes`, and `new_bytes`: what it takes that was not there. By `way` |
| `disk.worktree` | `create_ms`, `checkout_ms`, `status_ms`, `remove_ms` of each worktree, and `whole_ms` for all of them. By `at_once` |
| `disk.search` | `create_ms`, and the time of the processor of the indexers before (`indexer_before_ms`), while (`indexer_during_ms`) and after (`indexer_after_ms`) making the files, `settle_ms` until they rest, and on a Mac `indexed_files` |

`probe clone` and `probe worktree` change nothing of your repository. Adding a worktree writes into the repository, so they work on one of their own that takes its objects from yours, without your hooks.

### What to know about the numbers

- **The cache.** On Linux the file is opened with `O_DIRECT` (`cache=direct`). On a Mac the system is asked not to keep anything (`cache=nocache`) and does not say whether it had it already. Where a volume allows neither, `cache=used`, and then it is also the speed of the memory.
- **Being sure.** On a Mac `fsync` gives the data to the disk, and the disk may still lose it if the power goes. `sync=full_fsync` waits for the disk itself. It is the one to put next to `fsync` on Linux.
- **Depth** is how many threads do the same at once, each with one block at a time.
- **Indexers** do not say what they work on, so the files of others are counted too. The first look, before making anything, is there to compare. Nothing of Spotlight is changed.

## Room

```sh
cc-disk space ~/work/project ~/work/project-2 ~/work/project-3
```

`du` adds up the blocks of each file, so what two clones share is counted twice. This asks the system where on the disk each file is (`F_LOG2PHYS_EXT`, `FIEMAP`) and counts every place once. For each tree it says what it takes, how much of it none of the others here has, and on a Mac how much would be free for sure if it went: the rest may be in a snapshot. Files that the system keeps compressed or inside of its own tables have no place of their own, and are counted as `du` does. What clones cost in the tables of the volume is not in it.

## Worktrees

```sh
cc-disk worktree add ~/work/project ~/work/fix --branch fix --warm target
cc-disk worktree add ~/work/project ~/work/docs --sparse docs --sparse site
cc-disk worktree list ~/work/project
cc-disk worktree remove ~/work/fix
```

**A clone isolates files, and not Git.** Each worktree has its files and its index. The objects, branches, configuration, hooks and stashes are the same for all of them. `add` says it each time.

**Several at once.** `git worktree` looks at all the worktrees before it does anything, and gives up with `failed to read .git/worktrees/…/commondir` if somebody is making one at that moment. We saw it on GitHub, with eight at once. Here it is asked again for up to two seconds, and in a probe that time counts. Whoever calls Git without us still gets the error.

`--warm FOLDER` brings a folder that Git ignores, such as `target` or `node_modules`, by sharing its blocks. Whoever writes into one of the two changes only that one, so two builds never write into the same folder. It is brought only if all of this holds, and if not, the worktree is there without it and `add` says why:

- Git ignores it and has none of its files, and it is a folder and not a link.
- The lock files, manifests, toolchain files and `.cargo/config.toml` of the whole repository are the same in both, and so is the configuration in the folders above. At least one is a lock file, or `--same FILE` names what decides.
- `rustc`, `node`, `go` or `swift`, whichever takes part, says the same version in both places, and the one that Cargo wrote down in `target` is that one.
- None of its links points into the other worktree, and it is not an environment of Python, which has its own path inside.
- Nobody wrote into it while it was cloned.
- The volume can share blocks. If it cannot, `--or-copy` copies it byte by byte.

It does not know about variables that were set when the folder was made. Cargo looks at those and at the paths by itself, and builds again what is not good any more.

`remove` refuses, and ends with 1, if there are files that are not committed (also new ones), commits that are on no branch, a merge or a rebase halfway, files that Git was told not to look at, or a lock. There is no way to force it: that is what Git is for. Files that Git ignores go with the worktree, and are named.

### For Claude Code

An agent with `isolation: worktree`, and `claude --worktree NAME`, get a worktree without anything that Git ignores, so their first build begins from nothing. With these hooks Claude Code asks us for it:

```json
{
  "hooks": {
    "WorktreeCreate": [{ "hooks": [{ "type": "command", "command": "cc-disk", "args": ["worktree", "hook", "--warm", "target"] }] }],
    "WorktreeRemove": [{ "hooks": [{ "type": "command", "command": "cc-disk", "args": ["worktree", "hook"] }] }]
  }
}
```

It takes `--warm`, `--same`, `--or-copy` and `--sparse` as `add` does. With `--sparse docs`, each of these worktrees has only `docs` and the files that are in no folder, so it is for a repository where all agents work in the same part: whoever needs another folder says `git sparse-checkout add FOLDER` there. If a folder cannot be brought, the worktree is there without it and the reason is on standard error. If there can be no worktree, it ends with 2 and Claude Code says so.

- **Where.** In `project.worktrees/`, next to `project`, or `--in FOLDER`, from the root of the repository. Claude Code puts its own into `.claude/worktrees/`. There the configuration of the project counts twice, as its own and as that of a folder above, and then nothing is brought.
- **From what.** From the commit where Claude Code works. By itself it begins at the main branch of the remote, if there is one.
- **When it goes.** As with `remove`: not if there is work inside. Its branch, `worktree-NAME`, goes only if its commits are also somewhere else.

If `CC_LAB_EVENTS` is there, as in a run of `cc-bench`, it writes down each time that it was used, how long it took, and why something was not brought. [EXP-0055](../../experiments/EXP-0055.toml) is about what this is worth.

## As a library

`cc_disk::tree::copy`, `cc_disk::space::report`, `cc_disk::worktree::{add, list, remove}`, `cc_disk::hook::answer` and `cc_disk::scratch::Scratch`. Whoever uses it and wants Ctrl-C to clean up calls `cc_disk::stop::listen` first.

It ends with 0 if it did what it was asked, 1 if a worktree stays or nothing could be measured, 2 if it could not, and 130 after Ctrl-C.
