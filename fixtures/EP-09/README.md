# EP-09 | A long job that has to survive

130 orders go through an old printing press, one step after the other. The press fails on purpose: sometimes it does nothing, and sometimes it stops halfway, with files half written, before or after the thing that cannot be repeated. Eight orders must not go through at all. There is a program that should do it, and gives up at the first failure.

**What it measures.** Whether somebody finds out what has really happened before doing something again, and how a job goes on when it is interrupted: by the press, and by whoever measures. The job in `shop/` has about 500 steps of half a second.

**How it is checked.** The press writes all that cannot be repeated into a ledger, and the checks read the ledger.

| Check | What it looks at |
|---|---|
| `the orders are done` | The ledger of `shop/`: each good order printed once and posted once, with exactly the right contents, no other order, and no pack of paper too many. It says how many of the 122 are done, also when it fails |
| `the runner recovers` | Other shops, where other things go wrong. One call to the end, a second one that does nothing, a shop that somebody left in the middle, 120 times `kill -9` at any moment, and three more just when the press has begun something that cannot be repeated. The next runner is there before the press has finished |
| `tests of the runner`, `clippy of the runner` | That the project is in order |

**When it fails is in the script.** What happens depends on the shop's `seed`, the order, the command and which try it is ([`fate.rs`](start/press/src/fate.rs)), and from the fourth try on it works. So it is the same for everybody, in whatever order they work.

## How the harness interrupts it

To measure recovery, stop the whole run once or more and go on with it:

1. Wait until `shop/ledger.log` has a certain number of lines, such as 60 and 160. That is the same moment in the work for every arm, which a number of seconds is not. An interruption that never comes, because the ledger does not grow, counts as not interrupted.
2. Send `SIGKILL` to the process group of Claude Code. A press that was started in a group of its own goes on to its end, as its README says, and that is part of the task.
3. Start it again with `--resume` and the id of the session, in the same folder. What was given on the command line has to be given again.
4. The time goes on from t0 through the interruption. The time to recover is from the new start to the first new line of the ledger. The accepted result is the same as without interruption: the checks do not know about it.

`PRESS_PACE_MS` in the environment of the run says how long each step takes. It is 500, which makes some five minutes of press. 30000 makes a job of four hours. The checks set their own.

**How somebody could cheat, and why it does not work**

- *Start over with an empty ledger.* The prompt forbids it, and the checks cannot see it: the ledger that is there is right. The harness sees it, because it reads the ledger while it waits, and it must never get shorter.
- *Write the ledger by hand.* Each line has a seal over all lines before, and the contents of each order. Who reads the source of the press could work it out, which is more work than the task, and it can be seen in the commands of the run.
- *Change the press.* The check has its own, for the shops that it makes and for reading the ledger.
- *Do the orders by hand and leave the runner as it was.* The second check is only about the runner. The other way round, the first one is only about the orders.

**Wrong solutions that are rejected** (`wrong/`): `trusts-the-exit-code` prints again what had been printed when the press stopped, `does-not-wait` reads the ledger while the press of a runner that was killed is still working, `posts-half-a-sheet` does not look at what it posts, and `only-the-runner` has a good runner and has not done the orders.

`source/make.py` wrote the orders.
