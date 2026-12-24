## \[SIMULATED\] EXP-P21: Ten messages to a process that stays, or a new process for each one

> [!WARNING]
> SIMULATED: our own provider answered in the place of the model. This says nothing about the quality of the work or the speed of the model.

Expected: A new process has to start and read the conversation again before each message, which should be some tenths of a second each time, and more processor. A process that stays has more memory at the end.

### \[SIMULATED\] one that stays: not enough to tell

- yes: 10 blocks have runs that count
- not sure: accepted: 10 of 10 against 10 of 10 of the baseline. The difference is 0.0% (from -27.8% to 27.8%, at 95.0%), and it may be 5.0% worse. To show that takes about 73 runs of each arm, if both are equally good
- yes: \`piece\_first\_request\_ms\_p50\` is 15.94x (from 15.74x to 16.25x, at 95.0%) as good, which improves it by 93.7% (from 93.6% to 93.8%, at 95.0%). More than 5.0% was asked
- yes: an accepted task costs 1.00x (from 1.00x to 1.00x, at 95.0%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

### \[SIMULATED\] Arms, by piece\_first\_request\_ms\_p50

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| a new process for each | baseline | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 136 ms \[135 ms to 137 ms\] | 10 of 20 runs | 10 of 100 runs | 0 |
| one that stays | candidate | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 8.54 ms \[8.4 ms to 8.63 ms\] | 10 of 20 runs | 10 of 100 runs | 0 |

### \[SIMULATED\] How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| a new process for each | 135 ms | 138 ms | 1.18 ms | 0.665 ms | unknown | \$0.0418 | 105,450 | \~6/h | 10 accepted |
| one that stays | 8.11 ms | 8.65 ms | 0.204 ms | 0.1 ms | unknown | \$0.0418 | 105,450 | \~6/h | 10 accepted |

### \[SIMULATED\] one that stays against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 10 of 10 | 10 of 10 | 136 ms | 8.54 ms | 15.94x \[15.74x to 16.25x\] |  |
| all, geometric mean | 10 of 10 | 10 of 10 |  |  | 15.94x \[15.74x to 16.25x\] |  |

### \[SIMULATED\] How the machine was

| arm | processors, median | memory, median of the most | swap, median of the most | memory pressure, the worst | heat, the worst | temperature, the most |
|---|---:|---:|---:|---|---|---:|
| a new process for each | 34% | 1.04 GiB | 0 B | normal in all 10 | unknown | unknown |
| one that stays | 13.3% | 1.04 GiB | 0 B | normal in all 10 | unknown | unknown |

### \[SIMULATED\] Other metrics: medians of accepted runs

| metric | a new process for each | one that stays |
|---|---:|---:|
| agents | 0 | 0 |
| agents\_peak | 0 | 0 |
| cache\_read\_tokens | 102,000 | 102,000 |
| cache\_share | 97.1% | 97.1% |
| cache\_write\_tokens | 2,000 | 2,000 |
| claude\_cpu\_ms | 5.84 s | 1.55 s |
| cost\_usd | \$0.0418 | \$0.0418 |
| cpu\_ratio | 34% | 13.3% |
| input\_tokens | 1,100 | 1,100 |
| max\_rss\_bytes | 235 MiB | 227 MiB |
| memory\_pressure\_ratio | 0% | 0% |
| memory\_pressure\_worst | normal | normal |
| memory\_used\_bytes | 1.04 GiB | 1.04 GiB |
| output\_tokens | 350 | 350 |
| phase\_generation\_ms | 77.8 ms | 53.7 ms |
| phase\_hooks\_ms | 0 ms | 0 ms |
| phase\_mcp\_ms | 0 ms | 0 ms |
| phase\_tools\_ms | 2.96 s | 728 ms |
| phase\_waiting\_ms | 204 ms | 157 ms |
| piece\_rss\_bytes | 199 MiB | 200 MiB |
| piece\_tvc\_ms\_p50 | 483 ms | 93.8 ms |
| pieces\_accepted | 10 | 10 |
| processes | 10 | 1 |
| requests | 20 | 20 |
| requests\_failed | 0 | 0 |
| retries | 0 | 0 |
| sessions\_lost | 0 | 0 |
| swap\_used\_bytes | 0 B | 0 B |
| throttled | 0 | 0 |
| tps\_active | 2,761/s | 4,180/s |
| tps\_peak\_1s | unknown | 67/s (in 2 of 10) |
| ttft\_ms\_p50 | 8 ms | 8 ms |
| ttft\_ms\_p95 | 19 ms | 8.35 ms |

### \[SIMULATED\] Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 0 | one that stays | the command | accepted | 8.58 ms | r-20261224T234011-593316fc |  |
| 0 | 1 | a new process for each | the command | accepted | 136 ms | r-20261224T234021-b8cb3c7a |  |
| 1 | 2 | one that stays | the command | accepted | 8.42 ms | r-20261224T234036-03deebe4 |  |
| 1 | 3 | a new process for each | the command | accepted | 136 ms | r-20261224T234046-119086c3 |  |
| 2 | 4 | one that stays | the command | accepted | 8.44 ms | r-20261224T234100-310489e6 |  |
| 2 | 5 | a new process for each | the command | accepted | 137 ms | r-20261224T234110-41721c02 |  |
| 3 | 6 | one that stays | the command | accepted | 8.37 ms | r-20261224T234125-82251346 |  |
| 3 | 7 | a new process for each | the command | accepted | 138 ms | r-20261224T234135-3b220290 |  |
| 4 | 8 | one that stays | the command | accepted | 8.64 ms | r-20261224T234150-2049377d |  |
| 4 | 9 | a new process for each | the command | accepted | 137 ms | r-20261224T234200-88abfbb6 |  |
| 5 | 10 | one that stays | the command | accepted | 8.5 ms | r-20261224T234215-82e312c6 |  |
| 5 | 11 | a new process for each | the command | accepted | 135 ms | r-20261224T234225-4ba96b0a |  |
| 6 | 12 | one that stays | the command | accepted | 8.11 ms | r-20261224T234239-ca215475 |  |
| 6 | 13 | a new process for each | the command | accepted | 135 ms | r-20261224T234249-c19b49a8 |  |
| 7 | 14 | one that stays | the command | accepted | 8.61 ms | r-20261224T234304-aa3caf4e |  |
| 7 | 15 | a new process for each | the command | accepted | 136 ms | r-20261224T234314-a0cca840 |  |
| 8 | 16 | one that stays | the command | accepted | 8.63 ms | r-20261224T234329-976b3465 |  |
| 8 | 17 | a new process for each | the command | accepted | 135 ms | r-20261224T234339-75c9f1b6 |  |
| 9 | 18 | one that stays | the command | accepted | 8.65 ms | r-20261224T234353-1762a95b |  |
| 9 | 19 | a new process for each | the command | accepted | 136 ms | r-20261224T234404-190e0312 |  |

