## EXP-P23: Two programs with LTO, made here or shared with another machine

Expected: With LTO most of the code is made again when a program is linked, and this machine links all of them if only libraries are shared. So that gives little, and whole programs give more.

### both, whole programs: not enough to tell

- yes: 8 blocks have runs that count
- not sure: accepted: 8 of 8 against 8 of 8 of the baseline. The difference is 0.0% (from -38.6% to 38.6%, at 97.5%), and it may be 5.0% worse. To show that takes about 96 runs of each arm, if both are equally good
- yes: \`wall\_ms\` is 1.11x (from 1.10x to 1.12x, at 97.5%) as good, which improves it by 9.8% (from 9.5% to 10.7%, at 97.5%). More than 5.0% was asked

### both, one library at a time: not enough to tell

- yes: 8 blocks have runs that count
- not sure: accepted: 8 of 8 against 8 of 8 of the baseline. The difference is 0.0% (from -38.6% to 38.6%, at 97.5%), and it may be 5.0% worse. To show that takes about 96 runs of each arm, if both are equally good
- yes: \`wall\_ms\` is 1.10x (from 1.09x to 1.13x, at 97.5%) as good, which improves it by 9.2% (from 8.1% to 11.3%, at 97.5%). More than 5.0% was asked

- there are 2 candidates, so each interval is at 97.50% for all of them together to be at 95%

### Arms, by wall\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| this machine | baseline | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 3m 11s \[3m 10s to 3m 15s\] | 8 of 20 runs | 8 of 100 runs | 0 |
| both, whole programs | candidate | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 2m 52s \[2m 51s to 2m 55s\] | 8 of 20 runs | 8 of 100 runs | 0 |
| both, one library at a time | candidate | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 2m 53s \[2m 52s to 2m 55s\] | 8 of 20 runs | 8 of 100 runs | 0 |

### How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| this machine | 3m 08s | 3m 20s | 2.09 s | 623 ms | unknown | unknown | unknown | \~18.8/h | 8 accepted |
| both, whole programs | 2m 50s | 2m 57s | 1.98 s | 1.09 s | unknown | unknown | unknown | \~20.9/h | 8 accepted |
| both, one library at a time | 2m 51s | 2m 59s | 1.68 s | 1.02 s | unknown | unknown | unknown | \~20.7/h | 8 accepted |

### both, whole programs against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 8 of 8 | 8 of 8 | 3m 11s | 2m 52s | 1.11x \[1.10x to 1.12x\] |  |
| all, geometric mean | 8 of 8 | 8 of 8 |  |  | 1.11x \[1.10x to 1.12x\] |  |

### both, one library at a time against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 8 of 8 | 8 of 8 | 3m 11s | 2m 53s | 1.10x \[1.09x to 1.13x\] |  |
| all, geometric mean | 8 of 8 | 8 of 8 |  |  | 1.10x \[1.09x to 1.13x\] |  |

### How the machine was

| arm | processors, median | memory, median of the most | swap, median of the most | memory pressure, the worst | heat, the worst | temperature, the most |
|---|---:|---:|---:|---|---|---:|
| this machine | 50.3% | 2.07 GiB | 0 B | unknown | unknown | unknown |
| both, whole programs | 75.6% | 2.28 GiB | 0 B | unknown | unknown | unknown |
| both, one library at a time | 70.2% | 3.1 GiB | 0 B | unknown | unknown | unknown |

### Other metrics: medians of accepted runs

| metric | this machine | both, whole programs | both, one library at a time |
|---|---:|---:|---:|
| cpu\_ratio | 50.3% | 75.6% | 70.2% |
| machines\_lost | unknown | 0 | 0 |
| memory\_used\_bytes | 2.07 GiB | 2.28 GiB | 3.1 GiB |
| received\_bytes | unknown | 8.38 MiB | 183 MiB |
| sent\_bytes | unknown | 418 KiB | 29.7 MiB |
| swap\_used\_bytes | 0 B | 0 B | 0 B |
| way\_ms | unknown | 520 ms | 17.7 s |

### Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 0 | both, one library at a time | the command | accepted | 2m 55s | r-20261225T060621-9dbd7505 |  |
| 0 | 1 | both, whole programs | the command | accepted | 2m 51s | r-20261225T060916-a8dcd45b |  |
| 0 | 2 | this machine | the command | accepted | 3m 08s | r-20261225T061207-7b8f376c |  |
| 1 | 3 | both, whole programs | the command | accepted | 2m 52s | r-20261225T061516-1433319d |  |
| 1 | 4 | both, one library at a time | the command | accepted | 2m 54s | r-20261225T061808-7d596107 |  |
| 1 | 5 | this machine | the command | accepted | 3m 10s | r-20261225T062102-ad6989a7 |  |
| 2 | 6 | both, one library at a time | the command | accepted | 2m 53s | r-20261225T062412-796d3095 |  |
| 2 | 7 | both, whole programs | the command | accepted | 2m 55s | r-20261225T062705-043ed7e0 |  |
| 2 | 8 | this machine | the command | accepted | 3m 15s | r-20261225T063000-d4695279 |  |
| 3 | 9 | both, one library at a time | the command | accepted | 2m 53s | r-20261225T063315-0c25f0dc |  |
| 3 | 10 | both, whole programs | the command | accepted | 2m 52s | r-20261225T063608-b2814b23 |  |
| 3 | 11 | this machine | the command | accepted | 3m 11s | r-20261225T063900-48054cc2 |  |
| 4 | 12 | both, one library at a time | the command | accepted | 2m 54s | r-20261225T064212-75c86e34 |  |
| 4 | 13 | both, whole programs | the command | accepted | 2m 51s | r-20261225T064505-15ee0fba |  |
| 4 | 14 | this machine | the command | accepted | 3m 10s | r-20261225T064757-125146e0 |  |
| 5 | 15 | both, one library at a time | the command | accepted | 2m 52s | r-20261225T065107-7a9f7b0d |  |
| 5 | 16 | both, whole programs | the command | accepted | 2m 50s | r-20261225T065359-adff7f30 |  |
| 5 | 17 | this machine | the command | accepted | 3m 11s | r-20261225T065648-5ac95056 |  |
| 6 | 18 | both, whole programs | the command | accepted | 2m 52s | r-20261225T065959-2febc98e |  |
| 6 | 19 | both, one library at a time | the command | accepted | 2m 51s | r-20261225T070251-04448f3e |  |
| 6 | 20 | this machine | the command | accepted | 3m 11s | r-20261225T070542-2df4d8ed |  |
| 7 | 21 | both, whole programs | the command | accepted | 2m 57s | r-20261225T070853-626553d0 |  |
| 7 | 22 | both, one library at a time | the command | accepted | 2m 59s | r-20261225T071150-4583cab8 |  |
| 7 | 23 | this machine | the command | accepted | 3m 20s | r-20261225T071450-e8f86cbb |  |

