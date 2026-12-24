## \[SIMULATED\] EXP-P16: Without a person, in a terminal, or through the Agent SDK

> [!WARNING]
> SIMULATED: our own provider answered in the place of the model. This says nothing about the quality of the work or the speed of the model.

Expected: All three are the same Claude Code. The SDK starts Node before, and in a terminal it draws what it does, so both should take somewhat longer than \`claude -p\`.

### \[SIMULATED\] in a terminal, in the tasks to develop with: reject

- yes: 15 blocks have runs that count
- not sure: accepted: 15 of 15 against 15 of 15 of the baseline. The difference is 0.0% (from -25.1% to 25.1%, at 97.5%), and it may be 5.0% worse. To show that takes about 96 runs of each arm, if both are equally good
- NO: \`tvc\_ms\` is 0.59x (from 0.57x to 0.61x, at 97.5%) as good, which improves it by -70.4% (from -76.0% to -64.9%, at 97.5%). More than 5.0% was asked
- yes: an accepted task costs 1.04x (from 1.04x to 1.04x, at 97.5%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

### \[SIMULATED\] Agent SDK, in the tasks to develop with: reject

- yes: 15 blocks have runs that count
- not sure: accepted: 15 of 15 against 15 of 15 of the baseline. The difference is 0.0% (from -25.1% to 25.1%, at 97.5%), and it may be 5.0% worse. To show that takes about 96 runs of each arm, if both are equally good
- NO: \`tvc\_ms\` is 0.93x (from 0.90x to 0.96x, at 97.5%) as good, which improves it by -7.7% (from -10.7% to -4.5%, at 97.5%). More than 5.0% was asked
- yes: an accepted task costs 1.00x (from 1.00x to 1.00x, at 97.5%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

- there are 2 candidates, so each interval is at 97.50% for all of them together to be at 95%

### \[SIMULATED\] Arms, by tvc\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| claude -p | baseline | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 1.63 s \[1.59 s to 1.65 s\] | 15 of 20 runs | 15 of 100 runs | 0 |
| in a terminal | candidate | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 2.78 s \[2.72 s to 2.82 s\] | 15 of 20 runs | 15 of 100 runs | 0 |
| Agent SDK | candidate | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 1.76 s \[1.72 s to 1.78 s\] | 15 of 20 runs | 15 of 100 runs | 0 |

### \[SIMULATED\] How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| claude -p | 1.56 s | 1.81 s | 51.6 ms | 27.8 ms | 1.64 s | \$0.0364 | 112,478 | \~2,196/h | 15 accepted |
| in a terminal | 2.66 s | 3 s | 113 ms | 53.1 ms | 2.78 s | \$0.0378 | 117,581 | \~1,296/h | 15 accepted |
| Agent SDK | 1.68 s | 1.84 s | 77.8 ms | 38.2 ms | 1.75 s | \$0.0364 | 112,478 | \~2,053/h | 15 accepted |

### \[SIMULATED\] in a terminal against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 15 of 15 | 15 of 15 | 1.63 s | 2.78 s | 0.59x \[0.57x to 0.61x\] | 0.59x \[0.57x to 0.60x\] |
| all, geometric mean | 15 of 15 | 15 of 15 |  |  | 0.59x \[0.57x to 0.61x\] | 0.59x \[0.57x to 0.60x\] |

### \[SIMULATED\] Agent SDK against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 15 of 15 | 15 of 15 | 1.63 s | 1.76 s | 0.93x \[0.90x to 0.96x\] | 0.93x \[0.92x to 0.96x\] |
| all, geometric mean | 15 of 15 | 15 of 15 |  |  | 0.93x \[0.90x to 0.96x\] | 0.93x \[0.92x to 0.96x\] |

### \[SIMULATED\] Other metrics: medians of accepted runs

| metric | claude -p | in a terminal | Agent SDK |
|---|---:|---:|---:|
| agents | 0 | 0 | 0 |
| agents\_peak | 0 | 0 | 0 |
| cache\_read\_tokens | 110,000 | 115,000 | 110,000 |
| cache\_share | 98% | 98% | 98% |
| cache\_write\_tokens | 0 | 0 | 0 |
| cost\_usd | \$0.0364 | \$0.0378 | \$0.0364 |
| cpu\_ratio | 48.8% | 34.4% | 34.7% |
| first\_delivery\_ms | 1.43 s | 2.08 s | 1.51 s |
| input\_tokens | 2,200 | 2,300 | 2,200 |
| max\_rss\_bytes | 178 MiB | 221 MiB | 239 MiB |
| memory\_used\_bytes | 1 GiB | 1.05 GiB | 1.02 GiB |
| output\_tokens | 278 | 281 | 278 |
| phase\_generation\_ms | 38.8 ms | 70.3 ms | 39.9 ms |
| phase\_hooks\_ms | 0 ms | 14 ms | 0 ms |
| phase\_mcp\_ms | 0 ms | 0 ms | 0 ms |
| phase\_runtime\_ms | 449 ms | 1.39 s | 570 ms |
| phase\_tools\_ms | 934 ms | 1.02 s | 905 ms |
| phase\_waiting\_ms | 172 ms | 188 ms | 179 ms |
| requests | 22 | 23 | 22 |
| requests\_failed | 0 | 0 | 0 |
| retries | 0 | 0 | 0 |
| swap\_used\_bytes | 0 B | 0 B | 0 B |
| throttled | 0 | 0 | 0 |
| tps\_active | 2,818/s | 2,163/s | 2,518/s |
| tps\_task | 170/s | 101/s | 158/s |
| ttft\_ms\_p50 | 8 ms | 8 ms | 8 ms |
| ttft\_ms\_p95 | 8.95 ms | 10 ms | 9.95 ms |
| validation\_ms | 4.61 ms | 4.63 ms | 4.65 ms |

### \[SIMULATED\] Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 3 | Agent SDK | SIM-01 | accepted | 1.7 s | r-20261224T200618-a53f8b99 |  |
| 0 | 4 | in a terminal | SIM-01 | accepted | 2.66 s | r-20261224T200620-92a27413 |  |
| 0 | 5 | claude -p | SIM-01 | accepted | 1.63 s | r-20261224T200623-e1feae3c |  |
| 1 | 6 | in a terminal | SIM-01 | accepted | 2.67 s | r-20261224T200625-f50987ee |  |
| 1 | 7 | Agent SDK | SIM-01 | accepted | 1.78 s | r-20261224T200627-59146ab7 |  |
| 1 | 8 | claude -p | SIM-01 | accepted | 1.65 s | r-20261224T200629-a7c26c4d |  |
| 2 | 9 | Agent SDK | SIM-01 | accepted | 1.69 s | r-20261224T200631-28c06772 |  |
| 2 | 10 | in a terminal | SIM-01 | accepted | 2.74 s | r-20261224T200633-55c38f41 |  |
| 2 | 11 | claude -p | SIM-01 | accepted | 1.59 s | r-20261224T200636-029fa9c1 |  |
| 3 | 12 | Agent SDK | SIM-01 | accepted | 1.68 s | r-20261224T200637-bfbdabba |  |
| 3 | 13 | in a terminal | SIM-01 | accepted | 2.82 s | r-20261224T200639-77c0a092 |  |
| 3 | 14 | claude -p | SIM-01 | accepted | 1.6 s | r-20261224T200642-7fedff88 |  |
| 4 | 15 | Agent SDK | SIM-01 | accepted | 1.84 s | r-20261224T200644-9fac97ac |  |
| 4 | 16 | in a terminal | SIM-01 | accepted | 2.95 s | r-20261224T200646-e237876a |  |
| 4 | 17 | claude -p | SIM-01 | accepted | 1.59 s | r-20261224T200649-b354e35b |  |
| 5 | 18 | Agent SDK | SIM-01 | accepted | 1.69 s | r-20261224T200651-fd3a18f6 |  |
| 5 | 19 | in a terminal | SIM-01 | accepted | 2.69 s | r-20261224T200653-ed7bc627 |  |
| 5 | 20 | claude -p | SIM-01 | accepted | 1.62 s | r-20261224T200655-2536b82a |  |
| 6 | 21 | in a terminal | SIM-01 | accepted | 2.82 s | r-20261224T200657-572ad39a |  |
| 6 | 22 | Agent SDK | SIM-01 | accepted | 1.82 s | r-20261224T200700-f66c29fd |  |
| 6 | 23 | claude -p | SIM-01 | accepted | 1.67 s | r-20261224T200702-499b5065 |  |
| 7 | 24 | in a terminal | SIM-01 | accepted | 2.68 s | r-20261224T200704-6f28d4da |  |
| 7 | 25 | Agent SDK | SIM-01 | accepted | 1.79 s | r-20261224T200706-9f96d951 |  |
| 7 | 26 | claude -p | SIM-01 | accepted | 1.58 s | r-20261224T200708-095eb99b |  |
| 8 | 27 | in a terminal | SIM-01 | accepted | 2.81 s | r-20261224T200710-256dab5a |  |
| 8 | 28 | Agent SDK | SIM-01 | accepted | 1.74 s | r-20261224T200713-be064a5f |  |
| 8 | 29 | claude -p | SIM-01 | accepted | 1.56 s | r-20261224T200715-1fbba28f |  |
| 9 | 30 | Agent SDK | SIM-01 | accepted | 1.76 s | r-20261224T200717-dcf43ffd |  |
| 9 | 31 | in a terminal | SIM-01 | accepted | 2.78 s | r-20261224T200718-1d79a0f1 |  |
| 9 | 32 | claude -p | SIM-01 | accepted | 1.65 s | r-20261224T200721-bddeb320 |  |
| 10 | 33 | in a terminal | SIM-01 | accepted | 2.81 s | r-20261224T200723-26516b51 |  |
| 10 | 34 | claude -p | SIM-01 | accepted | 1.63 s | r-20261224T200726-a2eb17d6 |  |
| 10 | 35 | Agent SDK | SIM-01 | accepted | 1.76 s | r-20261224T200728-7ddb187f |  |
| 11 | 36 | in a terminal | SIM-01 | accepted | 3 s | r-20261224T200730-d8347cbb |  |
| 11 | 37 | Agent SDK | SIM-01 | accepted | 1.76 s | r-20261224T200733-bee55e25 |  |
| 11 | 38 | claude -p | SIM-01 | accepted | 1.81 s | r-20261224T200735-f524604f |  |
| 12 | 39 | claude -p | SIM-01 | accepted | 1.64 s | r-20261224T200737-dcbafd15 |  |
| 12 | 40 | Agent SDK | SIM-01 | accepted | 1.76 s | r-20261224T200739-1146a53a |  |
| 12 | 41 | in a terminal | SIM-01 | accepted | 2.73 s | r-20261224T200740-bcb10730 |  |
| 13 | 42 | claude -p | SIM-01 | accepted | 1.72 s | r-20261224T200743-b2418bb4 |  |
| 13 | 43 | Agent SDK | SIM-01 | accepted | 1.81 s | r-20261224T200745-07198376 |  |
| 13 | 44 | in a terminal | SIM-01 | accepted | 2.81 s | r-20261224T200747-8e20ed73 |  |
| 14 | 45 | in a terminal | SIM-01 | accepted | 2.72 s | r-20261224T200751-8ecebc02 |  |
| 14 | 46 | claude -p | SIM-01 | accepted | 1.63 s | r-20261224T200753-74c473af |  |
| 14 | 47 | Agent SDK | SIM-01 | accepted | 1.72 s | r-20261224T200755-36752f55 |  |

