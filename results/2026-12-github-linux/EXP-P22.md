## EXP-P22: Two programs for release, made here or shared with another machine

Expected: With another machine as good as this one, the code of the libraries is shared, and that is more than half of the work. So the build is at least a tenth faster. If each machine makes a whole program, both make the libraries that the two share, and one waits for the other, so it gains less.

### both, whole programs: reject

- yes: 8 blocks have runs that count
- not sure: accepted: 8 of 8 against 8 of 8 of the baseline. The difference is 0.0% (from -38.6% to 38.6%, at 97.5%), and it may be 5.0% worse. To show that takes about 96 runs of each arm, if both are equally good
- NO: \`wall\_ms\` is 1.04x (from 1.02x to 1.05x, at 97.5%) as good, which improves it by 3.8% (from 2.3% to 4.5%, at 97.5%). More than 5.0% was asked

### both, one library at a time: not enough to tell

- yes: 8 blocks have runs that count
- not sure: accepted: 8 of 8 against 8 of 8 of the baseline. The difference is 0.0% (from -38.6% to 38.6%, at 97.5%), and it may be 5.0% worse. To show that takes about 96 runs of each arm, if both are equally good
- yes: \`wall\_ms\` is 1.19x (from 1.15x to 1.20x, at 97.5%) as good, which improves it by 16.1% (from 13.2% to 16.6%, at 97.5%). More than 5.0% was asked

- there are 2 candidates, so each interval is at 97.50% for all of them together to be at 95%

### Arms, by wall\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| this machine | baseline | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 2m 56s \[2m 53s to 2m 58s\] | 8 of 20 runs | 8 of 100 runs | 0 |
| both, whole programs | candidate | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 2m 50s \[2m 48s to 2m 51s\] | 8 of 20 runs | 8 of 100 runs | 0 |
| both, one library at a time | candidate | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 2m 28s \[2m 27s to 2m 30s\] | 8 of 20 runs | 8 of 100 runs | 0 |

### How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| this machine | 2m 53s | 3m 00s | 4.22 s | 2.21 s | unknown | unknown | unknown | \~20.5/h | 8 accepted |
| both, whole programs | 2m 47s | 2m 53s | 2.41 s | 1.4 s | unknown | unknown | unknown | \~21.2/h | 8 accepted |
| both, one library at a time | 2m 23s | 2m 35s | 2.49 s | 1.65 s | unknown | unknown | unknown | \~24.2/h | 8 accepted |

### both, whole programs against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 8 of 8 | 8 of 8 | 2m 56s | 2m 50s | 1.04x \[1.02x to 1.05x\] |  |
| all, geometric mean | 8 of 8 | 8 of 8 |  |  | 1.04x \[1.02x to 1.05x\] |  |

### both, one library at a time against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 8 of 8 | 8 of 8 | 2m 56s | 2m 28s | 1.19x \[1.15x to 1.20x\] |  |
| all, geometric mean | 8 of 8 | 8 of 8 |  |  | 1.19x \[1.15x to 1.20x\] |  |

### How the machine was

| arm | processors, median | memory, median of the most | swap, median of the most | memory pressure, the worst | heat, the worst | temperature, the most |
|---|---:|---:|---:|---|---|---:|
| this machine | 50.1% | 1.7 GiB | 0 B | unknown | unknown | unknown |
| both, whole programs | 80.9% | 2.06 GiB | 0 B | unknown | unknown | unknown |
| both, one library at a time | 83.7% | 2.63 GiB | 0 B | unknown | unknown | unknown |

### Other metrics: medians of accepted runs

| metric | this machine | both, whole programs | both, one library at a time |
|---|---:|---:|---:|
| cpu\_ratio | 50.1% | 80.9% | 83.7% |
| machines\_lost | unknown | 0 | 0 |
| memory\_used\_bytes | 1.7 GiB | 2.06 GiB | 2.63 GiB |
| received\_bytes | unknown | 19.9 MiB | 158 MiB |
| sent\_bytes | unknown | 418 KiB | 25.2 MiB |
| swap\_used\_bytes | 0 B | 0 B | 0 B |
| way\_ms | unknown | 857 ms | 28 s |

### Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 0 | both, one library at a time | the command | accepted | 2m 35s | r-20261225T055929-98049d6b |  |
| 0 | 1 | both, whole programs | the command | accepted | 2m 49s | r-20261225T060205-8a80553f |  |
| 0 | 2 | this machine | the command | accepted | 2m 53s | r-20261225T060455-5b9ba4f1 |  |
| 1 | 3 | both, whole programs | the command | accepted | 2m 47s | r-20261225T060748-caa88acc |  |
| 1 | 4 | both, one library at a time | the command | accepted | 2m 27s | r-20261225T061036-0fa9a4d2 |  |
| 1 | 5 | this machine | the command | accepted | 2m 53s | r-20261225T061303-c3d12dcb |  |
| 2 | 6 | both, one library at a time | the command | accepted | 2m 28s | r-20261225T061557-014ecdd1 |  |
| 2 | 7 | both, whole programs | the command | accepted | 2m 50s | r-20261225T061825-679fed6d |  |
| 2 | 8 | this machine | the command | accepted | 2m 56s | r-20261225T062116-c83afe7f |  |
| 3 | 9 | both, one library at a time | the command | accepted | 2m 28s | r-20261225T062413-ace86daa |  |
| 3 | 10 | both, whole programs | the command | accepted | 2m 50s | r-20261225T062642-5ca08c58 |  |
| 3 | 11 | this machine | the command | accepted | 2m 58s | r-20261225T062932-bc11301a |  |
| 4 | 12 | both, one library at a time | the command | accepted | 2m 28s | r-20261225T063230-86bed3c8 |  |
| 4 | 13 | both, whole programs | the command | accepted | 2m 53s | r-20261225T063459-b3d0a31d |  |
| 4 | 14 | this machine | the command | accepted | 2m 57s | r-20261225T063753-8df462e0 |  |
| 5 | 15 | both, one library at a time | the command | accepted | 2m 30s | r-20261225T064050-86b2e7cb |  |
| 5 | 16 | both, whole programs | the command | accepted | 2m 51s | r-20261225T064320-2d5cc372 |  |
| 5 | 17 | this machine | the command | accepted | 3m 00s | r-20261225T064613-9c37892d |  |
| 6 | 18 | both, whole programs | the command | accepted | 2m 51s | r-20261225T064913-30c45cfc |  |
| 6 | 19 | both, one library at a time | the command | accepted | 2m 30s | r-20261225T065205-d0947876 |  |
| 6 | 20 | this machine | the command | accepted | 2m 57s | r-20261225T065435-47a97aee |  |
| 7 | 21 | both, whole programs | the command | accepted | 2m 48s | r-20261225T065733-7ee4d3a5 |  |
| 7 | 22 | both, one library at a time | the command | accepted | 2m 23s | r-20261225T070021-8f0ef132 |  |
| 7 | 23 | this machine | the command | accepted | 2m 53s | r-20261225T070245-551c900f |  |

