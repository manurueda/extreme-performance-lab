## EXP-P01: The same output without a multiplexer, in tmux and in Zellij

Expected: A multiplexer reads everything, keeps a screen of its own and writes it again, so it should take longer than nothing. When nobody looks it has less to do.

### tmux: reject

- yes: 8 blocks have runs that count
- not sure: accepted: 8 of 8 against 8 of 8 of the baseline. The difference is 0.0% (from -43.8% to 43.8%, at 98.8%), and it may be 5.0% worse. To show that takes about 119 runs of each arm, if both are equally good
- NO: \`drain\_ms\` is 0.13x (from 0.13x to 0.13x, at 98.8%) as good, which improves it by -669.6% (from -684.9% to -659.4%, at 98.8%). More than 5.0% was asked

### tmux, hidden: reject

- yes: 8 blocks have runs that count
- not sure: accepted: 8 of 8 against 8 of 8 of the baseline. The difference is 0.0% (from -43.8% to 43.8%, at 98.8%), and it may be 5.0% worse. To show that takes about 119 runs of each arm, if both are equally good
- NO: \`drain\_ms\` is 0.16x (from 0.16x to 0.16x, at 98.8%) as good, which improves it by -523.4% (from -538.7% to -515.6%, at 98.8%). More than 5.0% was asked

### Zellij: reject

- yes: 8 blocks have runs that count
- not sure: accepted: 8 of 8 against 8 of 8 of the baseline. The difference is 0.0% (from -43.8% to 43.8%, at 98.8%), and it may be 5.0% worse. To show that takes about 119 runs of each arm, if both are equally good
- NO: \`drain\_ms\` is 0.97x (from 0.94x to 0.98x, at 98.8%) as good, which improves it by -3.0% (from -6.2% to -1.8%, at 98.8%). More than 5.0% was asked

### Zellij, hidden: reject

- yes: 8 blocks have runs that count
- not sure: accepted: 8 of 8 against 8 of 8 of the baseline. The difference is 0.0% (from -43.8% to 43.8%, at 98.8%), and it may be 5.0% worse. To show that takes about 119 runs of each arm, if both are equally good
- NO: \`drain\_ms\` is 0.89x (from 0.87x to 0.91x, at 98.8%) as good, which improves it by -12.5% (from -15.6% to -9.6%, at 98.8%). More than 5.0% was asked

- there are 4 candidates, so each interval is at 98.75% for all of them together to be at 95%

### Arms, by drain\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| without one | baseline | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 55.4 ms \[55.3 ms to 55.6 ms\] | 8 of 20 runs | 8 of 100 runs | 0 |
| tmux | candidate | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 427 ms \[426 ms to 430 ms\] | 8 of 20 runs | 8 of 100 runs | 0 |
| tmux, hidden | candidate | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 346 ms \[344 ms to 347 ms\] | 8 of 20 runs | 8 of 100 runs | 0 |
| Zellij | candidate | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 57.1 ms \[56.7 ms to 57.7 ms\] | 8 of 20 runs | 8 of 100 runs | 0 |
| Zellij, hidden | candidate | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 62.4 ms \[61.5 ms to 62.8 ms\] | 8 of 20 runs | 8 of 100 runs | 0 |

### How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| without one | 53.1 ms | 56.8 ms | 0.26 ms | 0.143 ms | unknown | unknown | unknown | \~12/h | 8 accepted |
| tmux | 424 ms | 437 ms | 1.57 ms | 0.486 ms | unknown | unknown | unknown | \~12/h | 8 accepted |
| tmux, hidden | 343 ms | 359 ms | 2.09 ms | 1.31 ms | unknown | unknown | unknown | \~12/h | 8 accepted |
| Zellij | 56.4 ms | 58.3 ms | 0.74 ms | 0.379 ms | unknown | unknown | unknown | \~12/h | 8 accepted |
| Zellij, hidden | 61 ms | 63.3 ms | 0.948 ms | 0.491 ms | unknown | unknown | unknown | \~12/h | 8 accepted |

### tmux against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 8 of 8 | 8 of 8 | 55.4 ms | 427 ms | 0.13x \[0.13x to 0.13x\] |  |
| all, geometric mean | 8 of 8 | 8 of 8 |  |  | 0.13x \[0.13x to 0.13x\] |  |

### tmux, hidden against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 8 of 8 | 8 of 8 | 55.4 ms | 346 ms | 0.16x \[0.16x to 0.16x\] |  |
| all, geometric mean | 8 of 8 | 8 of 8 |  |  | 0.16x \[0.16x to 0.16x\] |  |

### Zellij against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 8 of 8 | 8 of 8 | 55.4 ms | 57.1 ms | 0.97x \[0.94x to 0.98x\] |  |
| all, geometric mean | 8 of 8 | 8 of 8 |  |  | 0.97x \[0.94x to 0.98x\] |  |

### Zellij, hidden against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 8 of 8 | 8 of 8 | 55.4 ms | 62.4 ms | 0.89x \[0.87x to 0.91x\] |  |
| all, geometric mean | 8 of 8 | 8 of 8 |  |  | 0.89x \[0.87x to 0.91x\] |  |

### Other metrics: medians of accepted runs

| metric | without one | tmux | tmux, hidden | Zellij | Zellij, hidden |
|---|---:|---:|---:|---:|---:|
| cpu\_ratio | 12.4% | 12.6% | 12.5% | 12.6% | 12.5% |
| memory\_used\_bytes | 1.01 GiB | 1.02 GiB | 1.02 GiB | 1.02 GiB | 1.02 GiB |
| mux\_cpu\_ms | unknown | 1.28 s | 1.03 s | 260 ms | 275 ms |
| mux\_memory\_bytes | unknown | 16.5 MiB | 9.37 MiB | 110 MiB | 66.1 MiB |
| outside\_bytes | 16.3 MiB | 13.1 MiB | unknown | 332 KiB | unknown |
| swap\_used\_bytes | 0 B | 0 B | 0 B | 0 B | 0 B |
| throughput\_bytes\_per\_s | 90,293,250/s | 11,732,407/s | 14,483,684/s | 87,658,568/s | 80,233,973/s |

### Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 0 | Zellij, hidden | the command | accepted | 63.3 ms | r-20261224T200132-98d6fa3c |  |
| 0 | 1 | tmux | the command | accepted | 426 ms | r-20261224T200144-81115b71 |  |
| 0 | 2 | tmux, hidden | the command | accepted | 345 ms | r-20261224T200155-010e027b |  |
| 0 | 3 | Zellij | the command | accepted | 57.3 ms | r-20261224T200207-561d7514 |  |
| 0 | 4 | without one | the command | accepted | 55.4 ms | r-20261224T200218-5b79edd4 |  |
| 1 | 5 | tmux, hidden | the command | accepted | 347 ms | r-20261224T200230-b9932080 |  |
| 1 | 6 | without one | the command | accepted | 55.5 ms | r-20261224T200241-e8e96f34 |  |
| 1 | 7 | Zellij | the command | accepted | 58.3 ms | r-20261224T200253-2f969b63 |  |
| 1 | 8 | Zellij, hidden | the command | accepted | 62.2 ms | r-20261224T200304-1cb9994a |  |
| 1 | 9 | tmux | the command | accepted | 430 ms | r-20261224T200316-9f4f9c16 |  |
| 2 | 10 | Zellij, hidden | the command | accepted | 61.5 ms | r-20261224T200327-3c55ac10 |  |
| 2 | 11 | tmux, hidden | the command | accepted | 346 ms | r-20261224T200339-d28dba02 |  |
| 2 | 12 | tmux | the command | accepted | 426 ms | r-20261224T200350-4191253f |  |
| 2 | 13 | Zellij | the command | accepted | 57.4 ms | r-20261224T200401-389c21c1 |  |
| 2 | 14 | without one | the command | accepted | 56.8 ms | r-20261224T200413-6cd51eae |  |
| 3 | 15 | Zellij, hidden | the command | accepted | 61 ms | r-20261224T200424-ae6028e4 |  |
| 3 | 16 | tmux | the command | accepted | 427 ms | r-20261224T200436-219d007d |  |
| 3 | 17 | Zellij | the command | accepted | 56.4 ms | r-20261224T200447-fa5fd523 |  |
| 3 | 18 | tmux, hidden | the command | accepted | 347 ms | r-20261224T200459-b527b6ee |  |
| 3 | 19 | without one | the command | accepted | 55.5 ms | r-20261224T200510-9ac94e93 |  |
| 4 | 20 | Zellij, hidden | the command | accepted | 62.5 ms | r-20261224T200521-cc3ac63c |  |
| 4 | 21 | without one | the command | accepted | 55.6 ms | r-20261224T200533-f35c8532 |  |
| 4 | 22 | Zellij | the command | accepted | 56.9 ms | r-20261224T200544-652dab53 |  |
| 4 | 23 | tmux, hidden | the command | accepted | 345 ms | r-20261224T200556-7fe2c507 |  |
| 4 | 24 | tmux | the command | accepted | 426 ms | r-20261224T200607-b5908c89 |  |
| 5 | 25 | tmux | the command | accepted | 437 ms | r-20261224T200619-6e6faa78 |  |
| 5 | 26 | tmux, hidden | the command | accepted | 359 ms | r-20261224T200630-b788404d |  |
| 5 | 27 | Zellij, hidden | the command | accepted | 62.8 ms | r-20261224T200642-5ee63a3d |  |
| 5 | 28 | Zellij | the command | accepted | 56.7 ms | r-20261224T200653-27d0a88b |  |
| 5 | 29 | without one | the command | accepted | 55.3 ms | r-20261224T200705-2a99486b |  |
| 6 | 30 | Zellij | the command | accepted | 56.7 ms | r-20261224T200716-43d1c738 |  |
| 6 | 31 | tmux, hidden | the command | accepted | 344 ms | r-20261224T200728-78cd3d84 |  |
| 6 | 32 | Zellij, hidden | the command | accepted | 61.8 ms | r-20261224T200740-63310b02 |  |
| 6 | 33 | without one | the command | accepted | 55.3 ms | r-20261224T200751-687eeb36 |  |
| 6 | 34 | tmux | the command | accepted | 427 ms | r-20261224T200803-98a6e267 |  |
| 7 | 35 | tmux | the command | accepted | 424 ms | r-20261224T200814-84457328 |  |
| 7 | 36 | tmux, hidden | the command | accepted | 343 ms | r-20261224T200826-bf861e55 |  |
| 7 | 37 | Zellij | the command | accepted | 57.7 ms | r-20261224T200837-144a7ced |  |
| 7 | 38 | Zellij, hidden | the command | accepted | 62.6 ms | r-20261224T200848-659c12d1 |  |
| 7 | 39 | without one | the command | accepted | 53.1 ms | r-20261224T200900-bb993559 |  |

