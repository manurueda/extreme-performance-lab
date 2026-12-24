## EXP-B08: Compiling Rust

Expected: A build from nothing is limited by the crates that wait for each other, so half of the processors should take much less than double the time.

### 4 jobs: reject

- yes: 10 blocks have runs that count
- not sure: accepted: 10 of 10 against 10 of 10 of the baseline. The difference is 0.0% (from -27.8% to 27.8%, at 95.0%), and it may be 5.0% worse. To show that takes about 73 runs of each arm, if both are equally good
- NO: \`wall\_ms\` is 1.01x (from 1.00x to 1.02x, at 95.0%) as good, which improves it by 1.4% (from -0.2% to 1.8%, at 95.0%). More than 5.0% was asked

### Arms, by wall\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| as many as processors | baseline | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 10.8 s \[10.6 s to 10.9 s\] | 10 of 20 runs | 10 of 100 runs | 0 |
| 4 jobs | candidate | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 10.7 s \[10.6 s to 10.8 s\] | 10 of 20 runs | 10 of 100 runs | 0 |

### How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| as many as processors | 10.1 s | 11 s | 113 ms | 46 ms | unknown | unknown | unknown | \~335/h | 10 accepted |
| 4 jobs | 10.5 s | 11 s | 177 ms | 79.6 ms | unknown | unknown | unknown | \~336/h | 10 accepted |

### 4 jobs against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 10 of 10 | 10 of 10 | 10.8 s | 10.7 s | 1.01x \[1.00x to 1.02x\] |  |
| all, geometric mean | 10 of 10 | 10 of 10 |  |  | 1.01x \[1.00x to 1.02x\] |  |

### Other metrics: medians of accepted runs

| metric | as many as processors | 4 jobs |
|---|---:|---:|
| cpu\_ratio | 76.8% | 77.4% |
| max\_rss\_bytes | 541 MiB | 541 MiB |
| memory\_used\_bytes | 1.73 GiB | 1.87 GiB |
| swap\_used\_bytes | 0 B | 0 B |
| system\_ms | 3.95 s | 3.98 s |
| user\_ms | 29.4 s | 29.2 s |

### Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 0 | 4 jobs | the command | accepted | 11 s | r-20261224T200923-a220aa02 |  |
| 0 | 1 | as many as processors | the command | accepted | 10.8 s | r-20261224T200944-b70a36b6 |  |
| 1 | 2 | 4 jobs | the command | accepted | 10.7 s | r-20261224T201005-cc8535df |  |
| 1 | 3 | as many as processors | the command | accepted | 10.8 s | r-20261224T201026-185d27dd |  |
| 2 | 4 | 4 jobs | the command | accepted | 10.6 s | r-20261224T201047-56f9d8fa |  |
| 2 | 5 | as many as processors | the command | accepted | 10.8 s | r-20261224T201108-8d25aace |  |
| 3 | 6 | 4 jobs | the command | accepted | 10.5 s | r-20261224T201128-7958a477 |  |
| 3 | 7 | as many as processors | the command | accepted | 10.7 s | r-20261224T201149-f221a9ac |  |
| 4 | 8 | 4 jobs | the command | accepted | 10.6 s | r-20261224T201210-19e7240d |  |
| 4 | 9 | as many as processors | the command | accepted | 10.1 s | r-20261224T201230-44abeeb3 |  |
| 5 | 10 | 4 jobs | the command | accepted | 10.6 s | r-20261224T201250-ec4107d2 |  |
| 5 | 11 | as many as processors | the command | accepted | 10.5 s | r-20261224T201311-64460f29 |  |
| 6 | 12 | 4 jobs | the command | accepted | 10.8 s | r-20261224T201332-cdba4d98 |  |
| 6 | 13 | as many as processors | the command | accepted | 11 s | r-20261224T201352-35d91a8c |  |
| 7 | 14 | 4 jobs | the command | accepted | 10.7 s | r-20261224T201414-2de61924 |  |
| 7 | 15 | as many as processors | the command | accepted | 10.8 s | r-20261224T201434-2771bd01 |  |
| 8 | 16 | 4 jobs | the command | accepted | 10.9 s | r-20261224T201455-862e1b47 |  |
| 8 | 17 | as many as processors | the command | accepted | 10.9 s | r-20261224T201516-2762fe39 |  |
| 9 | 18 | 4 jobs | the command | accepted | 10.8 s | r-20261224T201537-f0d26c01 |  |
| 9 | 19 | as many as processors | the command | accepted | 10.9 s | r-20261224T201558-40690b5b |  |

