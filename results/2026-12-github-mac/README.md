# December 2026, virtual Macs of GitHub

On 24 December 2026 we asked each program of the lab what only a Mac can answer, and read what it said. **These are virtual machines, with three processors of an M1 that they share with others.** They show that a program works on a Mac, and say little about how fast a real one is. From one machine to the next the same thing took up to twice as long, so compare only what is of the same one, in the same column.

No model took part in any of this, and **nothing here is an "adopt"**.

## What it says

- **A clone of files on APFS takes no room.** A repository of 1,332 files was there again with 0 bytes more. A copy took 24.1 MiB, a worktree of Git 18.1 MiB, and one with a single folder 4.2 MiB.
- **The lowest priorities wait even when nobody else works.** What took 176 ms with the default one took from 160 ms to 2.36 s with `background`, and up to 9.14 s with `taskpolicy -b`. With all the processors busy it was not done after 30 s, and we stopped asking. So a build that is sent there so that it does not disturb may not end for a long time.
- **Being sure that something is written costs more than `fsync` says.** On a Mac it hands the data to the disk, and only `F_FULLFSYNC` makes the disk write what it still has in its own memory. That took from 8 to 13 times as long as writing without either, and `fsync` twice.
- **tmux takes the same output six or seven times slower** than no multiplexer, and Zellij 1.5 times. On Linux it was eight times, and Zellij nothing.
- **Our own light renderer loses with a whole session**, as on Linux: 74 ms in place of 44, and 104 in place of 81. With a long diff it takes three or four times as long. Of what we tried, only an animation was ready sooner through it on each machine.
- **The graphics processor loses with a search of text**, against a single processor too, and moving the text there makes it three or four times slower. This one is virtual, so ask yours: `cc-host probe gpu`.
- **Spotlight takes long to see new files.** After 20 seconds it had 1,284 and 2,530 of 3,000, and was still working.
- **GitHub does not take back its own TLS tickets**: none of 20. `cc-net` says that, and does not call it a fast connection.

## The terminals

Each one in a window of its own, three times, in an order that is drawn. That it has read something does not say that it has drawn it. Each number is the median of one machine, from the first to the last. A dash is one that was not there yet.

<!-- terminals -->
| Terminal | 5 MB of output read | Until its window reads | Memory after that | A question answered |
|---|---:|---:|---:|---:|
| Rio 0.5.32 | 77.6 ms · 105 ms | 590 ms · 483 ms | 43 MiB · 43.3 MiB | 0.2 ms · 0.19 ms |
| Ghostty 1.4.0 | 103 ms · 101 ms | 476 ms · 423 ms | 65.4 MiB · 71.3 MiB | 0.19 ms · 0.18 ms |
| Alacritty 0.17.0 | – · 122 ms | – · 546 ms | – · 72.4 MiB | – · 0.28 ms |
| Tern 0.0.1 | – · 68.7 ms | – · 162 ms | – · 43.4 MiB | – · 0.13 ms |
| Terminal of Apple 2.15 | 193 ms · 287 ms | 3.42 s · 4.5 s | 80.9 MiB · 82.4 MiB | 0.26 ms · 0.39 ms |
<!-- /terminals -->

## The rest

<!-- rest -->
| What | First | Second |
|---|---:|---:|
| A clone of a repository on APFS | 146 ms | 213 ms |
| A copy of it | 182 ms | 311 ms |
| A worktree of Git | 189 ms | 291 ms |
| A worktree with one folder | 128 ms | 189 ms |
| 1 worktree with its first `git status` | 436 ms | 568 ms |
| 2 worktrees at once | 510 ms | 762 ms |
| 4 worktrees at once | 957 ms | 1.14 s |
| 4 KiB written, without asking for more | 0.0635 ms | 0.116 ms |
| The same with `fsync` | 0.115 ms | 0.211 ms |
| The same with `F_FULLFSYNC` | 0.823 ms | 0.967 ms |
| New files that Spotlight has after 20 s, of 3,000 | 1,284 | 2,530 |
| The same work with the default priority, at rest | 137 ms | 176 ms |
| With `background`, at rest | 1.11 s | 312 ms |
| With `taskpolicy -b`, at rest | 1.42 s | 3.26 s |
| With the default priority, all processors busy | not asked | 248 ms |
| With `background`, all processors busy | not asked | timed out |
| Speed that is left after 45 s of work | 79.4% | 102% |
| 256 MiB searched by all processors | 42.2 GiB/s | 25.6 GiB/s |
| By one | 22.4 GiB/s | 15.5 GiB/s |
| By the graphics processor | 6.06 GiB/s | 6.01 GiB/s |
| By the graphics processor, with the copy to it | 1.88 GiB/s | 1.44 GiB/s |
| 5 MB of output without a multiplexer | 86.2 ms | 124 ms |
| Through Zellij | 131 ms | 195 ms |
| Through tmux | 595 ms | 714 ms |
| An animation, as it comes | 68.3 ms | 106 ms |
| An animation, through our renderer | 58.7 ms | 68.8 ms |
| A whole session, as it comes | 44.1 ms | 81.2 ms |
| A whole session, through our renderer | 74.1 ms | 104 ms |
| A long diff, as it comes | 79.3 ms | 110 ms |
| A long diff, through our renderer | 337 ms | 317 ms |
| A program without a shell | 2.04 ms | 3.43 ms |
| With dash | 2.38 ms | 4.1 ms |
| With bash | 2.6 ms | 4.16 ms |
| With zsh | 4.33 ms | 6.96 ms |
| With fish | 7.15 ms | 10.5 ms |
| With nushell | 12.4 ms | 17.5 ms |
| 100 terminals of ours at once, until all are ready | 414 ms | 560 ms |
| To github.com and back | 16.1 ms | 16.3 ms |
| A new TLS connection to index.crates.io | not asked | 4.51 ms |
| The same with a ticket of before | not asked | 2.58 ms |
<!-- /rest -->

## What it found wrong

Four faults of ours that no test on Linux could see. All of them are corrected:

- `cc-disk probe search` never knew whether Spotlight was on, because it asked about a folder and not about its volume.
- `cc-host probe qos` could take more than an hour, because on a busy Mac the lowest priorities hardly get a processor.
- `cc-host probe deep --with xctrace` found no program that was only in the PATH.
- `cc-term probe shells --interactive` took a shell for a failure if somebody's configuration ended with a condition that was not true.

## What a virtual Mac does not know

Efficiency cores, the temperature, what it draws, the power mode, how busy the graphics are, a battery, and the Neural Engine. The programs say `unknown`, and not zero. Those need [a real one, and a person](../../docs/mac.md#what-needs-a-real-mac-and-a-person).
