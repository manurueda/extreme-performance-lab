# December 2026, virtual Macs of GitHub

On 24 December 2026 we asked each program of the lab what only a Mac can answer, three times, on three machines, and read what it said. A fourth one was asked only about many windows, and a fifth one, on 25 December, about the terminals again. **These are virtual machines, with three processors of an M1 that they share with others.** They show that a program works on a Mac, and say little about how fast a real one is. From one machine to the next the same thing took up to twice as long, so compare only what is of the same one, in the same column.

No model took part in any of this, and **nothing here is an "adopt"**.

## What it says

- **A clone of files on APFS takes no room.** A repository of 1,382 files was there again with 0 bytes more. A copy took 25.9 MiB, a worktree of Git 18.8 MiB, and one with a single folder 4.2 MiB.
- **The lowest priorities wait even when nobody else works.** What took 176 ms with the default one took from 160 ms to 2.36 s with `background`, and up to 9.14 s with `taskpolicy -b`. With all the processors busy it was not done after 30 s on either machine where we asked, and we stopped there. So a build that is sent there so that it does not disturb may not end for a long time.
- **Being sure that something is written costs more than `fsync` says.** On a Mac it hands the data to the disk, and only `F_FULLFSYNC` makes the disk write what it still has in its own memory. That took from 8 to 13 times as long as writing without either, and `fsync` twice.
- **tmux takes the same output about six times slower** than no multiplexer, and Zellij 1.5 times. On Linux it was eight times, and Zellij nothing.
- **Our own light renderer is only worth it in front of a slow terminal.** The Terminal of Apple read the same in 163 ms and not in 334, and the processors worked 0.59 s in all and not 1.22. Ghostty is faster without it: 94.9 ms, and 208 with it. In front of a terminal of ours that draws nothing it loses with a whole session, as on Linux, and with a long diff it takes three or four times as long.
- **The graphics processor loses with a search of text**, against a single processor too, and moving the text there makes it three or four times slower. This one is virtual, so ask yours: `cc-host probe gpu`.
- **Spotlight takes long to see new files.** After 20 seconds it had from 1,284 to 2,530 of 3,000, and was still working.
- **GitHub does not take back its own TLS tickets**: none of 20 on each machine. `cc-net` says that, and does not call it a fast connection.
- **Where all the windows are of one process, that one answers later.** With five windows that write, a question to Alacritty took 64.6 ms, and with ten the Terminal of Apple took 60.3 ms. Rio, Ghostty and Tern have a process for each window here and answered in about 0.1 ms, with more memory: 476 MiB for ten windows of Rio, and 141 MiB for ten of the Terminal of Apple. Somebody who opens several windows of Ghostty or Rio has one process too, so that is not what they would see.
- **A window that nobody sees takes the same output in about as long.** Ghostty is the one that saves most when its application is hidden: from 27 % to 45 % of its processor, on four machines. The others save less, or nothing.
- **A whole task of the real Claude Code works in the six terminals, in tmux and in Zellij**, with our own provider.
- **A key comes to the program in 1 to 3 ms** in the three terminals that we asked, and in 6 to 21 ms while the terminal has a lot to read.

## The terminals

Each one in a window of its own, three times, in an order that is drawn. That it has read something does not say that it has drawn it. Each number is the median of one machine, from the first to the last, which is the fifth. A dash is one that was not there yet, or that we could not measure.

<!-- terminals -->
| Terminal | 5 MB of output read | Until its window reads | Memory after that | A question answered |
|---|---:|---:|---:|---:|
| Rio 0.5.32 | 77.6 ms · 105 ms · 125 ms · 97.5 ms | 590 ms · 483 ms · 631 ms · 693 ms | 43 MiB · 43.3 MiB · 44.8 MiB · 49.6 MiB | 0.2 ms · 0.19 ms · 0.226 ms · 0.147 ms |
| Ghostty 1.4.0 | 103 ms · 101 ms · 106 ms · 95.5 ms | 476 ms · 423 ms · 775 ms · 756 ms | 65.4 MiB · 71.3 MiB · 66.9 MiB · 69.3 MiB | 0.19 ms · 0.18 ms · 0.198 ms · 0.157 ms |
| Alacritty 0.17.0 | – · 122 ms · 132 ms · 133 ms | – · 546 ms · 890 ms · 758 ms | – · 72.4 MiB · 72 MiB · 71.6 MiB | – · 0.28 ms · 1.58 ms · 0.336 ms |
| Tern 0.0.1 | – · 68.7 ms · 68.8 ms · 51 ms | – · 162 ms · 208 ms · 119 ms | – · 43.4 MiB · 43.8 MiB · 44.1 MiB | – · 0.13 ms · 0.129 ms · 0.087 ms |
| Stencil's Tern 1.0.4 | – · – · – · 130 ms | – · – · – · 1.98 s | – · – · – · 269 MiB | – · – · – · 0.156 ms |
| Terminal of Apple 2.15 | 193 ms · 287 ms · 395 ms · 310 ms | 3.42 s · 4.5 s · 5.66 s · 4.13 s | 80.9 MiB · 82.4 MiB · 83.6 MiB · 86.6 MiB | 0.26 ms · 0.39 ms · 0.443 ms · 0.274 ms |
<!-- /terminals -->

Our light renderer draws 60 times a second at most, so the terminal has less to do:

<!-- ways -->
| Terminal | 5 MB as it comes | Through our renderer | Processor of the terminal, as it comes | Through our renderer | Processor of our renderer |
|---|---:|---:|---:|---:|---:|
| Ghostty | 94.9 ms | 208 ms | 482 ms | 221 ms | 486 ms |
| Terminal of Apple | 334 ms | 163 ms | 1.22 s | 247 ms | 345 ms |
<!-- /ways -->

Several windows at once, all writing the same at the same moment. They lie on top of each other. Of ten windows of Ghostty one never came in 100 seconds, and we do not know why:

<!-- windows -->
| Terminal and windows | Until all are there | All together read, for each second | A question answered meanwhile | Memory of all | Processes |
|---|---:|---:|---:|---:|---:|
| Rio, 1 | 1.01 s | 87.9 MiB/s | 0.134 ms | 44.3 MiB | 1 |
| Rio, 5 | 1.96 s | 102 MiB/s | 0.097 ms | 221 MiB | 5 |
| Rio, 10 | 3.88 s | 85.5 MiB/s | 0.127 ms | 476 MiB | 10 |
| Ghostty, 1 | 669 ms | 47.5 MiB/s | 0.117 ms | 67.3 MiB | 1 |
| Ghostty, 5 | 2.09 s | 24.5 MiB/s | 0.098 ms | 299 MiB | 5 |
| Ghostty, 10 | it was too much | – | – | – | – |
| Alacritty, 1 | 1.59 s | 25.6 MiB/s | 2.77 ms | 72.3 MiB | 1 |
| Alacritty, 5 | 848 ms | 69.3 MiB/s | 64.6 ms | 286 MiB | 1 |
| Tern, 1 | 142 ms | 83 MiB/s | 0.095 ms | 46.3 MiB | 1 |
| Tern, 5 | 1.1 s | 57.5 MiB/s | 0.056 ms | 179 MiB | 5 |
| Tern, 10 | 2.83 s | 61.4 MiB/s | 0.071 ms | 397 MiB | 10 |
| Terminal of Apple, 1 | 5.56 s | 13.2 MiB/s | 0.349 ms | 91.8 MiB | 1 |
| Terminal of Apple, 5 | 4.28 s | 25.6 MiB/s | 6.62 ms | 111 MiB | 1 |
| Terminal of Apple, 10 | 4.2 s | 32.5 MiB/s | 60.3 ms | 141 MiB | 1 |
<!-- /windows -->

![Many windows of the Terminal of Apple on top of each other, with the invented output of a session](windows.jpg)

A key, from when the system has it until our program has it. That is not yet a letter that somebody sees:

<!-- keys -->
| Terminal | A key, at rest | While it reads |
|---|---:|---:|
| Ghostty | 2.38 ms | 12 ms |
| Alacritty | 1.32 ms | 6.34 ms |
| Terminal of Apple | 1.52 ms | 20.8 ms |
<!-- /keys -->

The same output in a window in front, and in one whose application is hidden, once each on the fifth machine:

<!-- seen -->
| Terminal | 5 MB read, in front | Hidden | Processor, in front | Hidden | A question answered, in front | Hidden |
|---|---:|---:|---:|---:|---:|---:|
| Rio | 120 ms | 85.3 ms | 339 ms | 241 ms | 0.15 ms | 0.236 ms |
| Ghostty | 85.8 ms | 59.7 ms | 467 ms | 310 ms | 0.18 ms | 0.173 ms |
| Alacritty | 115 ms | 123 ms | 548 ms | 418 ms | 2.44 ms | 0.177 ms |
| Tern | 55.9 ms | 76.4 ms | 231 ms | 224 ms | 0.148 ms | 0.138 ms |
| Stencil's Tern | 75.5 ms | 94 ms | 699 ms | 562 ms | 0.227 ms | 0.204 ms |
| Terminal of Apple | 263 ms | 281 ms | 927 ms | 1.03 s | 0.277 ms | 0.41 ms |
<!-- /seen -->

A whole task of the real Claude Code in each of them, and in tmux and Zellij, with [our own provider](../../crates/cc-sim) that answers at once ([EXP-P25](../../pieces/experiments/EXP-P25.toml)). Each one only did it once, so this says that it works there, and not which one is faster:

<!-- whole-task -->
| Where | The whole task | Processor of the terminal | Its memory |
|---|---:|---:|---:|
| A terminal of ours | 3.48 s | nothing draws it | nothing draws it |
| Alacritty 0.17.0 | 4.54 s | 299 ms | 39.7 MiB |
| Ghostty 1.4.0 | 3.99 s | 466 ms | 44.3 MiB |
| Rio 0.5.32 | 3.65 s | 195 ms | 33.4 MiB |
| Stencil's Tern 1.0.4 | 3.54 s | 227 ms | 243 MiB |
| Terminal of Apple 2.15 | 3.12 s | 461 ms | 78.1 MiB |
| Tern 0.0.1 | 2.71 s | 304 ms | 30.6 MiB |
| tmux 3.8a | 2.41 s | 11.1 ms | 5.19 MiB |
| Zellij 0.46.1 | 2.48 s | 187 ms | 42.1 MiB |
<!-- /whole-task -->

## The rest

<!-- rest -->
| What | First | Second | Third |
|---|---:|---:|---:|
| A clone of a repository on APFS | 146 ms | 213 ms | 240 ms |
| A copy of it | 182 ms | 311 ms | 520 ms |
| A worktree of Git | 189 ms | 291 ms | 343 ms |
| A worktree with one folder | 128 ms | 189 ms | 146 ms |
| 1 worktree with its first `git status` | 436 ms | 568 ms | 763 ms |
| 2 worktrees at once | 510 ms | 762 ms | 867 ms |
| 4 worktrees at once | 957 ms | 1.14 s | 1.41 s |
| 4 KiB written, without asking for more | 0.0635 ms | 0.116 ms | 0.124 ms |
| The same with `fsync` | 0.115 ms | 0.211 ms | 0.221 ms |
| The same with `F_FULLFSYNC` | 0.823 ms | 0.967 ms | 1.14 ms |
| New files that Spotlight has after 20 s, of 3,000 | 1,284 | 2,530 | 1,346 |
| The same work with the default priority, at rest | 137 ms | 176 ms | 167 ms |
| With `background`, at rest | 1.11 s | 312 ms | 427 ms |
| With `taskpolicy -b`, at rest | 1.42 s | 3.26 s | 206 ms |
| With the default priority, all processors busy | not asked | 248 ms | 181 ms |
| With `background`, all processors busy | not asked | timed out | timed out |
| Speed that is left after 45 s of work | 79.4% | 102% | 165% |
| 256 MiB searched by all processors | 42.2 GiB/s | 25.6 GiB/s | 31 GiB/s |
| By one | 22.4 GiB/s | 15.5 GiB/s | 20.1 GiB/s |
| By the graphics processor | 6.06 GiB/s | 6.01 GiB/s | 6.04 GiB/s |
| By the graphics processor, with the copy to it | 1.88 GiB/s | 1.44 GiB/s | 1.71 GiB/s |
| 5 MB of output without a multiplexer | 86.2 ms | 124 ms | 123 ms |
| Through Zellij | 131 ms | 195 ms | 178 ms |
| Through tmux | 595 ms | 714 ms | 704 ms |
| An animation, as it comes | 68.3 ms | 106 ms | 118 ms |
| An animation, through our renderer | 58.7 ms | 68.8 ms | 92.4 ms |
| A whole session, as it comes | 44.1 ms | 81.2 ms | 92.5 ms |
| A whole session, through our renderer | 74.1 ms | 104 ms | 109 ms |
| A long diff, as it comes | 79.3 ms | 110 ms | 125 ms |
| A long diff, through our renderer | 337 ms | 317 ms | 342 ms |
| A program without a shell | 2.04 ms | 3.43 ms | 2.29 ms |
| With dash | 2.38 ms | 4.1 ms | 2.79 ms |
| With bash | 2.6 ms | 4.16 ms | 2.77 ms |
| With zsh | 4.33 ms | 6.96 ms | 5.06 ms |
| With fish | 7.15 ms | 10.5 ms | 8.18 ms |
| With nushell | 12.4 ms | 17.5 ms | 14.6 ms |
| 100 terminals of ours at once, until all are ready | 414 ms | 560 ms | 541 ms |
| To github.com and back | 16.1 ms | 16.3 ms | 16.7 ms |
| A new TLS connection to index.crates.io | not asked | 4.51 ms | 4.65 ms |
| The same with a ticket of before | not asked | 2.58 ms | 2.49 ms |
<!-- /rest -->

## What it found wrong

Faults of ours that no test on Linux could see. All of them are corrected:

- `cc-disk probe search` never knew whether Spotlight was on, because it asked about a folder and not about its volume.
- `cc-host probe qos` could take more than an hour, because on a busy Mac the lowest priorities hardly get a processor.
- `cc-host probe deep --with xctrace` found no program that was only in the PATH.
- `cc-term probe terminals --windows` failed with Alacritty, which sometimes hangs up on a Mac when somebody asks it for one more window. Now it asks again.
- It started a copy of the Terminal of Apple for each window, and of five copies two ended with an error. Now there is one, with all the windows.
- `cc-term` took the answer of a terminal that leaves a number out for none. So nothing of the Tern of Stencil was measured at first.
- It opened that one each time with what it remembered of the last ones, that had not lasted. So every third window only offered to bring back the others. Now it begins from nothing each time, and twelve windows of twelve did their work. It also has no card of a first start on top of its window any more, and leaves no link to itself in the home of its owner.
- `cc-term probe shells --interactive` took a shell for a failure if somebody's configuration ended with a condition that was not true.

## What is in here

[`answers/`](answers) has what each program said on the third machine, on the fourth about many windows, and on the fifth about the terminals (`fifth-*`), as it came. `seen-1.txt` to `seen-3.txt` are of three machines more, where not everything was corrected yet. The tables come from [`mac-table.py`](../../.github/mac-table.py), which copies and works nothing out.

To do it again, start [`mac-look.yml`](../../.github/workflows/mac-look.yml) by hand, or push to a branch `try/NAME+look`. It takes about half an hour. It is what a person reads, and no test: [`mac.yml`](../../.github/workflows/mac.yml) runs those.

## What a virtual Mac does not know

Efficiency cores, the temperature, what it draws, the power mode, how busy the graphics are, a battery, and the Neural Engine. The programs say `unknown`, and not zero. Those need [a real one, and a person](../../docs/mac.md#what-needs-a-real-mac-and-a-person).
