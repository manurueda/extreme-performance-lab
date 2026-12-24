## EXP-P17: One server of MCP by stdio, by HTTP, and with several processes behind the proxy

Expected: By stdio each session pays for a process, and by HTTP only for a connection, so HTTP wins where sessions are new. In a session that is kept both take what the server takes. With eight at once a server with one thread makes them wait in a row, and four processes take that wait away until the processors are full.

### by stdio, new, eight at once: reject

- yes: 20 blocks have runs that count
- not sure: accepted: 20 of 20 against 20 of 20 of the baseline. The difference is 0.0% (from -27.8% to 27.8%, at 99.4%), and it may be 5.0% worse. To show that takes about 147 runs of each arm, if both are equally good
- NO: \`round\_ms\` is 0.46x (from 0.45x to 0.47x, at 99.4%) as good, which improves it by -118.2% (from -124.1% to -113.1%, at 99.4%). More than 5.0% was asked

### by stdio, kept, one: not enough to tell

- yes: 20 blocks have runs that count
- not sure: accepted: 20 of 20 against 20 of 20 of the baseline. The difference is 0.0% (from -27.8% to 27.8%, at 99.4%), and it may be 5.0% worse. To show that takes about 147 runs of each arm, if both are equally good
- yes: \`round\_ms\` is 2.60x (from 2.56x to 2.63x, at 99.4%) as good, which improves it by 61.6% (from 61.0% to 62.0%, at 99.4%). More than 5.0% was asked

### by stdio, kept, eight at once: reject

- yes: 20 blocks have runs that count
- not sure: accepted: 20 of 20 against 20 of 20 of the baseline. The difference is 0.0% (from -27.8% to 27.8%, at 99.4%), and it may be 5.0% worse. To show that takes about 147 runs of each arm, if both are equally good
- NO: \`round\_ms\` is 0.35x (from 0.34x to 0.35x, at 99.4%) as good, which improves it by -187.5% (from -191.7% to -184.2%, at 99.4%). More than 5.0% was asked

### by HTTP, new, one: reject

- yes: 20 blocks have runs that count
- not sure: accepted: 20 of 20 against 20 of 20 of the baseline. The difference is 0.0% (from -27.8% to 27.8%, at 99.4%), and it may be 5.0% worse. To show that takes about 147 runs of each arm, if both are equally good
- NO: \`round\_ms\` is 1.01x (from 0.99x to 1.02x, at 99.4%) as good, which improves it by 0.6% (from -0.9% to 2.0%, at 99.4%). More than 5.0% was asked

### by HTTP, new, eight at once: reject

- yes: 20 blocks have runs that count
- not sure: accepted: 20 of 20 against 20 of 20 of the baseline. The difference is 0.0% (from -27.8% to 27.8%, at 99.4%), and it may be 5.0% worse. To show that takes about 147 runs of each arm, if both are equally good
- NO: \`round\_ms\` is 0.23x (from 0.22x to 0.23x, at 99.4%) as good, which improves it by -338.5% (from -352.4% to -331.2%, at 99.4%). More than 5.0% was asked

### by HTTP, kept, one: not enough to tell

- yes: 20 blocks have runs that count
- not sure: accepted: 20 of 20 against 20 of 20 of the baseline. The difference is 0.0% (from -27.8% to 27.8%, at 99.4%), and it may be 5.0% worse. To show that takes about 147 runs of each arm, if both are equally good
- yes: \`round\_ms\` is 2.55x (from 2.51x to 2.57x, at 99.4%) as good, which improves it by 60.7% (from 60.1% to 61.1%, at 99.4%). More than 5.0% was asked

### by HTTP, kept, eight at once: reject

- yes: 20 blocks have runs that count
- not sure: accepted: 20 of 20 against 20 of 20 of the baseline. The difference is 0.0% (from -27.8% to 27.8%, at 99.4%), and it may be 5.0% worse. To show that takes about 147 runs of each arm, if both are equally good
- NO: \`round\_ms\` is 0.35x (from 0.34x to 0.35x, at 99.4%) as good, which improves it by -187.2% (from -191.5% to -183.8%, at 99.4%). More than 5.0% was asked

### the proxy, one process, eight at once: reject

- yes: 20 blocks have runs that count
- not sure: accepted: 20 of 20 against 20 of 20 of the baseline. The difference is 0.0% (from -27.8% to 27.8%, at 99.4%), and it may be 5.0% worse. To show that takes about 147 runs of each arm, if both are equally good
- NO: \`round\_ms\` is 0.35x (from 0.34x to 0.35x, at 99.4%) as good, which improves it by -187.6% (from -191.9% to -184.3%, at 99.4%). More than 5.0% was asked

### the proxy, four processes, eight at once: reject

- yes: 20 blocks have runs that count
- not sure: accepted: 20 of 20 against 20 of 20 of the baseline. The difference is 0.0% (from -27.8% to 27.8%, at 99.4%), and it may be 5.0% worse. To show that takes about 147 runs of each arm, if both are equally good
- NO: \`round\_ms\` is 0.95x (from 0.89x to 1.02x, at 99.4%) as good, which improves it by -5.0% (from -12.5% to 2.1%, at 99.4%). More than 5.0% was asked

- there are 9 candidates, so each interval is at 99.44% for all of them together to be at 95%

### Arms, by round\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| by stdio, new, one | baseline | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 5.72 ms \[5.68 ms to 5.77 ms\] | 5.81 ms | 20 of 100 runs | 0 |
| by stdio, new, eight at once | candidate | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 12.5 ms \[12.3 ms to 12.7 ms\] | 13.6 ms | 20 of 100 runs | 0 |
| by stdio, kept, one | candidate | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 2.2 ms \[2.2 ms to 2.2 ms\] | 2.21 ms | 20 of 100 runs | 0 |
| by stdio, kept, eight at once | candidate | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 16.4 ms \[16.4 ms to 16.4 ms\] | 16.5 ms | 20 of 100 runs | 0 |
| by HTTP, new, one | candidate | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 5.68 ms \[5.66 ms to 5.71 ms\] | 5.94 ms | 20 of 100 runs | 0 |
| by HTTP, new, eight at once | candidate | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 25.1 ms \[24.8 ms to 25.6 ms\] | 26.6 ms | 20 of 100 runs | 0 |
| by HTTP, kept, one | candidate | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 2.25 ms \[2.24 ms to 2.26 ms\] | 2.28 ms | 20 of 100 runs | 0 |
| by HTTP, kept, eight at once | candidate | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 16.4 ms \[16.4 ms to 16.4 ms\] | 16.5 ms | 20 of 100 runs | 0 |
| the proxy, one process, eight at once | candidate | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 16.4 ms \[16.4 ms to 16.5 ms\] | 16.5 ms | 20 of 100 runs | 0 |
| the proxy, four processes, eight at once | candidate | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 6 ms \[5.75 ms to 6.3 ms\] | 6.75 ms | 20 of 100 runs | 0 |

### How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| by stdio, new, one | 5.6 ms | 5.87 ms | 0.103 ms | 0.061 ms | unknown | unknown | unknown | \~12/h | 20 accepted |
| by stdio, new, eight at once | 11.9 ms | 15.3 ms | 0.43 ms | 0.219 ms | unknown | unknown | unknown | \~12/h | 20 accepted |
| by stdio, kept, one | 2.19 ms | 2.21 ms | 0.004 ms | 0.002 ms | unknown | unknown | unknown | \~12/h | 20 accepted |
| by stdio, kept, eight at once | 16.4 ms | 16.6 ms | 0.026 ms | 0.014 ms | unknown | unknown | unknown | \~12/h | 20 accepted |
| by HTTP, new, one | 5.57 ms | 6.23 ms | 0.056 ms | 0.027 ms | unknown | unknown | unknown | \~12/h | 20 accepted |
| by HTTP, new, eight at once | 24.2 ms | 26.7 ms | 1 ms | 0.445 ms | unknown | unknown | unknown | \~12/h | 20 accepted |
| by HTTP, kept, one | 2.23 ms | 2.29 ms | 0.019 ms | 0.007 ms | unknown | unknown | unknown | \~12/h | 20 accepted |
| by HTTP, kept, eight at once | 16.4 ms | 16.5 ms | 0.053 ms | 0.025 ms | unknown | unknown | unknown | \~12/h | 20 accepted |
| the proxy, one process, eight at once | 16.4 ms | 16.5 ms | 0.028 ms | 0.016 ms | unknown | unknown | unknown | \~12/h | 20 accepted |
| the proxy, four processes, eight at once | 5.2 ms | 7.01 ms | 0.706 ms | 0.376 ms | unknown | unknown | unknown | \~12/h | 20 accepted |

### by stdio, new, eight at once against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 20 of 20 | 20 of 20 | 5.72 ms | 12.5 ms | 0.46x \[0.45x to 0.47x\] |  |
| all, geometric mean | 20 of 20 | 20 of 20 |  |  | 0.46x \[0.45x to 0.47x\] |  |

### by stdio, kept, one against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 20 of 20 | 20 of 20 | 5.72 ms | 2.2 ms | 2.60x \[2.56x to 2.63x\] |  |
| all, geometric mean | 20 of 20 | 20 of 20 |  |  | 2.60x \[2.56x to 2.63x\] |  |

### by stdio, kept, eight at once against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 20 of 20 | 20 of 20 | 5.72 ms | 16.4 ms | 0.35x \[0.34x to 0.35x\] |  |
| all, geometric mean | 20 of 20 | 20 of 20 |  |  | 0.35x \[0.34x to 0.35x\] |  |

### by HTTP, new, one against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 20 of 20 | 20 of 20 | 5.72 ms | 5.68 ms | 1.01x \[0.99x to 1.02x\] |  |
| all, geometric mean | 20 of 20 | 20 of 20 |  |  | 1.01x \[0.99x to 1.02x\] |  |

### by HTTP, new, eight at once against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 20 of 20 | 20 of 20 | 5.72 ms | 25.1 ms | 0.23x \[0.22x to 0.23x\] |  |
| all, geometric mean | 20 of 20 | 20 of 20 |  |  | 0.23x \[0.22x to 0.23x\] |  |

### by HTTP, kept, one against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 20 of 20 | 20 of 20 | 5.72 ms | 2.25 ms | 2.55x \[2.51x to 2.57x\] |  |
| all, geometric mean | 20 of 20 | 20 of 20 |  |  | 2.55x \[2.51x to 2.57x\] |  |

### by HTTP, kept, eight at once against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 20 of 20 | 20 of 20 | 5.72 ms | 16.4 ms | 0.35x \[0.34x to 0.35x\] |  |
| all, geometric mean | 20 of 20 | 20 of 20 |  |  | 0.35x \[0.34x to 0.35x\] |  |

### the proxy, one process, eight at once against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 20 of 20 | 20 of 20 | 5.72 ms | 16.4 ms | 0.35x \[0.34x to 0.35x\] |  |
| all, geometric mean | 20 of 20 | 20 of 20 |  |  | 0.35x \[0.34x to 0.35x\] |  |

### the proxy, four processes, eight at once against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 20 of 20 | 20 of 20 | 5.72 ms | 6 ms | 0.95x \[0.89x to 1.02x\] |  |
| all, geometric mean | 20 of 20 | 20 of 20 |  |  | 0.95x \[0.89x to 1.02x\] |  |

### Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 0 | by stdio, new, eight at once | the command | accepted | 11.9 ms | r-20261224T224645-2c347cb6 |  |
| 0 | 1 | the proxy, one process, eight at once | the command | accepted | 16.5 ms | r-20261224T224645-e42f2564 |  |
| 0 | 2 | by HTTP, new, one | the command | accepted | 5.66 ms | r-20261224T224645-6bc3b002 |  |
| 0 | 3 | by HTTP, kept, one | the command | accepted | 2.24 ms | r-20261224T224646-47239f91 |  |
| 0 | 4 | by stdio, kept, one | the command | accepted | 2.2 ms | r-20261224T224646-8210d46f |  |
| 0 | 5 | the proxy, four processes, eight at once | the command | accepted | 5.2 ms | r-20261224T224646-8a9bc5b7 |  |
| 0 | 6 | by stdio, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224646-0d49b0fd |  |
| 0 | 7 | by HTTP, new, eight at once | the command | accepted | 26.6 ms | r-20261224T224647-c5e813e7 |  |
| 0 | 8 | by HTTP, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224647-01a28a5a |  |
| 0 | 9 | by stdio, new, one | the command | accepted | 5.72 ms | r-20261224T224647-10a65842 |  |
| 1 | 10 | by stdio, new, eight at once | the command | accepted | 12.7 ms | r-20261224T224648-58fb8932 |  |
| 1 | 11 | by HTTP, new, one | the command | accepted | 5.73 ms | r-20261224T224648-46ec93b8 |  |
| 1 | 12 | by HTTP, new, eight at once | the command | accepted | 24.9 ms | r-20261224T224649-1e4fa8e8 |  |
| 1 | 13 | the proxy, one process, eight at once | the command | accepted | 16.5 ms | r-20261224T224649-d6ba5adf |  |
| 1 | 14 | by HTTP, kept, one | the command | accepted | 2.26 ms | r-20261224T224649-124761ea |  |
| 1 | 15 | by HTTP, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224649-4e2691b7 |  |
| 1 | 16 | by stdio, new, one | the command | accepted | 5.79 ms | r-20261224T224650-8b9e47cc |  |
| 1 | 17 | by stdio, kept, one | the command | accepted | 2.2 ms | r-20261224T224650-1807cb14 |  |
| 1 | 18 | the proxy, four processes, eight at once | the command | accepted | 5.91 ms | r-20261224T224651-365ff484 |  |
| 1 | 19 | by stdio, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224651-b277c4c9 |  |
| 2 | 20 | the proxy, four processes, eight at once | the command | accepted | 6.17 ms | r-20261224T224651-28e19c32 |  |
| 2 | 21 | by stdio, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224651-97f25854 |  |
| 2 | 22 | by stdio, kept, one | the command | accepted | 2.2 ms | r-20261224T224651-07b49d83 |  |
| 2 | 23 | by HTTP, kept, one | the command | accepted | 2.23 ms | r-20261224T224652-38d5baaa |  |
| 2 | 24 | by stdio, new, one | the command | accepted | 5.6 ms | r-20261224T224652-91cf8ba2 |  |
| 2 | 25 | the proxy, one process, eight at once | the command | accepted | 16.5 ms | r-20261224T224652-b5ceb4f8 |  |
| 2 | 26 | by HTTP, new, eight at once | the command | accepted | 24.8 ms | r-20261224T224653-e348be03 |  |
| 2 | 27 | by HTTP, new, one | the command | accepted | 5.72 ms | r-20261224T224653-7a87711c |  |
| 2 | 28 | by HTTP, kept, eight at once | the command | accepted | 16.5 ms | r-20261224T224653-6c13bea1 |  |
| 2 | 29 | by stdio, new, eight at once | the command | accepted | 12.8 ms | r-20261224T224654-0be2f8bf |  |
| 3 | 30 | by stdio, kept, one | the command | accepted | 2.2 ms | r-20261224T224654-553fd169 |  |
| 3 | 31 | the proxy, four processes, eight at once | the command | accepted | 5.48 ms | r-20261224T224654-5274ec14 |  |
| 3 | 32 | by stdio, new, eight at once | the command | accepted | 12.2 ms | r-20261224T224654-8860fcf2 |  |
| 3 | 33 | by stdio, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224654-ebb6dc85 |  |
| 3 | 34 | by HTTP, new, one | the command | accepted | 5.68 ms | r-20261224T224655-23ec7d6c |  |
| 3 | 35 | by HTTP, new, eight at once | the command | accepted | 25.9 ms | r-20261224T224655-d3b60ca7 |  |
| 3 | 36 | by HTTP, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224656-4666dc05 |  |
| 3 | 37 | the proxy, one process, eight at once | the command | accepted | 16.4 ms | r-20261224T224656-8166267b |  |
| 3 | 38 | by HTTP, kept, one | the command | accepted | 2.25 ms | r-20261224T224656-c7d3a175 |  |
| 3 | 39 | by stdio, new, one | the command | accepted | 5.6 ms | r-20261224T224656-dcb1f706 |  |
| 4 | 40 | by stdio, new, eight at once | the command | accepted | 12.5 ms | r-20261224T224657-2802f1bc |  |
| 4 | 41 | the proxy, one process, eight at once | the command | accepted | 16.4 ms | r-20261224T224657-4d10089c |  |
| 4 | 42 | by HTTP, kept, one | the command | accepted | 2.23 ms | r-20261224T224657-df13b664 |  |
| 4 | 43 | by stdio, new, one | the command | accepted | 5.71 ms | r-20261224T224658-0c9aa791 |  |
| 4 | 44 | by HTTP, new, one | the command | accepted | 5.66 ms | r-20261224T224658-f7d0b6aa |  |
| 4 | 45 | the proxy, four processes, eight at once | the command | accepted | 6.44 ms | r-20261224T224659-0ec86e8f |  |
| 4 | 46 | by stdio, kept, one | the command | accepted | 2.2 ms | r-20261224T224659-7b6753e8 |  |
| 4 | 47 | by HTTP, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224659-911a97ea |  |
| 4 | 48 | by HTTP, new, eight at once | the command | accepted | 24.7 ms | r-20261224T224659-a5d707bf |  |
| 4 | 49 | by stdio, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224700-22b9a9ac |  |
| 5 | 50 | by HTTP, new, eight at once | the command | accepted | 26 ms | r-20261224T224700-631f319d |  |
| 5 | 51 | the proxy, four processes, eight at once | the command | accepted | 6.69 ms | r-20261224T224700-1e66e8e4 |  |
| 5 | 52 | by stdio, kept, one | the command | accepted | 2.2 ms | r-20261224T224700-bfb0e9a2 |  |
| 5 | 53 | by HTTP, new, one | the command | accepted | 5.92 ms | r-20261224T224701-7cbe038b |  |
| 5 | 54 | by HTTP, kept, one | the command | accepted | 2.29 ms | r-20261224T224701-07c3499a |  |
| 5 | 55 | by HTTP, kept, eight at once | the command | accepted | 16.5 ms | r-20261224T224701-b5b3afd0 |  |
| 5 | 56 | by stdio, kept, eight at once | the command | accepted | 16.5 ms | r-20261224T224702-d4cfa788 |  |
| 5 | 57 | by stdio, new, eight at once | the command | accepted | 12.4 ms | r-20261224T224702-19fb9b7d |  |
| 5 | 58 | the proxy, one process, eight at once | the command | accepted | 16.4 ms | r-20261224T224702-263a2ef0 |  |
| 5 | 59 | by stdio, new, one | the command | accepted | 5.87 ms | r-20261224T224702-3985e88e |  |
| 6 | 60 | the proxy, four processes, eight at once | the command | accepted | 5.59 ms | r-20261224T224703-966c9658 |  |
| 6 | 61 | by HTTP, kept, one | the command | accepted | 2.24 ms | r-20261224T224703-9c829e78 |  |
| 6 | 62 | by stdio, kept, one | the command | accepted | 2.19 ms | r-20261224T224703-448628e1 |  |
| 6 | 63 | the proxy, one process, eight at once | the command | accepted | 16.4 ms | r-20261224T224703-40ce01bd |  |
| 6 | 64 | by stdio, new, one | the command | accepted | 5.81 ms | r-20261224T224704-b95c54ff |  |
| 6 | 65 | by HTTP, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224704-bbd1e9ef |  |
| 6 | 66 | by HTTP, new, eight at once | the command | accepted | 24.9 ms | r-20261224T224705-055a5c67 |  |
| 6 | 67 | by HTTP, new, one | the command | accepted | 5.57 ms | r-20261224T224705-7f372635 |  |
| 6 | 68 | by stdio, new, eight at once | the command | accepted | 13.1 ms | r-20261224T224705-db831aba |  |
| 6 | 69 | by stdio, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224706-3a40f699 |  |
| 7 | 70 | the proxy, one process, eight at once | the command | accepted | 16.4 ms | r-20261224T224706-afc968e3 |  |
| 7 | 71 | by stdio, kept, one | the command | accepted | 2.19 ms | r-20261224T224706-9e0b6248 |  |
| 7 | 72 | by HTTP, new, eight at once | the command | accepted | 24.2 ms | r-20261224T224706-bc13e150 |  |
| 7 | 73 | by HTTP, new, one | the command | accepted | 5.74 ms | r-20261224T224707-50321902 |  |
| 7 | 74 | by HTTP, kept, one | the command | accepted | 2.25 ms | r-20261224T224707-503f58a0 |  |
| 7 | 75 | by stdio, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224707-c71e4968 |  |
| 7 | 76 | by HTTP, kept, eight at once | the command | accepted | 16.5 ms | r-20261224T224708-c3213488 |  |
| 7 | 77 | the proxy, four processes, eight at once | the command | accepted | 6.74 ms | r-20261224T224708-bfd757dc |  |
| 7 | 78 | by stdio, new, one | the command | accepted | 5.77 ms | r-20261224T224708-33a56aeb |  |
| 7 | 79 | by stdio, new, eight at once | the command | accepted | 13.5 ms | r-20261224T224709-2fd57259 |  |
| 8 | 80 | by HTTP, new, eight at once | the command | accepted | 25.5 ms | r-20261224T224709-365f9b4e |  |
| 8 | 81 | by HTTP, kept, one | the command | accepted | 2.26 ms | r-20261224T224709-183701c2 |  |
| 8 | 82 | by stdio, new, one | the command | accepted | 5.72 ms | r-20261224T224709-fcb5a8b7 |  |
| 8 | 83 | by HTTP, new, one | the command | accepted | 5.68 ms | r-20261224T224710-029f16ab |  |
| 8 | 84 | the proxy, four processes, eight at once | the command | accepted | 6.51 ms | r-20261224T224710-9d85f915 |  |
| 8 | 85 | by HTTP, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224711-491ef662 |  |
| 8 | 86 | the proxy, one process, eight at once | the command | accepted | 16.5 ms | r-20261224T224711-5be4cc6c |  |
| 8 | 87 | by stdio, new, eight at once | the command | accepted | 12.5 ms | r-20261224T224711-44912b4d |  |
| 8 | 88 | by stdio, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224711-46d85873 |  |
| 8 | 89 | by stdio, kept, one | the command | accepted | 2.2 ms | r-20261224T224712-b54a4785 |  |
| 9 | 90 | by HTTP, new, eight at once | the command | accepted | 26.7 ms | r-20261224T224712-85597e1a |  |
| 9 | 91 | the proxy, one process, eight at once | the command | accepted | 16.4 ms | r-20261224T224713-e78233c2 |  |
| 9 | 92 | by HTTP, kept, one | the command | accepted | 2.25 ms | r-20261224T224713-56df5761 |  |
| 9 | 93 | the proxy, four processes, eight at once | the command | accepted | 5.86 ms | r-20261224T224714-c70020c6 |  |
| 9 | 94 | by HTTP, new, one | the command | accepted | 5.69 ms | r-20261224T224714-f33b682c |  |
| 9 | 95 | by stdio, new, one | the command | accepted | 5.78 ms | r-20261224T224714-5eaaadba |  |
| 9 | 96 | by stdio, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224715-9299e622 |  |
| 9 | 97 | by stdio, new, eight at once | the command | accepted | 12.3 ms | r-20261224T224715-7511689c |  |
| 9 | 98 | by HTTP, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224715-d0bce07c |  |
| 9 | 99 | by stdio, kept, one | the command | accepted | 2.2 ms | r-20261224T224716-df161038 |  |
| 10 | 100 | by HTTP, new, eight at once | the command | accepted | 25 ms | r-20261224T224716-a9f17dbc |  |
| 10 | 101 | by HTTP, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224716-906c9bb9 |  |
| 10 | 102 | by stdio, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224717-053d5858 |  |
| 10 | 103 | by HTTP, kept, one | the command | accepted | 2.27 ms | r-20261224T224717-439243c0 |  |
| 10 | 104 | the proxy, one process, eight at once | the command | accepted | 16.4 ms | r-20261224T224717-72a53ae9 |  |
| 10 | 105 | by stdio, new, eight at once | the command | accepted | 12.3 ms | r-20261224T224717-b8ed19ae |  |
| 10 | 106 | by stdio, new, one | the command | accepted | 5.69 ms | r-20261224T224718-88cafe49 |  |
| 10 | 107 | by stdio, kept, one | the command | accepted | 2.19 ms | r-20261224T224718-69a89710 |  |
| 10 | 108 | by HTTP, new, one | the command | accepted | 5.66 ms | r-20261224T224718-a95a77f9 |  |
| 10 | 109 | the proxy, four processes, eight at once | the command | accepted | 6.32 ms | r-20261224T224719-fb0da096 |  |
| 11 | 110 | by HTTP, new, one | the command | accepted | 5.6 ms | r-20261224T224719-1f32990f |  |
| 11 | 111 | by HTTP, new, eight at once | the command | accepted | 25.2 ms | r-20261224T224720-103dc9f5 |  |
| 11 | 112 | by stdio, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224720-eced1376 |  |
| 11 | 113 | by stdio, kept, one | the command | accepted | 2.19 ms | r-20261224T224720-97f36c14 |  |
| 11 | 114 | the proxy, one process, eight at once | the command | accepted | 16.4 ms | r-20261224T224720-0459bad9 |  |
| 11 | 115 | by HTTP, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224721-5cffa25f |  |
| 11 | 116 | by stdio, new, eight at once | the command | accepted | 12.2 ms | r-20261224T224721-88427f22 |  |
| 11 | 117 | by HTTP, kept, one | the command | accepted | 2.25 ms | r-20261224T224721-7043e733 |  |
| 11 | 118 | the proxy, four processes, eight at once | the command | accepted | 5.66 ms | r-20261224T224721-02d4d1cd |  |
| 11 | 119 | by stdio, new, one | the command | accepted | 5.76 ms | r-20261224T224721-d64f3d5f |  |
| 12 | 120 | by stdio, new, one | the command | accepted | 5.61 ms | r-20261224T224722-27d8d000 |  |
| 12 | 121 | by HTTP, kept, one | the command | accepted | 2.24 ms | r-20261224T224723-7b8a9df0 |  |
| 12 | 122 | by HTTP, new, one | the command | accepted | 5.69 ms | r-20261224T224723-57cb5b9d |  |
| 12 | 123 | by stdio, kept, eight at once | the command | accepted | 16.5 ms | r-20261224T224723-ca72805b |  |
| 12 | 124 | by HTTP, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224724-75c6edd1 |  |
| 12 | 125 | by stdio, new, eight at once | the command | accepted | 12.3 ms | r-20261224T224724-9aa521cc |  |
| 12 | 126 | by stdio, kept, one | the command | accepted | 2.19 ms | r-20261224T224724-c779e86e |  |
| 12 | 127 | the proxy, one process, eight at once | the command | accepted | 16.4 ms | r-20261224T224724-41b3d1c6 |  |
| 12 | 128 | the proxy, four processes, eight at once | the command | accepted | 5.42 ms | r-20261224T224725-87d2748c |  |
| 12 | 129 | by HTTP, new, eight at once | the command | accepted | 24.4 ms | r-20261224T224725-afab3567 |  |
| 13 | 130 | by stdio, new, eight at once | the command | accepted | 15.3 ms | r-20261224T224725-ed4a6205 |  |
| 13 | 131 | by stdio, kept, eight at once | the command | accepted | 16.6 ms | r-20261224T224725-6aec41d8 |  |
| 13 | 132 | by HTTP, new, one | the command | accepted | 6.23 ms | r-20261224T224725-0988c5ff |  |
| 13 | 133 | by HTTP, kept, one | the command | accepted | 2.28 ms | r-20261224T224726-bdd1ad2d |  |
| 13 | 134 | by stdio, kept, one | the command | accepted | 2.21 ms | r-20261224T224726-1e484d6b |  |
| 13 | 135 | by stdio, new, one | the command | accepted | 5.63 ms | r-20261224T224727-98ea7af8 |  |
| 13 | 136 | the proxy, four processes, eight at once | the command | accepted | 5.55 ms | r-20261224T224727-157a93f1 |  |
| 13 | 137 | by HTTP, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224727-42b16a0a |  |
| 13 | 138 | the proxy, one process, eight at once | the command | accepted | 16.4 ms | r-20261224T224727-d691cbfc |  |
| 13 | 139 | by HTTP, new, eight at once | the command | accepted | 24.8 ms | r-20261224T224728-0f62b7dc |  |
| 14 | 140 | the proxy, four processes, eight at once | the command | accepted | 6 ms | r-20261224T224728-0228484f |  |
| 14 | 141 | by HTTP, kept, one | the command | accepted | 2.24 ms | r-20261224T224728-54af534f |  |
| 14 | 142 | by HTTP, new, eight at once | the command | accepted | 24.2 ms | r-20261224T224728-a2f3781a |  |
| 14 | 143 | by stdio, new, eight at once | the command | accepted | 12.7 ms | r-20261224T224729-f992f8df |  |
| 14 | 144 | by stdio, new, one | the command | accepted | 5.62 ms | r-20261224T224729-d5d78523 |  |
| 14 | 145 | the proxy, one process, eight at once | the command | accepted | 16.5 ms | r-20261224T224729-cffdd76d |  |
| 14 | 146 | by stdio, kept, one | the command | accepted | 2.2 ms | r-20261224T224730-aa38eba0 |  |
| 14 | 147 | by stdio, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224730-c97b8600 |  |
| 14 | 148 | by HTTP, new, one | the command | accepted | 5.64 ms | r-20261224T224730-551a8148 |  |
| 14 | 149 | by HTTP, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224731-d7a744ea |  |
| 15 | 150 | by stdio, new, eight at once | the command | accepted | 12.5 ms | r-20261224T224731-b08d6dc5 |  |
| 15 | 151 | by HTTP, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224731-404743c7 |  |
| 15 | 152 | the proxy, four processes, eight at once | the command | accepted | 6 ms | r-20261224T224732-a326920c |  |
| 15 | 153 | by stdio, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224732-82344aec |  |
| 15 | 154 | by stdio, kept, one | the command | accepted | 2.2 ms | r-20261224T224732-02de2129 |  |
| 15 | 155 | by stdio, new, one | the command | accepted | 5.72 ms | r-20261224T224732-49478819 |  |
| 15 | 156 | the proxy, one process, eight at once | the command | accepted | 16.5 ms | r-20261224T224733-f811e0a9 |  |
| 15 | 157 | by HTTP, new, one | the command | accepted | 5.66 ms | r-20261224T224733-c13b9dd1 |  |
| 15 | 158 | by HTTP, kept, one | the command | accepted | 2.26 ms | r-20261224T224733-c86b0f3c |  |
| 15 | 159 | by HTTP, new, eight at once | the command | accepted | 25.1 ms | r-20261224T224734-acbb5c6e |  |
| 16 | 160 | by HTTP, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224734-d8b21323 |  |
| 16 | 161 | by HTTP, new, eight at once | the command | accepted | 25.9 ms | r-20261224T224734-2b11fd96 |  |
| 16 | 162 | the proxy, four processes, eight at once | the command | accepted | 5.83 ms | r-20261224T224735-cc145ed8 |  |
| 16 | 163 | the proxy, one process, eight at once | the command | accepted | 16.4 ms | r-20261224T224735-fcee92e2 |  |
| 16 | 164 | by stdio, new, eight at once | the command | accepted | 12.3 ms | r-20261224T224735-cb3ea37a |  |
| 16 | 165 | by HTTP, new, one | the command | accepted | 5.71 ms | r-20261224T224735-fff24484 |  |
| 16 | 166 | by stdio, kept, one | the command | accepted | 2.19 ms | r-20261224T224736-1fa2263f |  |
| 16 | 167 | by stdio, new, one | the command | accepted | 5.68 ms | r-20261224T224736-deaabd6f |  |
| 16 | 168 | by HTTP, kept, one | the command | accepted | 2.25 ms | r-20261224T224737-73f914b7 |  |
| 16 | 169 | by stdio, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224737-2e661ec2 |  |
| 17 | 170 | by HTTP, new, one | the command | accepted | 5.63 ms | r-20261224T224737-ba3568d5 |  |
| 17 | 171 | by stdio, kept, one | the command | accepted | 2.2 ms | r-20261224T224738-b2b18111 |  |
| 17 | 172 | by stdio, new, one | the command | accepted | 5.79 ms | r-20261224T224738-192c326e |  |
| 17 | 173 | the proxy, four processes, eight at once | the command | accepted | 7.01 ms | r-20261224T224738-8f1ea0b3 |  |
| 17 | 174 | by stdio, new, eight at once | the command | accepted | 12.7 ms | r-20261224T224738-5e013260 |  |
| 17 | 175 | by HTTP, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224739-703e1a40 |  |
| 17 | 176 | the proxy, one process, eight at once | the command | accepted | 16.4 ms | r-20261224T224739-b3b314e7 |  |
| 17 | 177 | by HTTP, kept, one | the command | accepted | 2.25 ms | r-20261224T224739-38784197 |  |
| 17 | 178 | by HTTP, new, eight at once | the command | accepted | 25.7 ms | r-20261224T224739-4c4c26d2 |  |
| 17 | 179 | by stdio, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224740-175355cf |  |
| 18 | 180 | by HTTP, kept, one | the command | accepted | 2.24 ms | r-20261224T224740-2da1e93b |  |
| 18 | 181 | by stdio, kept, one | the command | accepted | 2.2 ms | r-20261224T224740-62a0fa46 |  |
| 18 | 182 | the proxy, one process, eight at once | the command | accepted | 16.4 ms | r-20261224T224740-d114c283 |  |
| 18 | 183 | by stdio, kept, eight at once | the command | accepted | 16.5 ms | r-20261224T224741-b864d4a3 |  |
| 18 | 184 | by HTTP, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224741-a1c56d40 |  |
| 18 | 185 | the proxy, four processes, eight at once | the command | accepted | 6.29 ms | r-20261224T224741-75041b23 |  |
| 18 | 186 | by HTTP, new, eight at once | the command | accepted | 25 ms | r-20261224T224741-f1148772 |  |
| 18 | 187 | by HTTP, new, one | the command | accepted | 5.68 ms | r-20261224T224742-6f086011 |  |
| 18 | 188 | by stdio, new, eight at once | the command | accepted | 12 ms | r-20261224T224742-ca77ba74 |  |
| 18 | 189 | by stdio, new, one | the command | accepted | 5.74 ms | r-20261224T224742-95fd2ad6 |  |
| 19 | 190 | by HTTP, new, eight at once | the command | accepted | 25.4 ms | r-20261224T224743-e04eb0c2 |  |
| 19 | 191 | the proxy, four processes, eight at once | the command | accepted | 6.15 ms | r-20261224T224743-9191af18 |  |
| 19 | 192 | by HTTP, new, one | the command | accepted | 5.71 ms | r-20261224T224743-213dd524 |  |
| 19 | 193 | by HTTP, kept, one | the command | accepted | 2.25 ms | r-20261224T224744-4551f849 |  |
| 19 | 194 | by stdio, new, eight at once | the command | accepted | 12.7 ms | r-20261224T224744-f71b467d |  |
| 19 | 195 | by stdio, new, one | the command | accepted | 5.69 ms | r-20261224T224744-30094899 |  |
| 19 | 196 | by stdio, kept, one | the command | accepted | 2.21 ms | r-20261224T224745-bc289726 |  |
| 19 | 197 | by HTTP, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224745-7e22cee2 |  |
| 19 | 198 | the proxy, one process, eight at once | the command | accepted | 16.5 ms | r-20261224T224745-bb746826 |  |
| 19 | 199 | by stdio, kept, eight at once | the command | accepted | 16.4 ms | r-20261224T224746-0716a64a |  |

