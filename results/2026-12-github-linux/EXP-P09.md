## EXP-P09: Four builds at once, each on its own or with turns

Expected: Each Cargo starts as many compilers as there are processors. With one jobserver for all of them there are never more than that, so all of them should end sooner, or in the same time with less memory.

### with turns and one jobserver: not enough to tell

- yes: 8 blocks have runs that count
- not sure: accepted: 8 of 8 against 8 of 8 of the baseline. The difference is 0.0% (from -32.4% to 32.4%, at 95.0%), and it may be 5.0% worse. To show that takes about 73 runs of each arm, if both are equally good
- yes: \`wall\_ms\` is 1.13x (from 1.10x to 1.15x, at 95.0%) as good, which improves it by 11.4% (from 8.9% to 12.9%, at 95.0%). More than 5.0% was asked

### Arms, by wall\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| each on its own | baseline | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 40.2 s \[39.3 s to 40.7 s\] | 8 of 20 runs | 8 of 100 runs | 0 |
| with turns and one jobserver | candidate | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 35.6 s \[35.3 s to 36.1 s\] | 8 of 20 runs | 8 of 100 runs | 0 |

### How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| each on its own | 39 s | 41.3 s | 1.1 s | 562 ms | unknown | unknown | unknown | \~89.8/h | 8 accepted |
| with turns and one jobserver | 35.1 s | 36.8 s | 680 ms | 326 ms | unknown | unknown | unknown | \~101/h | 8 accepted |

### with turns and one jobserver against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 8 of 8 | 8 of 8 | 40.2 s | 35.6 s | 1.13x \[1.10x to 1.15x\] |  |
| all, geometric mean | 8 of 8 | 8 of 8 |  |  | 1.13x \[1.10x to 1.15x\] |  |

### Other metrics: medians of accepted runs

| metric | each on its own | with turns and one jobserver |
|---|---:|---:|
| copy\_wall\_ms | 40 s | 35.6 s |
| cpu\_all\_ms | 2m 39s | 2m 18s |
| cpu\_ratio | 98.6% | 98.7% |
| memory\_pressure\_worst | 0 | 0 |
| memory\_used\_bytes | 3.09 GiB | 3.08 GiB |
| queue\_ms | 0 ms | 0.028 ms |
| swap\_used\_bytes | 0 B | 0 B |

### Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 0 | with turns and one jobserver | the command | accepted | 36.8 s | r-20261224T202721-e604b9ca |  |
| 0 | 1 | each on its own | the command | accepted | 40 s | r-20261224T202840-275427a3 |  |
| 1 | 2 | with turns and one jobserver | the command | accepted | 36 s | r-20261224T202956-b67e9b05 |  |
| 1 | 3 | each on its own | the command | accepted | 39.3 s | r-20261224T203113-b9c27287 |  |
| 2 | 4 | with turns and one jobserver | the command | accepted | 35.3 s | r-20261224T203227-3c5fb2fe |  |
| 2 | 5 | each on its own | the command | accepted | 39.6 s | r-20261224T203343-5d90d7db |  |
| 3 | 6 | with turns and one jobserver | the command | accepted | 35.3 s | r-20261224T203458-3c6138ec |  |
| 3 | 7 | each on its own | the command | accepted | 39 s | r-20261224T203613-af21637e |  |
| 4 | 8 | with turns and one jobserver | the command | accepted | 35.1 s | r-20261224T203728-5a10a015 |  |
| 4 | 9 | each on its own | the command | accepted | 40.6 s | r-20261224T203843-cad20cd3 |  |
| 5 | 10 | with turns and one jobserver | the command | accepted | 36.1 s | r-20261224T204000-57656264 |  |
| 5 | 11 | each on its own | the command | accepted | 41.3 s | r-20261224T204117-a417571a |  |
| 6 | 12 | with turns and one jobserver | the command | accepted | 35.4 s | r-20261224T204236-8ebb5752 |  |
| 6 | 13 | each on its own | the command | accepted | 40.7 s | r-20261224T204352-ce7c9330 |  |
| 7 | 14 | with turns and one jobserver | the command | accepted | 35.8 s | r-20261224T204509-38c2830b |  |
| 7 | 15 | each on its own | the command | accepted | 40.4 s | r-20261224T204626-82cac3a2 |  |

