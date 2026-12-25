## EXP-P24: Two programs as every day, made here or shared with another machine

Expected: In dev the code is a small part of the work, and the rest is always made here. So nobody waits less for a build of two programs, whatever they share.

### both, whole programs: reject

- yes: 10 blocks have runs that count
- not sure: accepted: 10 of 10 against 10 of 10 of the baseline. The difference is 0.0% (from -33.4% to 33.4%, at 97.5%), and it may be 5.0% worse. To show that takes about 96 runs of each arm, if both are equally good
- NO: \`wall\_ms\` is 0.98x (from 0.92x to 1.02x, at 97.5%) as good, which improves it by -2.2% (from -8.4% to 1.6%, at 97.5%). More than 5.0% was asked

### both, one library at a time: reject

- yes: 10 blocks have runs that count
- not sure: accepted: 10 of 10 against 10 of 10 of the baseline. The difference is 0.0% (from -33.4% to 33.4%, at 97.5%), and it may be 5.0% worse. To show that takes about 96 runs of each arm, if both are equally good
- NO: \`wall\_ms\` is 0.98x (from 0.95x to 1.05x, at 97.5%) as good, which improves it by -2.5% (from -5.5% to 4.5%, at 97.5%). More than 5.0% was asked

- there are 2 candidates, so each interval is at 97.50% for all of them together to be at 95%

### Arms, by wall\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| this machine | baseline | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 1m 07s \[1m 03s to 1m 09s\] | 10 of 20 runs | 10 of 100 runs | 0 |
| both, whole programs | candidate | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 1m 09s \[1m 06s to 1m 11s\] | 10 of 20 runs | 10 of 100 runs | 0 |
| both, one library at a time | candidate | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 1m 09s \[1m 04s to 1m 11s\] | 10 of 20 runs | 10 of 100 runs | 0 |

### How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| this machine | 1m 02s | 1m 09s | 4.65 s | 1.97 s | unknown | unknown | unknown | \~54.3/h | 10 accepted |
| both, whole programs | 1m 04s | 1m 12s | 4.59 s | 2.38 s | unknown | unknown | unknown | \~52.8/h | 10 accepted |
| both, one library at a time | 1m 03s | 1m 13s | 5.79 s | 2.18 s | unknown | unknown | unknown | \~53/h | 10 accepted |

### both, whole programs against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 10 of 10 | 10 of 10 | 1m 07s | 1m 09s | 0.98x \[0.92x to 1.02x\] |  |
| all, geometric mean | 10 of 10 | 10 of 10 |  |  | 0.98x \[0.92x to 1.02x\] |  |

### both, one library at a time against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 10 of 10 | 10 of 10 | 1m 07s | 1m 09s | 0.98x \[0.95x to 1.05x\] |  |
| all, geometric mean | 10 of 10 | 10 of 10 |  |  | 0.98x \[0.95x to 1.05x\] |  |

### How the machine was

| arm | processors, median | memory, median of the most | swap, median of the most | memory pressure, the worst | heat, the worst | temperature, the most |
|---|---:|---:|---:|---|---|---:|
| this machine | 48.6% | 1.69 GiB | 0 B | unknown | unknown | unknown |
| both, whole programs | 81.2% | 1.99 GiB | 0 B | unknown | unknown | unknown |
| both, one library at a time | 69.5% | 2.19 GiB | 0 B | unknown | unknown | unknown |

### Other metrics: medians of accepted runs

| metric | this machine | both, whole programs | both, one library at a time |
|---|---:|---:|---:|
| cpu\_ratio | 48.6% | 81.2% | 69.5% |
| machines\_lost | unknown | 0 | 0 |
| memory\_used\_bytes | 1.69 GiB | 1.99 GiB | 2.19 GiB |
| received\_bytes | unknown | 66.9 MiB | 199 MiB |
| sent\_bytes | unknown | 418 KiB | 9.58 MiB |
| swap\_used\_bytes | 0 B | 0 B | 0 B |
| way\_ms | unknown | 1.32 s | 8.78 s |

### Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 0 | both, one library at a time | the command | accepted | 1m 04s | r-20261225T070538-c9f008c2 |  |
| 0 | 1 | both, whole programs | the command | accepted | 1m 06s | r-20261225T070643-6d4de3b3 |  |
| 0 | 2 | this machine | the command | accepted | 1m 07s | r-20261225T070750-a5fc5409 |  |
| 1 | 3 | both, whole programs | the command | accepted | 1m 12s | r-20261225T070857-976507d9 |  |
| 1 | 4 | both, one library at a time | the command | accepted | 1m 13s | r-20261225T071010-f6e10de9 |  |
| 1 | 5 | this machine | the command | accepted | 1m 09s | r-20261225T071124-036605b5 |  |
| 2 | 6 | both, one library at a time | the command | accepted | 1m 10s | r-20261225T071234-d753b4e2 |  |
| 2 | 7 | both, whole programs | the command | accepted | 1m 11s | r-20261225T071345-88a3384a |  |
| 2 | 8 | this machine | the command | accepted | 1m 09s | r-20261225T071456-6e593b2f |  |
| 3 | 9 | both, one library at a time | the command | accepted | 1m 10s | r-20261225T071606-5ae78cf8 |  |
| 3 | 10 | both, whole programs | the command | accepted | 1m 11s | r-20261225T071717-5f9015a7 |  |
| 3 | 11 | this machine | the command | accepted | 1m 08s | r-20261225T071829-5fa648c1 |  |
| 4 | 12 | both, one library at a time | the command | accepted | 1m 09s | r-20261225T071938-cca26a24 |  |
| 4 | 13 | both, whole programs | the command | accepted | 1m 10s | r-20261225T072047-14067099 |  |
| 4 | 14 | this machine | the command | accepted | 1m 09s | r-20261225T072158-492c3954 |  |
| 5 | 15 | both, one library at a time | the command | accepted | 1m 11s | r-20261225T072307-6f9f2d4b |  |
| 5 | 16 | both, whole programs | the command | accepted | 1m 09s | r-20261225T072419-e432b390 |  |
| 5 | 17 | this machine | the command | accepted | 1m 07s | r-20261225T072529-db36fe0e |  |
| 6 | 18 | both, whole programs | the command | accepted | 1m 08s | r-20261225T072636-28b66366 |  |
| 6 | 19 | both, one library at a time | the command | accepted | 1m 06s | r-20261225T072746-9d6783f1 |  |
| 6 | 20 | this machine | the command | accepted | 1m 02s | r-20261225T072853-1ae42dca |  |
| 7 | 21 | both, whole programs | the command | accepted | 1m 06s | r-20261225T072955-ba1838eb |  |
| 7 | 22 | both, one library at a time | the command | accepted | 1m 08s | r-20261225T073102-9762f024 |  |
| 7 | 23 | this machine | the command | accepted | 1m 06s | r-20261225T073211-ba4670b8 |  |
| 8 | 24 | both, whole programs | the command | accepted | 1m 06s | r-20261225T073318-7eebd5c5 |  |
| 8 | 25 | both, one library at a time | the command | accepted | 1m 03s | r-20261225T073425-7b98f33e |  |
| 8 | 26 | this machine | the command | accepted | 1m 02s | r-20261225T073528-f09fd867 |  |
| 9 | 27 | both, one library at a time | the command | accepted | 1m 03s | r-20261225T073631-3e70a14d |  |
| 9 | 28 | both, whole programs | the command | accepted | 1m 04s | r-20261225T073735-ae57e04c |  |
| 9 | 29 | this machine | the command | accepted | 1m 03s | r-20261225T073840-e394eedc |  |

