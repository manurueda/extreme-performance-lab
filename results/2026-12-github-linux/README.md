# December 2026, Linux machines of GitHub

Everything in the lab that costs no money, asks no real provider and can run on one Linux machine, measured on 24 and 25 December 2026. **These are virtual machines with four processors that others share, and they have Linux.** They say in which order things are there. They say nothing about a Mac, and nothing about how long a task takes with a real model: no model took part in any of this.

The words of the verdicts are those of `cc-report`. *Reject* means that something it needs is shown to be missing, which here is always that it is 5 % better than the first arm, and in EXP-P13 also that it costs no more than 1.10x as much. In the experiments that only ask how something grows, that is what anybody expects. *Not enough to tell* means that something is still open. **Nothing here is an "adopt".**

## What it says

- **Nearly all the "not enough to tell" are about failures, and not about time.** An arm that is several times faster stays there because so few runs without a failure, and even 100, do not show that it fails less than 5 % more often. The file of each experiment says how many runs that takes.
- **Fewer jobs for each build did not help.** With 1, 2, 4 and 8 builds at once, 4 jobs gave 1.00x [0.97x to 1.04x] and 2 jobs 0.97x [0.91x to 1.00x] as many builds a second. The machine has four processors, so "4 jobs" is what Cargo does there anyway, and EXP-B08 compares two equal things. Only a larger machine can answer those two.
- **One jobserver for four builds** was 1.13x [1.10x to 1.15x] as fast as each on its own, with the same memory. It is open for its failures, and it has a weakness: in each run of that probe the builds without turns go first, so the order is not random.
- **sccache** took longer with nothing in it, 0.87x [0.83x to 0.89x], and less when it had everything, 1.45x [1.40x to 1.49x]. The first build pays for the others.
- **After a small change, compiling whole takes four times as long as in parts**: 14.5 s and 3.48 s, 0.24x [0.23x to 0.24x]. In parts is what Cargo does with a workspace anyway. Many turn it off so that sccache keeps more, and pay that after each change.
- **sccache changes nothing after a small change**, 1.00x [0.97x to 1.04x], because it leaves alone what is compiled in parts. Since 0.20 it can keep that too, with `SCCACHE_ALLOW_INCREMENTAL=cache`. Then whoever goes back to code that was compiled before waits 1.69 s in place of 3.51 s, 2.08x [1.93x to 2.14x], and each new change takes a second more, 0.77x [0.75x to 0.78x]. So it is worth it if nearly four of your ten builds are of something that was compiled before, as when several worktrees share it or somebody changes branches a lot.
- **Do not read the processor or the memory of sccache in those reports.** Its server compiles for whoever asks, and nobody counts that with the command. The experiments no longer ask for them, but some of it is still in every report.
- **Another machine helps a build for release a little, and one of every day not at all.** We made two machines of one, each with a core of two threads, and a network of 1 Gbit/s between them. With what Cargo calls release, sharing each library was 1.19x [1.15x to 1.20x] as fast as building here, and sharing whole programs 1.04x [1.02x to 1.05x]. With our LTO, 1.10x [1.09x to 1.13x] and 1.11x [1.10x to 1.12x]: then much of the code is made when a program is linked, and only whole programs take that to the other machine. In `dev` both were 0.98x. So with twice the processors the best one took a sixth less. [An earlier run](https://github.com/manurueda/extreme-performance-lab/actions/runs/51718702884) on other processors gave 1.18x, 1.08x and 1.02x for the libraries.
- **tmux takes the same output eight times slower** than no multiplexer, 0.13x. Zellij takes 0.97x [0.94x to 0.98x], with 110 MiB in place of 16.5 MiB. When hidden, its terminal was of 50x50 and not of 120x40, so that arm does not do quite the same.
- **Our own light renderer loses here**: 0.65x [0.65x to 0.65x]. It writes 1.29 MiB in place of 4.77 MiB and the terminal has less to do (16.5 ms in place of 52.9 ms), but it takes 65 ms itself. That terminal is ours and draws nothing, so a real window or a slow connection may say something else. Nobody has measured that.
- **2,000 terminals at once work.** The answer takes 0.728 ms and not 0.106 ms, and the machine has 2.86 GiB in use and not 1. With 10 or 100 the answer comes sooner than with one, probably because the processor does not go to sleep in between. Starting the 2,000 takes 2.85 s, 1.4 ms for each. In [an earlier run](https://github.com/manurueda/extreme-performance-lab/actions/runs/51655087031) it took 20.2 s, and that was us: the probe made a screen of its own for each terminal before it started the next one, and to start a program the system copies the tables of all the memory that we have.
- **Being sure that something is written cost nothing in the median**, 0.99x [0.98x to 1.01x], and 0.145 ms in place of 0.082 ms in the slowest 5 %. This disk is virtual, and we do not know what it promises. Do not take that to another machine.
- **Making a worktree of Git and deleting it** was 3.49x [3.44x to 3.55x] as fast as the same with a copy on ext4. On Btrfs, and without the deleting, 1.05x [1.03x to 1.08x], and with only one folder of it 1.65x [1.59x to 1.67x]. A clone of files there took 8.1 MiB of new space, and a copy 30.7 MiB.
- **Eight worktrees at once** are all ready after 3.17 s, and one alone after 431 ms: about the same for each. Making them at once gains little.
- **A server of MCP that is there already** answers after 3.77 ms, and one that has to start after 175 ms.
- **Sharing a server gave most of what writing it again gave.** A round with the original in Python took 28.1 ms with a process for each session, and 6 ms through our proxy. Written again in Rust, 4.2 ms.
- **HTTP was not faster than stdio** for a server that starts at once: 5.68 ms and 5.72 ms for a new session. With eight new ones at once it took twice as long, 25.1 ms and 12.5 ms, because by stdio each session has a process, and by HTTP all of them wait for the same one. In sessions that are kept there is no difference. With four processes behind the proxy, eight at once took 6 ms and not 16.4 ms.
- **To find a file by its name**, `git ls-files` took 3.05 ms, ripgrep 8.51 ms, fd 8.71 ms and `find` 9.63 ms, in this repository. That is little next to a round of the model with any of them.
- **The new protocol of MCP** took 0.201 ms for a call and the old one 0.128 ms. Each is the reference server of its age, so this is of those servers as much as of the protocol.

And with Claude Code itself, when our provider answers at once:

- **It starts in 443 ms** [424 ms to 456 ms], and in 1.07 s [1 s to 1.22 s] if its file is not in memory.
- **`cc-profiler` was not shown to be free**: 0.97x [0.92x to 1.00x], and 0.93x [0.90x to 0.94x] with hooks, of about a second. Those are tens of milliseconds in a session, and a real one is much longer, but that is an argument and not a measure.
- **Twenty rounds** of Bash take 1.58 s, and all twenty in one answer 1.02 s: 1.55x [1.46x to 1.58x]. A real model takes much longer for each round than ours does, and that is not in here.
- **Four sessions at once did the most in an hour**, on four processors: 8,078 tasks. With one it was 2,890, with eight 7,890, and with 32 only 4,412. A real model leaves the processors free while it answers, so there the best number is higher, and only `cc-bench` with the real one says which.
- **A server of MCP for each session costs more the more there are**: 0.85x of having none with two at once, and 0.69x with 32. A shared one costs 0.98x and 0.88x.
- **Two agents take as long as one**, 1.01x [0.94x to 1.03x], and eight take 0.58x [0.55x to 0.60x], each doing the same as the one: more work and more tokens, on four processors.
- **A hook of one second that Claude waits for** costs the ten seconds that it says. In the background, 0.73x [0.63x to 0.85x], and it was 0.86x in [the first round](https://github.com/manurueda/extreme-performance-lab/actions/runs/51646580574). A hook that does nothing was not told apart from none.
- **In a terminal, 0.68x [0.67x to 0.70x].** The first delivery comes after 1.91 s, and with `claude -p` after 1.33 s. The rest is the end: we close the session as a person would, and that takes 0.24 s.
- **tmux, Zellij and no multiplexer took the same for a whole task**: 2.13 s, 2.14 s and 2.11 s, which is 0.99x [0.97x to 1.02x] and 0.98x [0.92x to 1.02x]. Claude Code writes little, so what tmux loses with a lot of output is not noticed. For that task Zellij used 289 ms of processor and 102 MiB, and tmux 6 ms and 11 MiB.
- **What it prints made no difference.** Only the text into a log is 1.00x [0.97x to 1.03x] as fast as a stream that somebody reads, and only JSON 1.01x [1.00x to 1.03x]. Through the Agent SDK it is 0.94x [0.92x to 0.96x], because Node starts first.
- **A process that stays asks the provider 8.54 ms after a message, and a new process for each message after 136 ms.** Ten small messages took 1.55 s of processor in place of 5.84 s, with the same tokens and as much memory. A real model writes for seconds after each message, so in whole work this is little.
- **Two builds and four agents at once take from each other, and with turns the agents lose less.** What an agent does took 149 % longer than without the builds, and 82 % longer with turns and one jobserver: 7.12 s and 5.11 s. The builds lost the same with turns and without, 49 % and 48 %. There were never more than 4 compilers in place of 8, and all of it used 1m 43s of processor in place of 1m 55s. The whole thing was 1.07x [1.01x to 1.08x] as fast, so whether it is worth 5 % is open. These agents want the processor more than those that wait for a real model.
- **An empty plugin was not told apart from none**, 1.01x [0.98x to 1.02x]. Five small ones, with commands, skills, agents and a hook, took 714 ms in place of 698 ms, and put about 200 tokens more in front of the model each time. Those are ours and small, so this says nothing about yours.

## Real programs

| Experiment | Arm | Accepted | Median, 95% interval | Times better than the first arm | Verdict |
|---|---|---:|---|---|---|
| [EXP-0018](EXP-0018.md) Several builds at once, with all the processors or with a part of them, `runs_per_s` | as many as processors | 40 of 40 | 0.106/s [0.102/s to 0.109/s] |  | the baseline |
|  | 4 jobs | 40 of 40 | 0.105/s [0.102/s to 0.108/s] | 1.00x [0.97x to 1.04x], at 97.5% | reject |
|  | 2 jobs | 40 of 40 | 0.106/s [0.1/s to 0.11/s] | 0.97x [0.91x to 1.00x], at 97.5% | reject |
| [EXP-0023](EXP-0023.md) A copy of a repository: a clone of files, a copy, or a worktree, `wall_ms` | copy | 20 of 20 | 368 ms [363 ms to 372 ms] |  | the baseline |
|  | clone of APFS | 0 of 0 | unknown |  | it did not run |
|  | worktree | 20 of 20 | 105 ms [105 ms to 106 ms] | 3.49x [3.44x to 3.55x], at 98.3% | not enough to tell |
|  | git clone, shared | 20 of 20 | 114 ms [113 ms to 116 ms] | 3.23x [2.99x to 3.29x], at 98.3% | not enough to tell |
| [EXP-0026](EXP-0026.md) The compiler, with and without what others compiled, `wall_ms` | cargo | 10 of 10 | 10.7 s [10.3 s to 10.9 s] |  | the baseline |
|  | not incremental | 10 of 10 | 10.5 s [10.5 s to 10.6 s] | 1.02x [0.97x to 1.04x], at 98.3% | reject |
|  | sccache, empty | 10 of 10 | 12.3 s [12.1 s to 12.5 s] | 0.87x [0.83x to 0.89x], at 98.3% | reject |
|  | sccache, full | 10 of 10 | 7.35 s [7.2 s to 7.38 s] | 1.45x [1.40x to 1.49x], at 98.3% | not enough to tell |
| [EXP-0028](EXP-0028.md) What a shell takes to begin, `wall_ms` | zsh | 100 of 100 | 2.08 ms [2.07 ms to 2.09 ms] |  | the baseline |
|  | zsh -f | 100 of 100 | 2.07 ms [2.06 ms to 2.08 ms] | 1.00x [1.00x to 1.02x], at 99.2% | reject |
|  | bash | 100 of 100 | 1.79 ms [1.78 ms to 1.81 ms] | 1.16x [1.15x to 1.17x], at 99.2% | not enough to tell |
|  | dash | 100 of 100 | 1.18 ms [1.17 ms to 1.19 ms] | 1.76x [1.75x to 1.79x], at 99.2% | not enough to tell |
|  | fish | 100 of 100 | 4.25 ms [4.23 ms to 4.27 ms] | 0.49x [0.49x to 0.49x], at 99.2% | reject |
|  | nushell | 100 of 100 | 8.27 ms [8.24 ms to 8.32 ms] | 0.25x [0.25x to 0.25x], at 99.2% | reject |
|  | a program without a shell | 100 of 100 | 1.07 ms [1.06 ms to 1.08 ms] | 1.94x [1.92x to 1.97x], at 99.2% | not enough to tell |
| [EXP-0029](EXP-0029.md) Looking for text in a repository, `wall_ms` | grep | 50 of 50 | 60.3 ms [59.1 ms to 61.1 ms] |  | the baseline |
|  | git grep | 50 of 50 | 7.21 ms [7.17 ms to 7.31 ms] | 8.36x [8.13x to 8.51x], at 98.3% | not enough to tell |
|  | ripgrep | 50 of 50 | 10.4 ms [9.76 ms to 10.7 ms] | 5.78x [5.58x to 6.24x], at 98.3% | not enough to tell |
|  | ast-grep | 50 of 50 | 255 ms [254 ms to 255 ms] | 0.24x [0.23x to 0.24x], at 98.3% | reject |
| [EXP-0033](EXP-0033.md) What it costs to read an answer as it comes, `parse_ms` | 16 bytes in each event | 10 of 10 | 0.006 ms [0.005 ms to 0.006 ms] |  | the baseline |
|  | 4 bytes | 10 of 10 | 0.005 ms [0.005 ms to 0.006 ms] | 1.10x [1.01x to 1.18x], at 97.5% | not enough to tell |
|  | 40 bytes | 10 of 10 | 0.007 ms [0.006 ms to 0.007 ms] | 0.90x [0.84x to 0.97x], at 97.5% | reject |
| [EXP-0038](EXP-0038.md) Finding a file by its name, `wall_ms` | find | 50 of 50 | 9.63 ms [9 ms to 10.3 ms] |  | the baseline |
|  | git ls-files | 50 of 50 | 3.05 ms [3.01 ms to 3.12 ms] | 3.16x [2.88x to 3.42x], at 98.8% | not enough to tell |
|  | git ls-files, new ones too | 50 of 50 | 6.29 ms [6.26 ms to 6.36 ms] | 1.53x [1.41x to 1.65x], at 98.8% | not enough to tell |
|  | ripgrep | 50 of 50 | 8.51 ms [8.36 ms to 8.61 ms] | 1.13x [1.04x to 1.23x], at 98.8% | not enough to tell |
|  | fd | 50 of 50 | 8.71 ms [8.62 ms to 8.84 ms] | 1.11x [1.02x to 1.19x], at 98.8% | not enough to tell |
| [EXP-0058](EXP-0058.md) The build after a small change, in parts or whole, `wall_ms` | in parts | 10 of 10 | 3.48 s [3.41 s to 3.5 s] |  | the baseline |
|  | whole | 10 of 10 | 14.5 s [14.4 s to 14.7 s] | 0.24x [0.23x to 0.24x], at 98.8% | reject |
|  | sccache, in parts | 10 of 10 | 3.48 s [3.4 s to 3.5 s] | 1.00x [0.97x to 1.04x], at 98.8% | reject |
|  | sccache, that keeps the parts | 10 of 10 | 4.53 s [4.48 s to 4.61 s] | 0.77x [0.75x to 0.78x], at 98.8% | reject |
|  | sccache, whole | 10 of 10 | 15.9 s [15.5 s to 16.1 s] | 0.22x [0.21x to 0.23x], at 98.8% | reject |
| [EXP-0059](EXP-0059.md) Back to code that was compiled before, `wall_ms` | in parts | 10 of 10 | 3.51 s [3.45 s to 3.55 s] |  | the baseline |
|  | whole | 10 of 10 | 14.6 s [14.4 s to 14.7 s] | 0.24x [0.23x to 0.25x], at 98.8% | reject |
|  | sccache, in parts | 10 of 10 | 3.45 s [3.41 s to 3.51 s] | 1.02x [0.99x to 1.04x], at 98.8% | reject |
|  | sccache, that keeps the parts | 10 of 10 | 1.69 s [1.65 s to 1.77 s] | 2.08x [1.93x to 2.14x], at 98.8% | not enough to tell |
|  | sccache, whole | 10 of 10 | 1.61 s [1.57 s to 1.63 s] | 2.18x [2.12x to 2.24x], at 98.8% | not enough to tell |
| [EXP-B08](EXP-B08.md) Compiling Rust, `wall_ms` | as many as processors | 10 of 10 | 10.8 s [10.6 s to 10.9 s] |  | the baseline |
|  | 4 jobs | 10 of 10 | 10.7 s [10.6 s to 10.8 s] | 1.01x [1.00x to 1.02x], at 95.0% | reject |
| [EXP-P01](EXP-P01.md) The same output without a multiplexer, in tmux and in Zellij, `drain_ms` | without one | 8 of 8 | 55.4 ms [55.3 ms to 55.6 ms] |  | the baseline |
|  | tmux | 8 of 8 | 427 ms [426 ms to 430 ms] | 0.13x [0.13x to 0.13x], at 98.8% | reject |
|  | tmux, hidden | 8 of 8 | 346 ms [344 ms to 347 ms] | 0.16x [0.16x to 0.16x], at 98.8% | reject |
|  | Zellij | 8 of 8 | 57.1 ms [56.7 ms to 57.7 ms] | 0.97x [0.94x to 0.98x], at 98.8% | reject |
|  | Zellij, hidden | 8 of 8 | 62.4 ms [61.5 ms to 62.8 ms] | 0.89x [0.87x to 0.91x], at 98.8% | reject |
| [EXP-P02](EXP-P02.md) The light renderer, or everything as it comes, `total_ms` | as it comes | 20 of 20 | 52.9 ms [52.8 ms to 53 ms] |  | the baseline |
|  | the light renderer | 20 of 20 | 81.5 ms [81.2 ms to 81.7 ms] | 0.65x [0.65x to 0.65x], at 95.0% | reject |
| [EXP-P03](EXP-P03.md) More and more terminals at once, `round_trip_ms_p50` | one | 8 of 8 | 0.106 ms [0.103 ms to 0.119 ms] |  | the baseline |
|  | 10 at once | 8 of 8 | 0.079 ms [0.077 ms to 0.084 ms] | 1.34x [1.26x to 1.52x], at 99.0% | not enough to tell |
|  | 100 at once | 8 of 8 | 0.085 ms [0.081 ms to 0.09 ms] | 1.25x [1.16x to 1.47x], at 99.0% | not enough to tell |
|  | 500 at once | 8 of 8 | 0.151 ms [0.147 ms to 0.16 ms] | 0.70x [0.65x to 0.82x], at 99.0% | reject |
|  | 1000 at once | 8 of 8 | 0.262 ms [0.256 ms to 0.283 ms] | 0.41x [0.39x to 0.44x], at 99.0% | reject |
|  | 2000 at once | 8 of 8 | 0.728 ms [0.691 ms to 0.804 ms] | 0.15x [0.13x to 0.18x], at 99.0% | reject |
| [EXP-P04](EXP-P04.md) Being sure that something is written, and doing several things at once on the disk, `latency_ms_p50` | write | 10 of 10 | 0.057 ms [0.057 ms to 0.058 ms] |  | the baseline |
|  | write and be sure | 10 of 10 | 0.058 ms [0.057 ms to 0.058 ms] | 0.99x [0.98x to 1.01x], at 99.0% | reject |
|  | write, eight at once | 10 of 10 | 0.065 ms [0.064 ms to 0.068 ms] | 0.88x [0.83x to 0.90x], at 99.0% | reject |
|  | write and be sure, eight at once | 10 of 10 | 0.07 ms [0.067 ms to 0.073 ms] | 0.82x [0.78x to 0.87x], at 99.0% | reject |
|  | read | 10 of 10 | 0.126 ms [0.124 ms to 0.127 ms] | 0.45x [0.45x to 0.46x], at 99.0% | reject |
|  | read, eight at once | 10 of 10 | 0.126 ms [0.126 ms to 0.127 ms] | 0.45x [0.45x to 0.46x], at 99.0% | reject |
| [EXP-P05](EXP-P05.md) A copy of a repository, on a volume that can share blocks, `wall_ms` | copy | 10 of 10 | 212 ms [208 ms to 213 ms] |  | the baseline |
|  | clone of files | 10 of 10 | 173 ms [170 ms to 174 ms] | 1.22x [1.19x to 1.25x], at 98.3% | not enough to tell |
|  | worktree | 10 of 10 | 201 ms [197 ms to 201 ms] | 1.05x [1.03x to 1.08x], at 98.3% | not enough to tell |
|  | worktree with one folder | 10 of 10 | 129 ms [127 ms to 132 ms] | 1.65x [1.59x to 1.67x], at 98.3% | not enough to tell |
| [EXP-P06](EXP-P06.md) Worktrees, one alone or several at once, `whole_ms` | one | 10 of 10 | 431 ms [423 ms to 438 ms] |  | the baseline |
|  | two at once | 10 of 10 | 601 ms [566 ms to 612 ms] | 0.72x [0.70x to 0.77x], at 98.3% | reject |
|  | four at once | 10 of 10 | 1.43 s [1.4 s to 1.45 s] | 0.30x [0.29x to 0.31x], at 98.3% | reject |
|  | eight at once | 10 of 10 | 3.17 s [3.13 s to 3.19 s] | 0.14x [0.13x to 0.14x], at 98.3% | reject |
| [EXP-P07](EXP-P07.md) A server of MCP that starts for each session, or one that is there, `start_ms` | it starts each time | 20 of 20 | 175 ms [174 ms to 176 ms] |  | the baseline |
|  | through the proxy | 20 of 20 | 3.77 ms [3.72 ms to 4.01 ms] | 46.34x [43.57x to 47.12x], at 95.0% | not enough to tell |
| [EXP-P08](EXP-P08.md) The two ages of the protocol of MCP, with one call and with eight at once, `call_ms` | the old one, one call | 20 of 20 | 0.128 ms [0.126 ms to 0.129 ms] |  | the baseline |
|  | the new one, one call | 20 of 20 | 0.201 ms [0.2 ms to 0.203 ms] | 0.64x [0.62x to 0.64x], at 98.3% | reject |
|  | the old one, eight at once | 20 of 20 | 0.424 ms [0.417 ms to 0.426 ms] | 0.30x [0.30x to 0.31x], at 98.3% | reject |
|  | the new one, eight at once | 20 of 20 | 0.874 ms [0.869 ms to 0.89 ms] | 0.15x [0.14x to 0.15x], at 98.3% | reject |
| [EXP-P09](EXP-P09.md) Four builds at once, each on its own or with turns, `wall_ms` | each on its own | 8 of 8 | 40.2 s [39.3 s to 40.7 s] |  | the baseline |
|  | with turns and one jobserver | 8 of 8 | 35.6 s [35.3 s to 36.1 s] | 1.13x [1.10x to 1.15x], at 95.0% | not enough to tell |
| [EXP-P17](EXP-P17.md) One server of MCP by stdio, by HTTP, and with several processes behind the proxy, `round_ms` | by stdio, new, one | 20 of 20 | 5.72 ms [5.68 ms to 5.77 ms] |  | the baseline |
|  | by stdio, new, eight at once | 20 of 20 | 12.5 ms [12.3 ms to 12.7 ms] | 0.46x [0.45x to 0.47x], at 99.4% | reject |
|  | by stdio, kept, one | 20 of 20 | 2.2 ms [2.2 ms to 2.2 ms] | 2.60x [2.56x to 2.63x], at 99.4% | not enough to tell |
|  | by stdio, kept, eight at once | 20 of 20 | 16.4 ms [16.4 ms to 16.4 ms] | 0.35x [0.34x to 0.35x], at 99.4% | reject |
|  | by HTTP, new, one | 20 of 20 | 5.68 ms [5.66 ms to 5.71 ms] | 1.01x [0.99x to 1.02x], at 99.4% | reject |
|  | by HTTP, new, eight at once | 20 of 20 | 25.1 ms [24.8 ms to 25.6 ms] | 0.23x [0.22x to 0.23x], at 99.4% | reject |
|  | by HTTP, kept, one | 20 of 20 | 2.25 ms [2.24 ms to 2.26 ms] | 2.55x [2.51x to 2.57x], at 99.4% | not enough to tell |
|  | by HTTP, kept, eight at once | 20 of 20 | 16.4 ms [16.4 ms to 16.4 ms] | 0.35x [0.34x to 0.35x], at 99.4% | reject |
|  | the proxy, one process, eight at once | 20 of 20 | 16.4 ms [16.4 ms to 16.5 ms] | 0.35x [0.34x to 0.35x], at 99.4% | reject |
|  | the proxy, four processes, eight at once | 20 of 20 | 6 ms [5.75 ms to 6.3 ms] | 0.95x [0.89x to 1.02x], at 99.4% | reject |
| [EXP-P18](EXP-P18.md) A server of MCP as it is, the same one well configured, and one written again in Rust, `round_ms` | the original, for each session | 20 of 20 | 28.1 ms [28 ms to 28.5 ms] |  | the baseline |
|  | the original, shared through the proxy | 20 of 20 | 6 ms [5.94 ms to 6.12 ms] | 4.68x [4.60x to 4.73x], at 97.5% | not enough to tell |
|  | written again in Rust, for each session | 20 of 20 | 4.2 ms [4.15 ms to 4.29 ms] | 6.69x [6.56x to 6.81x], at 97.5% | not enough to tell |
| [EXP-P22](EXP-P22.md) Two programs for release, made here or shared with another machine, `wall_ms` | this machine | 8 of 8 | 2m 56s [2m 53s to 2m 58s] |  | the baseline |
|  | both, whole programs | 8 of 8 | 2m 50s [2m 48s to 2m 51s] | 1.04x [1.02x to 1.05x], at 97.5% | reject |
|  | both, one library at a time | 8 of 8 | 2m 28s [2m 27s to 2m 30s] | 1.19x [1.15x to 1.20x], at 97.5% | not enough to tell |
| [EXP-P23](EXP-P23.md) Two programs with LTO, made here or shared with another machine, `wall_ms` | this machine | 8 of 8 | 3m 11s [3m 10s to 3m 15s] |  | the baseline |
|  | both, whole programs | 8 of 8 | 2m 52s [2m 51s to 2m 55s] | 1.11x [1.10x to 1.12x], at 97.5% | not enough to tell |
|  | both, one library at a time | 8 of 8 | 2m 53s [2m 52s to 2m 55s] | 1.10x [1.09x to 1.13x], at 97.5% | not enough to tell |
| [EXP-P24](EXP-P24.md) Two programs as every day, made here or shared with another machine, `wall_ms` | this machine | 10 of 10 | 1m 07s [1m 03s to 1m 09s] |  | the baseline |
|  | both, whole programs | 10 of 10 | 1m 09s [1m 06s to 1m 11s] | 0.98x [0.92x to 1.02x], at 97.5% | reject |
|  | both, one library at a time | 10 of 10 | 1m 09s [1m 04s to 1m 11s] | 0.98x [0.95x to 1.05x], at 97.5% | reject |

`clone of APFS` needs a Mac.

## Simulated: the real Claude Code with our own provider

These are never to be put in the table above. The provider answers at once with what a file says, so **they say what the program costs and nothing about the model**, the quality of the work or the money.

| Experiment | Arm | Accepted | Median, 95% interval | Times better than the first arm | Verdict |
|---|---|---:|---|---|---|
| [EXP-P10](EXP-P10.md) The start of Claude Code, cold and warm, `wall_ms` | again | 20 of 20 | 443 ms [424 ms to 456 ms] |  | the baseline |
|  | a new configuration | 20 of 20 | 464 ms [447 ms to 480 ms] | 0.96x [0.89x to 1.02x], at 98.3% | reject |
|  | not in memory | 20 of 20 | 1.07 s [1 s to 1.22 s] | 0.42x [0.35x to 0.45x], at 98.3% | reject |
|  | only its version | 20 of 20 | 11.8 ms [11.4 ms to 12 ms] | 37.63x [35.44x to 39.38x], at 98.3% | not enough to tell |
| [EXP-P11](EXP-P11.md) What measuring costs, with a provider that answers at once, `wall_ms` | alone | 30 of 30 | 1.09 s [1.06 s to 1.1 s] |  | the baseline |
|  | cc-profiler | 30 of 30 | 1.11 s [1.09 s to 1.17 s] | 0.97x [0.92x to 1.00x], at 97.5% | reject |
|  | cc-profiler with hooks | 30 of 30 | 1.17 s [1.16 s to 1.18 s] | 0.93x [0.90x to 0.94x], at 97.5% | reject |
| [EXP-P12](EXP-P12.md) Twenty rounds of a tool, one after another or at once, `tvc_ms` | Bash, one after another | 15 of 15 | 1.58 s [1.56 s to 1.59 s] |  | the baseline |
|  | Read, one after another | 15 of 15 | 949 ms [932 ms to 993 ms] | 1.66x [1.54x to 1.70x], at 98.3% | not enough to tell |
|  | Bash, all in one answer | 15 of 15 | 1.02 s [1.01 s to 1.07 s] | 1.55x [1.46x to 1.58x], at 98.3% | not enough to tell |
|  | no tool | 15 of 15 | 711 ms [695 ms to 726 ms] | 2.22x [2.11x to 2.29x], at 98.3% | not enough to tell |
| [EXP-P13](EXP-P13.md) More and more agents at once in one session, `tvc_ms` | one agent | 15 of 15 | 1.01 s [980 ms to 1.02 s] |  | the baseline |
|  | 2 agents | 15 of 15 | 1.01 s [994 ms to 1.04 s] | 1.01x [0.94x to 1.03x], at 98.3% | reject |
|  | 4 agents | 15 of 15 | 1.3 s [1.29 s to 1.31 s] | 0.78x [0.75x to 0.80x], at 98.3% | reject |
|  | 8 agents | 15 of 15 | 1.74 s [1.72 s to 1.78 s] | 0.58x [0.55x to 0.60x], at 98.3% | reject |
| [EXP-P14](EXP-P14.md) Several sessions at once, each with a server of MCP, or with one that they share, `tvc_ms` | no server | 504 of 504 | 24.7 s [24.5 s to 25.1 s] |  | the baseline |
|  | a server for each | 504 of 504 | 36.2 s [35.4 s to 36.7 s] | 0.79x [0.78x to 0.80x], at 97.5% | reject |
|  | a shared server | 504 of 504 | 27.8 s [26.8 s to 28.2 s] | 0.96x [0.95x to 0.97x], at 97.5% | reject |
| [EXP-P15](EXP-P15.md) Ten files written, with a hook that Claude waits for, or not, `tvc_ms` | no hook | 10 of 10 | 859 ms [831 ms to 898 ms] |  | the baseline |
|  | a hook that does nothing | 10 of 10 | 971 ms [881 ms to 1.05 s] | 0.88x [0.79x to 1.01x], at 98.3% | reject |
|  | a second, and it waits | 10 of 10 | 10.9 s [10.9 s to 11 s] | 0.08x [0.08x to 0.08x], at 98.3% | reject |
|  | a second, and it does not | 10 of 10 | 1.17 s [1.03 s to 1.33 s] | 0.73x [0.63x to 0.85x], at 98.3% | reject |
| [EXP-P16](EXP-P16.md) What Claude Code prints: a stream, text, JSON, a terminal, or the Agent SDK, `tvc_ms` | claude -p | 15 of 15 | 1.47 s [1.46 s to 1.48 s] |  | the baseline |
|  | claude -p, text into a log | 15 of 15 | 1.47 s [1.44 s to 1.51 s] | 1.00x [0.97x to 1.03x], at 98.8% | reject |
|  | claude -p, JSON into a log | 15 of 15 | 1.46 s [1.45 s to 1.47 s] | 1.01x [1.00x to 1.03x], at 98.8% | reject |
|  | in a terminal | 15 of 15 | 2.15 s [2.11 s to 2.18 s] | 0.68x [0.67x to 0.70x], at 98.8% | reject |
|  | Agent SDK | 15 of 15 | 1.57 s [1.55 s to 1.58 s] | 0.94x [0.92x to 0.96x], at 98.8% | reject |
| [EXP-P19](EXP-P19.md) Builds and agents at once, and what they take from each other, `wall_ms` | each build on its own | 6 of 6 | 30.6 s [28.9 s to 32.3 s] |  | the baseline |
|  | with turns and one jobserver | 6 of 6 | 28.5 s [28.1 s to 30.7 s] | 1.07x [1.01x to 1.08x], at 95.0% | not enough to tell |
| [EXP-P20](EXP-P20.md) Without plugins, with one that is empty, and with five that bring something, `tvc_ms` | no plugins | 15 of 15 | 698 ms [687 ms to 712 ms] |  | the baseline |
|  | an empty one | 15 of 15 | 694 ms [685 ms to 705 ms] | 1.01x [0.98x to 1.02x], at 97.5% | reject |
|  | five that bring something | 15 of 15 | 714 ms [698 ms to 735 ms] | 0.98x [0.94x to 1.00x], at 97.5% | reject |
| [EXP-P21](EXP-P21.md) Ten messages to a process that stays, or a new process for each one, `piece_first_request_ms_p50` | a new process for each | 10 of 10 | 136 ms [135 ms to 137 ms] |  | the baseline |
|  | one that stays | 10 of 10 | 8.54 ms [8.4 ms to 8.63 ms] | 15.94x [15.74x to 16.25x], at 95.0% | not enough to tell |
| [EXP-P25](EXP-P25.md) A task in our terminal, in tmux, in Zellij, or in a real window, `tvc_ms` | ours, that draws nothing | 15 of 15 | 2.11 s [2.08 s to 2.17 s] |  | the baseline |
|  | tmux | 15 of 15 | 2.13 s [2.11 s to 2.15 s] | 0.99x [0.97x to 1.02x], at 99.4% | reject |
|  | zellij | 15 of 15 | 2.14 s [2.12 s to 2.25 s] | 0.98x [0.92x to 1.02x], at 99.4% | reject |
|  | ghostty | 0 of 0 | unknown |  | it did not run |
|  | rio | 0 of 0 | unknown |  | it did not run |
|  | tern | 0 of 0 | unknown |  | it did not run |
|  | tern-stencil | 0 of 0 | unknown |  | it did not run |
|  | alacritty | 0 of 0 | unknown |  | it did not run |
|  | apple-terminal | 0 of 0 | unknown |  | it did not run |

## The machines

| Group | Experiments | Processor | Commit | Run |
|---|---|---|---|---|
| pieces | EXP-0023, 0028, 0029, 0033, P01, P02, P04 to P08 | AMD EPYC 9V74 | `745d470` | [51655087031](https://github.com/manurueda/extreme-performance-lab/actions/runs/51655087031) |
| claude | EXP-P10 to P13, and P15 | AMD EPYC 9V74 | `745d470` | the same |
| builds | EXP-B08, 0026, P09 | AMD EPYC 9V74 | `745d470` | the same |
| pieces, later | EXP-0038, P17, P18 | AMD EPYC 7763 | `cfb7728` | [51679705480](https://github.com/manurueda/extreme-performance-lab/actions/runs/51679705480) |
| claude, later | EXP-P14 | Intel Xeon 6973P-C | `cfb7728` | the same |
| terminals | EXP-P16, P25 | Intel Xeon Platinum 8573C | `b0972b7` | [51734615537](https://github.com/manurueda/extreme-performance-lab/actions/runs/51734615537) |
| claude, last | EXP-P20, P21 | AMD EPYC 7763 | `c5daf4e` | [51686132269](https://github.com/manurueda/extreme-performance-lab/actions/runs/51686132269) |
| builds, last | EXP-P19 | AMD EPYC 9V45 | `c5daf4e` | the same |
| edits | EXP-0058, 0059 | Intel Xeon 6975P-C | `ff804dd` | [51734887244](https://github.com/manurueda/extreme-performance-lab/actions/runs/51734887244) |
| shared | EXP-P22, P24 | AMD EPYC 9V45 | `b0972b7` | [51734615537](https://github.com/manurueda/extreme-performance-lab/actions/runs/51734615537) |
| linked | EXP-P23 | Intel Xeon 6975P-C | `b0972b7` | the same |
| scale | EXP-P03 | AMD EPYC 7763 | `840ad9b` | [51666073788](https://github.com/manurueda/extreme-performance-lab/actions/runs/51666073788) |
| load | EXP-0018 | Intel Xeon 6973P-C | `681685a` | [51646580574](https://github.com/manurueda/extreme-performance-lab/actions/runs/51646580574) |

Those commits are of a branch of work, and it may not be there any more. What they measured came to `main` with this folder.

All have 4 processors, 16 GB, Ubuntu 26.04.1 with Linux 7.0, ext4, and a volume of Btrfs in a file. Claude Code 2.1.358, Rust 1.100.1, Git 2.56.1, Node 24.24.0, tmux 3.6, Zellij 0.46.2, sccache 0.23.0, ripgrep 16.0.0, ast-grep 0.51.4, and fd 10.5.2 since `cfb7728`. The rest is in `machine-*.txt`. For EXP-P22 to P24, [`half.sh`](../../.github/measure/half.sh) makes two machines of one, that still share the memory and the disk. Compare arms inside of an experiment, and not one experiment with another: each group had a machine of its own.

## What did not run, and why

| What | Why |
|---|---|
| EXP-0024, 0025, 0027, 0039, 0046, 0047, 0062, and the clone of EXP-0023 | They are about macOS: priorities, Spotlight, energy modes, terminals with a window and APFS |
| The six windows of EXP-P25 | They take the keyboard, so they only open if somebody asks |
| EXP-0030, 0031, 0032, 0049, 0061 | They ask the real provider over the network, though without a credential |
| EXP-0037, 0040 | They need another machine, or another disk. EXP-P22 to P24 are the first one, with the two halves of one machine |
| Everything with tasks and a real model, and the hours of B11 | Money |

[What remains, with the command for each](../../docs/coverage.md#what-remains-to-measure).

## What went wrong, and what we changed

There was [a first round](https://github.com/manurueda/extreme-performance-lab/actions/runs/51646580574) of everything at `681685a`, and only EXP-0018 is published from it. The other groups ran again because of what it found, or because it was cheap to have both. Where the arms are clearly apart, their order was the same in both, though the processors were not. It was not for EXP-P04, nor for 500 terminals against one. EXP-P03 ran once more by itself, when we knew why so many terminals took so long to start.

- **A lab that is said with a relative path** did not find patches, servers of MCP or its own folder from inside of a task. EXP-P14 did not run, and in EXP-P16 no run in a terminal was accepted. `lab-core` now makes the path whole.
- **`git worktree add` failed in 1 of 10 runs with eight at once**, because Git reads what another one has half made. `cc-disk` now tries again, and leaves no branch behind when it fails.
- **In our own terminal, each task took about a quarter of a second too much.** The first EXP-P25 said that tmux was 1.09x as fast as no multiplexer, and nothing explained it. Claude Code asks its terminal which one it is, and ours never answered. Then it waits 250 ms more when it leaves. Now ours answers, and EXP-P16 and P25 are from after that.
- **sccache would not compile anything in parts** in the first EXP-0058 and 0059, 20 of 20 times. If a variable asks for the parts, it refuses unless `SCCACHE_ALLOW_INCREMENTAL` lets it. Now there is an arm for each of the two ways to let it.
- **Nobody could share whole programs** in the first EXP-P22 to P24. `cc-remote` sends no link to a folder, and there was one that Git did not leave out. It does now, and the three ran again.
- **EXP-P02 had no number that decides**, because its probe gives several and the experiment did not say which. It says it now, and for `cc-bench` a run of a probe without that number is now a failure that says so.
- **EXP-0028 had `env` as "the program itself"**, and that starts two programs. It took longer than a shell. Now it is `true`.
- **EXP-P09 did not start**, for a name that two programs wanted for themselves.
- **EXP-P14 had its numbers of copies in a random order** in each block. Now `cc-bench` always begins with one and goes up, and stops when more of them get no more done, so whoever repeats it may not get to the largest ones.

## What is in here

For each experiment, `EXP-*.md` is what `cc-report` answers, `EXP-*.jsonl` has each run in a line (those of EXP-P14, P16 and P25 are compressed), and `EXP-*.samples.jsonl.gz` every sample of those that have more than one. The names of the machines are fingerprints. The two tables come from [`table.py`](../../.github/measure/table.py), which copies and works nothing out.

To do it again, start [`measure.yml`](../../.github/workflows/measure.yml) by hand, or push to a branch `try/NAME+measure`. It takes about two hours.
