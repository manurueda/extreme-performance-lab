## \[SIMULATED\] EXP-P13: More and more agents at once in one session

> [!WARNING]
> SIMULATED: our own provider answered in the place of the model. This says nothing about the quality of the work or the speed of the model.

Expected: Agents of one session share one process of Claude Code. While there are processors for their tools, eight should take hardly longer than one.

### \[SIMULATED\] 2 agents, in the tasks to develop with: reject

- yes: 15 blocks have runs that count
- not sure: accepted: 15 of 15 against 15 of 15 of the baseline. The difference is 0.0% (from -27.6% to 27.6%, at 98.3%), and it may be 5.0% worse. To show that takes about 109 runs of each arm, if both are equally good
- NO: \`tvc\_ms\` is 1.01x (from 0.94x to 1.03x, at 98.3%) as good, which improves it by 0.7% (from -6.0% to 3.0%, at 98.3%). More than 5.0% was asked
- NO: an accepted task costs 1.63x (from 1.63x to 1.63x, at 98.3%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

### \[SIMULATED\] 4 agents, in the tasks to develop with: reject

- yes: 15 blocks have runs that count
- not sure: accepted: 15 of 15 against 15 of 15 of the baseline. The difference is 0.0% (from -27.6% to 27.6%, at 98.3%), and it may be 5.0% worse. To show that takes about 109 runs of each arm, if both are equally good
- NO: \`tvc\_ms\` is 0.78x (from 0.75x to 0.80x, at 98.3%) as good, which improves it by -28.6% (from -33.8% to -25.6%, at 98.3%). More than 5.0% was asked
- NO: an accepted task costs 2.90x (from 2.90x to 2.90x, at 98.3%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

### \[SIMULATED\] 8 agents, in the tasks to develop with: reject

- yes: 15 blocks have runs that count
- not sure: accepted: 15 of 15 against 15 of 15 of the baseline. The difference is 0.0% (from -27.6% to 27.6%, at 98.3%), and it may be 5.0% worse. To show that takes about 109 runs of each arm, if both are equally good
- NO: \`tvc\_ms\` is 0.58x (from 0.55x to 0.60x, at 98.3%) as good, which improves it by -71.8% (from -80.4% to -67.6%, at 98.3%). More than 5.0% was asked
- NO: an accepted task costs 5.44x (from 5.44x to 5.44x, at 98.3%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

- there are 3 candidates, so each interval is at 98.33% for all of them together to be at 95%

### \[SIMULATED\] Arms, by tvc\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| one agent | baseline | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 1.01 s \[980 ms to 1.02 s\] | 15 of 20 runs | 15 of 100 runs | 0 |
| 2 agents | candidate | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 1.01 s \[994 ms to 1.04 s\] | 15 of 20 runs | 15 of 100 runs | 0 |
| 4 agents | candidate | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 1.3 s \[1.29 s to 1.31 s\] | 15 of 20 runs | 15 of 100 runs | 0 |
| 8 agents | candidate | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 1.74 s \[1.72 s to 1.78 s\] | 15 of 20 runs | 15 of 100 runs | 0 |

### \[SIMULATED\] How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| one agent | 950 ms | 1.07 s | 45.4 ms | 26.7 ms | 1 s | \$0.0125 | 35,834 | \~3,583/h | 15 accepted |
| 2 agents | 970 ms | 1.15 s | 39.6 ms | 18.8 ms | 1.02 s | \$0.0204 | 56,350 | \~3,524/h | 15 accepted |
| 4 agents | 1.27 s | 1.54 s | 40.5 ms | 26.2 ms | 1.33 s | \$0.0362 | 97,382 | \~2,702/h | 15 accepted |
| 8 agents | 1.71 s | 1.85 s | 58.7 ms | 31 ms | 1.76 s | \$0.0679 | 179,446 | \~2,051/h | 15 accepted |

### \[SIMULATED\] 2 agents against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 15 of 15 | 15 of 15 | 1.01 s | 1.01 s | 1.01x \[0.94x to 1.03x\] | 0.98x \[0.94x to 1.01x\] |
| all, geometric mean | 15 of 15 | 15 of 15 |  |  | 1.01x \[0.94x to 1.03x\] | 0.98x \[0.94x to 1.01x\] |

### \[SIMULATED\] 4 agents against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 15 of 15 | 15 of 15 | 1.01 s | 1.3 s | 0.78x \[0.75x to 0.80x\] | 0.75x \[0.72x to 0.78x\] |
| all, geometric mean | 15 of 15 | 15 of 15 |  |  | 0.78x \[0.75x to 0.80x\] | 0.75x \[0.72x to 0.78x\] |

### \[SIMULATED\] 8 agents against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 15 of 15 | 15 of 15 | 1.01 s | 1.74 s | 0.58x \[0.55x to 0.60x\] | 0.57x \[0.56x to 0.59x\] |
| all, geometric mean | 15 of 15 | 15 of 15 |  |  | 0.58x \[0.55x to 0.60x\] | 0.57x \[0.56x to 0.59x\] |

### \[SIMULATED\] Other metrics: medians of accepted runs

| metric | one agent | 2 agents | 4 agents | 8 agents |
|---|---:|---:|---:|---:|
| agent\_first\_event\_ms\_p50 | 19 ms | 26 ms | 40 ms | 66.5 ms |
| agents | 1 | 2 | 4 | 8 |
| agents\_peak | 1 | 2 | 4 | 8 |
| cache\_read\_tokens | 35,000 | 55,000 | 95,000 | 175,000 |
| cache\_share | 98% | 98% | 98% | 98% |
| cache\_write\_tokens | 0 | 0 | 0 | 0 |
| consolidation\_ms | 83 ms | 69 ms | 70 ms | 67 ms |
| cost\_usd | \$0.0125 | \$0.0204 | \$0.0362 | \$0.0679 |
| cpu\_ratio | 44.3% | 57.5% | 44.1% | 58.1% |
| first\_delivery\_ms | 747 ms | 808 ms | 1.04 s | 1.49 s |
| input\_tokens | 700 | 1,100 | 1,900 | 3,500 |
| max\_rss\_bytes | 183 MiB | 184 MiB | 233 MiB | 213 MiB |
| memory\_used\_bytes | 1.59 GiB | 1.54 GiB | 1.56 GiB | 1.54 GiB |
| output\_tokens | 134 | 250 | 482 | 946 |
| parent\_wait\_ms | 515 ms | 580 ms | 803 ms | 1.23 s |
| phase\_generation\_ms | 15 ms | 33.2 ms | 45.3 ms | 86.4 ms |
| phase\_hooks\_ms | 0 ms | 0 ms | 0 ms | 0 ms |
| phase\_mcp\_ms | 0 ms | 0 ms | 0 ms | 0 ms |
| phase\_tools\_ms | 473 ms | 516 ms | 730 ms | 1.08 s |
| phase\_waiting\_ms | 54 ms | 71 ms | 68 ms | 82 ms |
| requests | 7 | 11 | 19 | 35 |
| requests\_failed | 0 | 0 | 0 | 0 |
| retries | 0 | 0 | 0 | 0 |
| swap\_used\_bytes | 0 B | 0 B | 0 B | 0 B |
| throttled | 0 | 0 | 0 | 0 |
| tool\_ms\_p50 | 74.9 ms | 86.1 ms | 157 ms | 250 ms |
| tps\_active | 3,121/s | 3,136/s | 2,742/s | 1,805/s |
| tps\_task | 132/s | 248/s | 370/s | 543/s |
| ttft\_ms\_p50 | 8 ms | 8 ms | 8 ms | 11 ms |
| ttft\_ms\_p95 | unknown | unknown | unknown | 32.2 ms |
| validation\_ms | 4.52 ms | 4.47 ms | 4.5 ms | 4.56 ms |

### \[SIMULATED\] Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 4 | 8 agents | SIM-01 | accepted | 1.78 s | r-20261224T195711-e784fcbc |  |
| 0 | 5 | 2 agents | SIM-01 | accepted | 1.01 s | r-20261224T195713-285d305d |  |
| 0 | 6 | 4 agents | SIM-01 | accepted | 1.29 s | r-20261224T195714-e14b0d29 |  |
| 0 | 7 | one agent | SIM-01 | accepted | 1.07 s | r-20261224T195716-7aea492a |  |
| 1 | 8 | 4 agents | SIM-01 | accepted | 1.31 s | r-20261224T195717-46b72bc5 |  |
| 1 | 9 | one agent | SIM-01 | accepted | 977 ms | r-20261224T195718-73099fda |  |
| 1 | 10 | 8 agents | SIM-01 | accepted | 1.72 s | r-20261224T195719-3e1f75bb |  |
| 1 | 11 | 2 agents | SIM-01 | accepted | 989 ms | r-20261224T195721-21cced55 |  |
| 2 | 12 | 8 agents | SIM-01 | accepted | 1.76 s | r-20261224T195722-ba9729ff |  |
| 2 | 13 | 2 agents | SIM-01 | accepted | 1.02 s | r-20261224T195724-cd9fc730 |  |
| 2 | 14 | 4 agents | SIM-01 | accepted | 1.48 s | r-20261224T195725-b1850f8c |  |
| 2 | 15 | one agent | SIM-01 | accepted | 980 ms | r-20261224T195727-ad632629 |  |
| 3 | 16 | 8 agents | SIM-01 | accepted | 1.71 s | r-20261224T195728-efa32553 |  |
| 3 | 17 | 2 agents | SIM-01 | accepted | 1.01 s | r-20261224T195730-b62bdf52 |  |
| 3 | 18 | 4 agents | SIM-01 | accepted | 1.27 s | r-20261224T195731-a1cf65c3 |  |
| 3 | 19 | one agent | SIM-01 | accepted | 1.02 s | r-20261224T195732-10859690 |  |
| 4 | 20 | one agent | SIM-01 | accepted | 950 ms | r-20261224T195733-5468a8ee |  |
| 4 | 21 | 4 agents | SIM-01 | accepted | 1.29 s | r-20261224T195734-47f9c2ae |  |
| 4 | 22 | 8 agents | SIM-01 | accepted | 1.77 s | r-20261224T195736-c3e91f4d |  |
| 4 | 23 | 2 agents | SIM-01 | accepted | 1.07 s | r-20261224T195738-9805f414 |  |
| 5 | 24 | 2 agents | SIM-01 | accepted | 1.05 s | r-20261224T195739-eb090906 |  |
| 5 | 25 | 8 agents | SIM-01 | accepted | 1.71 s | r-20261224T195740-8f750469 |  |
| 5 | 26 | 4 agents | SIM-01 | accepted | 1.33 s | r-20261224T195742-12cd45ab |  |
| 5 | 27 | one agent | SIM-01 | accepted | 1.04 s | r-20261224T195743-ada5da01 |  |
| 6 | 28 | 4 agents | SIM-01 | accepted | 1.3 s | r-20261224T195744-3f2253af |  |
| 6 | 29 | 8 agents | SIM-01 | accepted | 1.74 s | r-20261224T195745-a70e78fd |  |
| 6 | 30 | one agent | SIM-01 | accepted | 981 ms | r-20261224T195747-ac1aebd1 |  |
| 6 | 31 | 2 agents | SIM-01 | accepted | 1 s | r-20261224T195748-0b4e2456 |  |
| 7 | 32 | 2 agents | SIM-01 | accepted | 1.03 s | r-20261224T195749-9b3511fd |  |
| 7 | 33 | 4 agents | SIM-01 | accepted | 1.28 s | r-20261224T195751-4dcba8b4 |  |
| 7 | 34 | 8 agents | SIM-01 | accepted | 1.72 s | r-20261224T195752-a89834a7 |  |
| 7 | 35 | one agent | SIM-01 | accepted | 985 ms | r-20261224T195754-8ec552f6 |  |
| 8 | 36 | 4 agents | SIM-01 | accepted | 1.31 s | r-20261224T195755-2bc202c9 |  |
| 8 | 37 | 8 agents | SIM-01 | accepted | 1.74 s | r-20261224T195756-6b78a832 |  |
| 8 | 38 | 2 agents | SIM-01 | accepted | 970 ms | r-20261224T195758-3347b37f |  |
| 8 | 39 | one agent | SIM-01 | accepted | 1.03 s | r-20261224T195759-7f73e24e |  |
| 9 | 40 | 8 agents | SIM-01 | accepted | 1.71 s | r-20261224T195800-15cb32a4 |  |
| 9 | 41 | one agent | SIM-01 | accepted | 1.02 s | r-20261224T195802-21a4b77a |  |
| 9 | 42 | 4 agents | SIM-01 | accepted | 1.43 s | r-20261224T195803-bf2f4280 |  |
| 9 | 43 | 2 agents | SIM-01 | accepted | 1.01 s | r-20261224T195805-2584af3e |  |
| 10 | 44 | 4 agents | SIM-01 | accepted | 1.27 s | r-20261224T195806-0c148492 |  |
| 10 | 45 | one agent | SIM-01 | accepted | 987 ms | r-20261224T195807-f4afc783 |  |
| 10 | 46 | 2 agents | SIM-01 | accepted | 1.01 s | r-20261224T195809-8c5d98d8 |  |
| 10 | 47 | 8 agents | SIM-01 | accepted | 1.73 s | r-20261224T195810-7d4a7f20 |  |
| 11 | 48 | 4 agents | SIM-01 | accepted | 1.54 s | r-20261224T195811-513e13a5 |  |
| 11 | 49 | 2 agents | SIM-01 | accepted | 983 ms | r-20261224T195813-ffb212f7 |  |
| 11 | 50 | 8 agents | SIM-01 | accepted | 1.84 s | r-20261224T195814-b682cd63 |  |
| 11 | 51 | one agent | SIM-01 | accepted | 1.01 s | r-20261224T195816-6ef97bb1 |  |
| 12 | 52 | one agent | SIM-01 | accepted | 1.02 s | r-20261224T195817-73106204 |  |
| 12 | 53 | 8 agents | SIM-01 | accepted | 1.85 s | r-20261224T195818-2bba96a3 |  |
| 12 | 54 | 2 agents | SIM-01 | accepted | 994 ms | r-20261224T195820-42c68b0f |  |
| 12 | 55 | 4 agents | SIM-01 | accepted | 1.27 s | r-20261224T195821-a77eaabe |  |
| 13 | 56 | one agent | SIM-01 | accepted | 1.03 s | r-20261224T195823-9ae79e68 |  |
| 13 | 57 | 2 agents | SIM-01 | accepted | 1.04 s | r-20261224T195824-fa13d5df |  |
| 13 | 58 | 8 agents | SIM-01 | accepted | 1.77 s | r-20261224T195825-f858ba98 |  |
| 13 | 59 | 4 agents | SIM-01 | accepted | 1.31 s | r-20261224T195827-e158e325 |  |
| 14 | 60 | 4 agents | SIM-01 | accepted | 1.29 s | r-20261224T195828-b7a01308 |  |
| 14 | 61 | one agent | SIM-01 | accepted | 975 ms | r-20261224T195829-1c911370 |  |
| 14 | 62 | 2 agents | SIM-01 | accepted | 1.15 s | r-20261224T195831-b6f343c2 |  |
| 14 | 63 | 8 agents | SIM-01 | accepted | 1.8 s | r-20261224T195833-8c84841e |  |

