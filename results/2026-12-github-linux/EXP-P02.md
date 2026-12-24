## EXP-P02: The light renderer, or everything as it comes

Expected: The renderer sends only what changed, so the terminal gets far fewer bytes. Working out what changed takes processor, and it can be more than what it saves.

### the light renderer: reject

- yes: 20 blocks have runs that count
- not sure: accepted: 20 of 20 against 20 of 20 of the baseline. The difference is 0.0% (from -16.1% to 16.1%, at 95.0%), and it may be 5.0% worse. To show that takes about 73 runs of each arm, if both are equally good
- NO: \`total\_ms\` is 0.65x (from 0.65x to 0.65x, at 95.0%) as good, which improves it by -53.9% (from -54.4% to -53.1%, at 95.0%). More than 5.0% was asked

### Arms, by total\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| as it comes | baseline | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 52.9 ms \[52.8 ms to 53 ms\] | 53.3 ms | 20 of 100 runs | 0 |
| the light renderer | candidate | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 81.5 ms \[81.2 ms to 81.7 ms\] | 83.4 ms | 20 of 100 runs | 0 |

### How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| as it comes | 52.6 ms | 53.4 ms | 0.247 ms | 0.111 ms | unknown | unknown | unknown | \~12/h | 20 accepted |
| the light renderer | 80.8 ms | 84.5 ms | 0.742 ms | 0.407 ms | unknown | unknown | unknown | \~12/h | 20 accepted |

### the light renderer against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 20 of 20 | 20 of 20 | 52.9 ms | 81.5 ms | 0.65x \[0.65x to 0.65x\] |  |
| all, geometric mean | 20 of 20 | 20 of 20 |  |  | 0.65x \[0.65x to 0.65x\] |  |

### Other metrics: medians of accepted runs

| metric | as it comes | the light renderer |
|---|---:|---:|
| bytes\_out | 4.77 MiB | 1.29 MiB |
| cpu\_ratio | 27.3% | 27.3% |
| memory\_used\_bytes | 1.03 GiB | 1.03 GiB |
| render\_ms | unknown | 65 ms |
| state\_bytes | 0 B | 451 KiB |
| swap\_used\_bytes | 0 B | 0 B |
| terminal\_ms | 52.9 ms | 16.5 ms |

### Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 0 | the light renderer | the command | accepted | 81.5 ms | r-20261224T200912-93df2c5f |  |
| 0 | 1 | as it comes | the command | accepted | 53.3 ms | r-20261224T200917-603e64ce |  |
| 1 | 2 | the light renderer | the command | accepted | 81.8 ms | r-20261224T200922-dff558f5 |  |
| 1 | 3 | as it comes | the command | accepted | 53 ms | r-20261224T200927-3f4d1240 |  |
| 2 | 4 | the light renderer | the command | accepted | 84.5 ms | r-20261224T200932-76ea08a7 |  |
| 2 | 5 | as it comes | the command | accepted | 52.9 ms | r-20261224T200937-1d7c7eca |  |
| 3 | 6 | the light renderer | the command | accepted | 83.4 ms | r-20261224T200942-4f88a24a |  |
| 3 | 7 | as it comes | the command | accepted | 53.4 ms | r-20261224T200947-d4256958 |  |
| 4 | 8 | the light renderer | the command | accepted | 80.8 ms | r-20261224T200952-e8d03112 |  |
| 4 | 9 | as it comes | the command | accepted | 52.7 ms | r-20261224T200957-0c768062 |  |
| 5 | 10 | the light renderer | the command | accepted | 81.5 ms | r-20261224T201002-2619e881 |  |
| 5 | 11 | as it comes | the command | accepted | 52.8 ms | r-20261224T201007-a9321637 |  |
| 6 | 12 | the light renderer | the command | accepted | 81.6 ms | r-20261224T201012-383c3c9c |  |
| 6 | 13 | as it comes | the command | accepted | 53 ms | r-20261224T201017-2089c39b |  |
| 7 | 14 | the light renderer | the command | accepted | 80.8 ms | r-20261224T201022-65d7ec7a |  |
| 7 | 15 | as it comes | the command | accepted | 53.2 ms | r-20261224T201027-003c5934 |  |
| 8 | 16 | the light renderer | the command | accepted | 81.2 ms | r-20261224T201032-9380d9fa |  |
| 8 | 17 | as it comes | the command | accepted | 53.2 ms | r-20261224T201037-6a246ed4 |  |
| 9 | 18 | the light renderer | the command | accepted | 81.6 ms | r-20261224T201042-4e1c4b64 |  |
| 9 | 19 | as it comes | the command | accepted | 52.9 ms | r-20261224T201047-21397035 |  |
| 10 | 20 | as it comes | the command | accepted | 52.8 ms | r-20261224T201053-81b90165 |  |
| 10 | 21 | the light renderer | the command | accepted | 80.8 ms | r-20261224T201058-c21707a0 |  |
| 11 | 22 | the light renderer | the command | accepted | 81.1 ms | r-20261224T201103-4e2f5841 |  |
| 11 | 23 | as it comes | the command | accepted | 52.8 ms | r-20261224T201108-2a0613c5 |  |
| 12 | 24 | as it comes | the command | accepted | 52.6 ms | r-20261224T201113-0d5cd85b |  |
| 12 | 25 | the light renderer | the command | accepted | 81.4 ms | r-20261224T201118-6a8d887f |  |
| 13 | 26 | as it comes | the command | accepted | 53 ms | r-20261224T201123-973a540b |  |
| 13 | 27 | the light renderer | the command | accepted | 82 ms | r-20261224T201128-9d8c6f6c |  |
| 14 | 28 | as it comes | the command | accepted | 53.2 ms | r-20261224T201133-a5b1b458 |  |
| 14 | 29 | the light renderer | the command | accepted | 80.8 ms | r-20261224T201138-d4c1c5a3 |  |
| 15 | 30 | as it comes | the command | accepted | 52.6 ms | r-20261224T201143-fd84ff66 |  |
| 15 | 31 | the light renderer | the command | accepted | 81.5 ms | r-20261224T201148-61054801 |  |
| 16 | 32 | the light renderer | the command | accepted | 83.3 ms | r-20261224T201153-71e9f192 |  |
| 16 | 33 | as it comes | the command | accepted | 52.9 ms | r-20261224T201158-6a0a1171 |  |
| 17 | 34 | the light renderer | the command | accepted | 80.8 ms | r-20261224T201203-6d9c3643 |  |
| 17 | 35 | as it comes | the command | accepted | 53.1 ms | r-20261224T201208-e9b86ed2 |  |
| 18 | 36 | the light renderer | the command | accepted | 81.2 ms | r-20261224T201213-50f6f78a |  |
| 18 | 37 | as it comes | the command | accepted | 52.9 ms | r-20261224T201218-9a82876d |  |
| 19 | 38 | the light renderer | the command | accepted | 82.9 ms | r-20261224T201223-bd10b65e |  |
| 19 | 39 | as it comes | the command | accepted | 52.8 ms | r-20261224T201228-ceb1a64e |  |

