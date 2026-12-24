## EXP-P06: Worktrees, one alone or several at once

Expected: Several worktrees that are made at once share the disk and the locks of Git, so all of them should be there before they would be one after another, and each one later than alone.

### two at once: reject

- yes: 10 blocks have runs that count
- not sure: accepted: 10 of 10 against 10 of 10 of the baseline. The difference is 0.0% (from -36.4% to 36.4%, at 98.3%), and it may be 5.0% worse. To show that takes about 109 runs of each arm, if both are equally good
- NO: \`whole\_ms\` is 0.72x (from 0.70x to 0.77x, at 98.3%) as good, which improves it by -39.3% (from -43.5% to -29.7%, at 98.3%). More than 5.0% was asked

### four at once: reject

- yes: 10 blocks have runs that count
- not sure: accepted: 10 of 10 against 10 of 10 of the baseline. The difference is 0.0% (from -36.4% to 36.4%, at 98.3%), and it may be 5.0% worse. To show that takes about 109 runs of each arm, if both are equally good
- NO: \`whole\_ms\` is 0.30x (from 0.29x to 0.31x, at 98.3%) as good, which improves it by -231.7% (from -240.6% to -221.7%, at 98.3%). More than 5.0% was asked

### eight at once: reject

- yes: 10 blocks have runs that count
- not sure: accepted: 10 of 10 against 10 of 10 of the baseline. The difference is 0.0% (from -36.4% to 36.4%, at 98.3%), and it may be 5.0% worse. To show that takes about 109 runs of each arm, if both are equally good
- NO: \`whole\_ms\` is 0.14x (from 0.13x to 0.14x, at 98.3%) as good, which improves it by -634.0% (from -649.3% to -614.4%, at 98.3%). More than 5.0% was asked

- there are 3 candidates, so each interval is at 98.33% for all of them together to be at 95%

### Arms, by whole\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| one | baseline | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 431 ms \[423 ms to 438 ms\] | 10 of 20 runs | 10 of 100 runs | 0 |
| two at once | candidate | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 601 ms \[566 ms to 612 ms\] | 10 of 20 runs | 10 of 100 runs | 0 |
| four at once | candidate | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 1.43 s \[1.4 s to 1.45 s\] | 10 of 20 runs | 10 of 100 runs | 0 |
| eight at once | candidate | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 3.17 s \[3.13 s to 3.19 s\] | 10 of 20 runs | 10 of 100 runs | 0 |

### How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| one | 413 ms | 454 ms | 11.9 ms | 6.47 ms | unknown | unknown | unknown | \~6/h | 10 accepted |
| two at once | 534 ms | 642 ms | 33 ms | 12.5 ms | unknown | unknown | unknown | \~6/h | 10 accepted |
| four at once | 1.39 s | 1.52 s | 50 ms | 26.8 ms | unknown | unknown | unknown | \~6/h | 10 accepted |
| eight at once | 3.09 s | 3.22 s | 53.6 ms | 29.2 ms | unknown | unknown | unknown | \~6/h | 10 accepted |

### two at once against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 10 of 10 | 10 of 10 | 431 ms | 601 ms | 0.72x \[0.70x to 0.77x\] |  |
| all, geometric mean | 10 of 10 | 10 of 10 |  |  | 0.72x \[0.70x to 0.77x\] |  |

### four at once against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 10 of 10 | 10 of 10 | 431 ms | 1.43 s | 0.30x \[0.29x to 0.31x\] |  |
| all, geometric mean | 10 of 10 | 10 of 10 |  |  | 0.30x \[0.29x to 0.31x\] |  |

### eight at once against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 10 of 10 | 10 of 10 | 431 ms | 3.17 s | 0.14x \[0.13x to 0.14x\] |  |
| all, geometric mean | 10 of 10 | 10 of 10 |  |  | 0.14x \[0.13x to 0.14x\] |  |

### Other metrics: medians of accepted runs

| metric | one | two at once | four at once | eight at once |
|---|---:|---:|---:|---:|
| checkout\_ms | 197 ms | 279 ms | 689 ms | 1.55 s |
| cpu\_ratio | unknown | unknown | 75.4% | 57.5% |
| create\_ms | 1.9 ms | 2 ms | 3.05 ms | 7.13 ms |
| memory\_used\_bytes | unknown | unknown | 1.12 GiB | 1.2 GiB |
| remove\_ms | 131 ms | 211 ms | 586 ms | 1.35 s |
| status\_ms | 101 ms | 110 ms | 134 ms | 218 ms |
| swap\_used\_bytes | unknown | unknown | 0 B | 0 B |

### Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 4 | eight at once | the command | accepted | 3.13 s | r-20261224T205257-6e7de06d |  |
| 0 | 5 | two at once | the command | accepted | 553 ms | r-20261224T205301-d8605ba7 |  |
| 0 | 6 | four at once | the command | accepted | 1.39 s | r-20261224T205302-28bd6d87 |  |
| 0 | 7 | one | the command | accepted | 425 ms | r-20261224T205304-ee70a1ef |  |
| 1 | 8 | four at once | the command | accepted | 1.44 s | r-20261224T205305-c4cbd3a8 |  |
| 1 | 9 | one | the command | accepted | 420 ms | r-20261224T205306-e292c23f |  |
| 1 | 10 | eight at once | the command | accepted | 3.1 s | r-20261224T205307-dca267fe |  |
| 1 | 11 | two at once | the command | accepted | 601 ms | r-20261224T205310-1813c814 |  |
| 2 | 12 | eight at once | the command | accepted | 3.17 s | r-20261224T205312-6374e228 |  |
| 2 | 13 | two at once | the command | accepted | 601 ms | r-20261224T205315-fa3e3dca |  |
| 2 | 14 | four at once | the command | accepted | 1.52 s | r-20261224T205316-79860cf4 |  |
| 2 | 15 | one | the command | accepted | 454 ms | r-20261224T205318-37719d48 |  |
| 3 | 16 | eight at once | the command | accepted | 3.22 s | r-20261224T205319-a859b948 |  |
| 3 | 17 | two at once | the command | accepted | 642 ms | r-20261224T205323-7724f448 |  |
| 3 | 18 | four at once | the command | accepted | 1.45 s | r-20261224T205323-a0241884 |  |
| 3 | 19 | one | the command | accepted | 428 ms | r-20261224T205325-ea651732 |  |
| 4 | 20 | one | the command | accepted | 434 ms | r-20261224T205326-48bfff05 |  |
| 4 | 21 | four at once | the command | accepted | 1.39 s | r-20261224T205327-089233e4 |  |
| 4 | 22 | eight at once | the command | accepted | 3.18 s | r-20261224T205328-6781b164 |  |
| 4 | 23 | two at once | the command | accepted | 605 ms | r-20261224T205332-7228027c |  |
| 5 | 24 | two at once | the command | accepted | 619 ms | r-20261224T205333-79a4b96a |  |
| 5 | 25 | eight at once | the command | accepted | 3.14 s | r-20261224T205334-c94d37ef |  |
| 5 | 26 | four at once | the command | accepted | 1.43 s | r-20261224T205338-2667c006 |  |
| 5 | 27 | one | the command | accepted | 438 ms | r-20261224T205340-fdac81c4 |  |
| 6 | 28 | four at once | the command | accepted | 1.4 s | r-20261224T205341-7e05d13f |  |
| 6 | 29 | eight at once | the command | accepted | 3.19 s | r-20261224T205342-4277c0c0 |  |
| 6 | 30 | one | the command | accepted | 426 ms | r-20261224T205346-5d519f59 |  |
| 6 | 31 | two at once | the command | accepted | 566 ms | r-20261224T205347-59aebd17 |  |
| 7 | 32 | two at once | the command | accepted | 534 ms | r-20261224T205348-a4f25371 |  |
| 7 | 33 | four at once | the command | accepted | 1.43 s | r-20261224T205349-5c11def7 |  |
| 7 | 34 | eight at once | the command | accepted | 3.2 s | r-20261224T205351-7c8cf021 |  |
| 7 | 35 | one | the command | accepted | 435 ms | r-20261224T205354-52eee52b |  |
| 8 | 36 | four at once | the command | accepted | 1.4 s | r-20261224T205355-15f16b4e |  |
| 8 | 37 | eight at once | the command | accepted | 3.17 s | r-20261224T205357-6cfcb5f8 |  |
| 8 | 38 | two at once | the command | accepted | 608 ms | r-20261224T205400-ebb5c2b7 |  |
| 8 | 39 | one | the command | accepted | 413 ms | r-20261224T205401-41393498 |  |
| 9 | 40 | eight at once | the command | accepted | 3.09 s | r-20261224T205402-e25db165 |  |
| 9 | 41 | one | the command | accepted | 440 ms | r-20261224T205405-bff6f289 |  |
| 9 | 42 | four at once | the command | accepted | 1.45 s | r-20261224T205406-eecbc726 |  |
| 9 | 43 | two at once | the command | accepted | 599 ms | r-20261224T205408-4b4d7421 |  |

