## \[SIMULATED\] EXP-P16: What Claude Code prints: a stream, text, JSON, a terminal, or the Agent SDK

> [!WARNING]
> SIMULATED: our own provider answered in the place of the model. This says nothing about the quality of the work or the speed of the model.

Expected: All of them are the same Claude Code. The SDK starts Node before, and in a terminal it draws what it does, so both should take somewhat longer than \`claude -p\`. Printing only the answer into a log saves some hundreds of lines of JSON, which nobody should notice.

### \[SIMULATED\] claude -p, text into a log, in the tasks to develop with: reject

- yes: 15 blocks have runs that count
- not sure: accepted: 15 of 15 against 15 of 15 of the baseline. The difference is 0.0% (from -29.4% to 29.4%, at 98.8%), and it may be 5.0% worse. To show that takes about 119 runs of each arm, if both are equally good
- NO: \`tvc\_ms\` is 1.00x (from 0.97x to 1.03x, at 98.8%) as good, which improves it by 0.4% (from -3.3% to 3.3%, at 98.8%). More than 5.0% was asked
- yes: an accepted task costs 1.00x (from 1.00x to 1.00x, at 98.8%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

### \[SIMULATED\] claude -p, JSON into a log, in the tasks to develop with: reject

- yes: 15 blocks have runs that count
- not sure: accepted: 15 of 15 against 15 of 15 of the baseline. The difference is 0.0% (from -29.4% to 29.4%, at 98.8%), and it may be 5.0% worse. To show that takes about 119 runs of each arm, if both are equally good
- NO: \`tvc\_ms\` is 1.01x (from 1.00x to 1.03x, at 98.8%) as good, which improves it by 1.0% (from -0.3% to 3.0%, at 98.8%). More than 5.0% was asked
- yes: an accepted task costs 1.00x (from 1.00x to 1.00x, at 98.8%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

### \[SIMULATED\] in a terminal, in the tasks to develop with: reject

- yes: 15 blocks have runs that count
- not sure: accepted: 15 of 15 against 15 of 15 of the baseline. The difference is 0.0% (from -29.4% to 29.4%, at 98.8%), and it may be 5.0% worse. To show that takes about 119 runs of each arm, if both are equally good
- NO: \`tvc\_ms\` is 0.68x (from 0.67x to 0.70x, at 98.8%) as good, which improves it by -46.1% (from -49.4% to -42.3%, at 98.8%). More than 5.0% was asked
- yes: an accepted task costs 1.04x (from 1.04x to 1.04x, at 98.8%) as much, and it may cost 1.10x
- the plans were not the same: \`requests\` 22 (from 22 to 22, in 15 runs) with the baseline and 23 (from 23 to 23, in 15 runs) with the candidate. Claude chooses them, so some of the difference can be of the plan and not of what was changed. Among the runs with the same number of agents, 15 of the baseline and 15 of the candidate, it is 0.68x as good (from 0.67x to 0.70x)
- the provider was simulated: this says nothing about the quality of the work

### \[SIMULATED\] Agent SDK, in the tasks to develop with: reject

- yes: 15 blocks have runs that count
- not sure: accepted: 15 of 15 against 15 of 15 of the baseline. The difference is 0.0% (from -29.4% to 29.4%, at 98.8%), and it may be 5.0% worse. To show that takes about 119 runs of each arm, if both are equally good
- NO: \`tvc\_ms\` is 0.94x (from 0.92x to 0.96x, at 98.8%) as good, which improves it by -6.3% (from -8.3% to -4.0%, at 98.8%). More than 5.0% was asked
- yes: an accepted task costs 1.00x (from 1.00x to 1.00x, at 98.8%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

- there are 4 candidates, so each interval is at 98.75% for all of them together to be at 95%

### \[SIMULATED\] Arms, by tvc\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| claude -p | baseline | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 1.47 s \[1.46 s to 1.48 s\] | 15 of 20 runs | 15 of 100 runs | 0 |
| claude -p, text into a log | candidate | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 1.47 s \[1.44 s to 1.51 s\] | 15 of 20 runs | 15 of 100 runs | 0 |
| claude -p, JSON into a log | candidate | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 1.46 s \[1.45 s to 1.47 s\] | 15 of 20 runs | 15 of 100 runs | 0 |
| in a terminal | candidate | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 2.15 s \[2.11 s to 2.18 s\] | 15 of 20 runs | 15 of 100 runs | 0 |
| Agent SDK | candidate | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 1.57 s \[1.55 s to 1.58 s\] | 15 of 20 runs | 15 of 100 runs | 0 |

### \[SIMULATED\] How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| claude -p | 1.45 s | 1.6 s | 26.3 ms | 14 ms | 1.48 s | \$0.0364 | 112,478 | \~2,425/h | 15 accepted |
| claude -p, text into a log | 1.41 s | 1.68 s | 57.1 ms | 27.5 ms | 1.49 s | \$0.0364 | 112,478 | \~2,422/h | 15 accepted |
| claude -p, JSON into a log | 1.41 s | 1.65 s | 22.4 ms | 13.2 ms | 1.47 s | \$0.0364 | 112,478 | \~2,452/h | 15 accepted |
| in a terminal | 2.06 s | 2.95 s | 65.3 ms | 30.7 ms | 2.22 s | \$0.0378 | 117,581 | \~1,623/h | 15 accepted |
| Agent SDK | 1.53 s | 1.94 s | 31 ms | 15 ms | 1.59 s | \$0.0364 | 112,478 | \~2,266/h | 15 accepted |

### \[SIMULATED\] claude -p, text into a log against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 15 of 15 | 15 of 15 | 1.47 s | 1.47 s | 1.00x \[0.97x to 1.03x\] | 1.00x \[0.95x to 1.03x\] |
| all, geometric mean | 15 of 15 | 15 of 15 |  |  | 1.00x \[0.97x to 1.03x\] | 1.00x \[0.95x to 1.03x\] |

### \[SIMULATED\] claude -p, JSON into a log against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 15 of 15 | 15 of 15 | 1.47 s | 1.46 s | 1.01x \[1.00x to 1.03x\] | 1.01x \[0.98x to 1.04x\] |
| all, geometric mean | 15 of 15 | 15 of 15 |  |  | 1.01x \[1.00x to 1.03x\] | 1.01x \[0.98x to 1.04x\] |

### \[SIMULATED\] in a terminal against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 15 of 15 | 15 of 15 | 1.47 s | 2.15 s | 0.68x \[0.67x to 0.70x\] | 0.67x \[0.60x to 0.70x\] |
| all, geometric mean | 15 of 15 | 15 of 15 |  |  | 0.68x \[0.67x to 0.70x\] | 0.67x \[0.60x to 0.70x\] |

### \[SIMULATED\] Agent SDK against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 15 of 15 | 15 of 15 | 1.47 s | 1.57 s | 0.94x \[0.92x to 0.96x\] | 0.93x \[0.87x to 0.96x\] |
| all, geometric mean | 15 of 15 | 15 of 15 |  |  | 0.94x \[0.92x to 0.96x\] | 0.93x \[0.87x to 0.96x\] |

### \[SIMULATED\] How the machine was

| arm | processors, median | memory, median of the most | swap, median of the most | memory pressure, the worst | heat, the worst | temperature, the most |
|---|---:|---:|---:|---|---|---:|
| claude -p | 48.6% | 1.51 GiB | 0 B | normal in all 15 | unknown | unknown |
| claude -p, text into a log | 24.4% | 1.49 GiB | 0 B | normal in all 15 | unknown | unknown |
| claude -p, JSON into a log | 38.1% | 1.51 GiB | 0 B | normal in all 15 | unknown | unknown |
| in a terminal | 31.7% | 1.56 GiB | 0 B | normal in all 15 | unknown | unknown |
| Agent SDK | 26.5% | 1.52 GiB | 0 B | normal in all 15 | unknown | unknown |

### \[SIMULATED\] Other metrics: medians of accepted runs

| metric | claude -p | claude -p, text into a log | claude -p, JSON into a log | in a terminal | Agent SDK |
|---|---:|---:|---:|---:|---:|
| agents | 0 | 0 | 0 | 0 | 0 |
| agents\_peak | 0 | 0 | 0 | 0 | 0 |
| cache\_read\_tokens | 110,000 | 110,000 | 110,000 | 115,000 | 110,000 |
| cache\_share | 98% | 98% | 98% | 98% | 98% |
| cache\_write\_tokens | 0 | 0 | 0 | 0 | 0 |
| cost\_usd | \$0.0364 | \$0.0364 | \$0.0364 | \$0.0378 | \$0.0364 |
| cpu\_ratio | 48.6% | 24.4% | 38.1% | 31.7% | 26.5% |
| first\_delivery\_ms | 1.33 s | 1.32 s | 1.32 s | 1.91 s | 1.42 s |
| input\_tokens | 2,200 | 2,200 | 2,200 | 2,300 | 2,200 |
| max\_rss\_bytes | 233 MiB | 242 MiB | 241 MiB | 280 MiB | 292 MiB |
| memory\_pressure\_ratio | 0% | 0% | 0% | 0% | 0% |
| memory\_pressure\_worst | normal | normal | normal | normal | normal |
| memory\_used\_bytes | 1.51 GiB | 1.49 GiB | 1.51 GiB | 1.56 GiB | 1.52 GiB |
| output\_tokens | 278 | 278 | 278 | 281 | 278 |
| phase\_generation\_ms | 37.1 ms | 33.1 ms | 31.1 ms | 60.7 ms | 39.1 ms |
| phase\_hooks\_ms | 0 ms | 5 ms | 5 ms | 14 ms | 0 ms |
| phase\_mcp\_ms | 0 ms | 0 ms | 0 ms | 0 ms | 0 ms |
| phase\_runtime\_ms | 360 ms | 344 ms | 350 ms | 897 ms | 459 ms |
| phase\_tools\_ms | 875 ms | 877 ms | 875 ms | 948 ms | 845 ms |
| phase\_waiting\_ms | 168 ms | 165 ms | 166 ms | 182 ms | 173 ms |
| requests | 22 | 22 | 22 | 23 | 22 |
| requests\_failed | 0 | 0 | 0 | 0 | 0 |
| retries | 0 | 0 | 0 | 0 | 0 |
| swap\_used\_bytes | 0 B | 0 B | 0 B | 0 B | 0 B |
| throttled | 0 | 0 | 0 | 0 | 0 |
| tps\_active | 2,910/s | 3,336/s | 3,337/s | 2,393/s | 2,689/s |
| tps\_task | 189/s | 189/s | 191/s | 131/s | 178/s |
| ttft\_ms\_p50 | 8 ms | 7.5 ms | 7.5 ms | 8 ms | 8 ms |
| ttft\_ms\_p95 | 8 ms | 8 ms | 8 ms | 9.9 ms | 9.9 ms |
| validation\_ms | 4.13 ms | 3.98 ms | 4.08 ms | 4.22 ms | 4.02 ms |

### \[SIMULATED\] Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 5 | Agent SDK | SIM-01 | accepted | 1.54 s | r-20261225T055940-423912f4 |  |
| 0 | 6 | claude -p, text into a log | SIM-01 | accepted | 1.44 s | r-20261225T055942-e0f7ce1a |  |
| 0 | 7 | claude -p, JSON into a log | SIM-01 | accepted | 1.41 s | r-20261225T055943-43d1807b |  |
| 0 | 8 | in a terminal | SIM-01 | accepted | 2.06 s | r-20261225T055945-866e5846 |  |
| 0 | 9 | claude -p | SIM-01 | accepted | 1.54 s | r-20261225T055947-23faad7c |  |
| 1 | 10 | claude -p, JSON into a log | SIM-01 | accepted | 1.44 s | r-20261225T055948-c6c8e33f |  |
| 1 | 11 | claude -p | SIM-01 | accepted | 1.46 s | r-20261225T055950-ed291074 |  |
| 1 | 12 | in a terminal | SIM-01 | accepted | 2.12 s | r-20261225T055951-ab838a97 |  |
| 1 | 13 | Agent SDK | SIM-01 | accepted | 1.57 s | r-20261225T055954-545df272 |  |
| 1 | 14 | claude -p, text into a log | SIM-01 | accepted | 1.51 s | r-20261225T055955-771cc489 |  |
| 2 | 15 | Agent SDK | SIM-01 | accepted | 1.94 s | r-20261225T055957-61469929 |  |
| 2 | 16 | claude -p, JSON into a log | SIM-01 | accepted | 1.51 s | r-20261225T055959-de830a1c |  |
| 2 | 17 | claude -p, text into a log | SIM-01 | accepted | 1.46 s | r-20261225T060000-ad390203 |  |
| 2 | 18 | in a terminal | SIM-01 | accepted | 2.1 s | r-20261225T060002-9b5b987f |  |
| 2 | 19 | claude -p | SIM-01 | accepted | 1.48 s | r-20261225T060004-64017f58 |  |
| 3 | 20 | Agent SDK | SIM-01 | accepted | 1.55 s | r-20261225T060006-3c41af9a |  |
| 3 | 21 | claude -p, text into a log | SIM-01 | accepted | 1.44 s | r-20261225T060007-6ad7d4af |  |
| 3 | 22 | in a terminal | SIM-01 | accepted | 2.95 s | r-20261225T060009-2105b2a1 |  |
| 3 | 23 | claude -p, JSON into a log | SIM-01 | accepted | 1.46 s | r-20261225T060012-a3e459d0 |  |
| 3 | 24 | claude -p | SIM-01 | accepted | 1.5 s | r-20261225T060015-16cae7cd |  |
| 4 | 25 | Agent SDK | SIM-01 | accepted | 1.58 s | r-20261225T060017-18af5b74 |  |
| 4 | 26 | claude -p | SIM-01 | accepted | 1.46 s | r-20261225T060019-097fda6e |  |
| 4 | 27 | in a terminal | SIM-01 | accepted | 2.17 s | r-20261225T060020-145c1657 |  |
| 4 | 28 | claude -p, JSON into a log | SIM-01 | accepted | 1.46 s | r-20261225T060022-0cf4f5b3 |  |
| 4 | 29 | claude -p, text into a log | SIM-01 | accepted | 1.44 s | r-20261225T060024-1e25ef9d |  |
| 5 | 30 | claude -p, text into a log | SIM-01 | accepted | 1.41 s | r-20261225T060025-6c2f09f4 |  |
| 5 | 31 | claude -p, JSON into a log | SIM-01 | accepted | 1.46 s | r-20261225T060027-23ce95b4 |  |
| 5 | 32 | Agent SDK | SIM-01 | accepted | 1.55 s | r-20261225T060028-e844bf54 |  |
| 5 | 33 | in a terminal | SIM-01 | accepted | 2.15 s | r-20261225T060030-f0189134 |  |
| 5 | 34 | claude -p | SIM-01 | accepted | 1.47 s | r-20261225T060032-f41ddce7 |  |
| 6 | 35 | in a terminal | SIM-01 | accepted | 2.11 s | r-20261225T060034-565116d5 |  |
| 6 | 36 | claude -p, JSON into a log | SIM-01 | accepted | 1.45 s | r-20261225T060036-775389db |  |
| 6 | 37 | Agent SDK | SIM-01 | accepted | 1.53 s | r-20261225T060038-5c880f67 |  |
| 6 | 38 | claude -p | SIM-01 | accepted | 1.49 s | r-20261225T060039-23383ff8 |  |
| 6 | 39 | claude -p, text into a log | SIM-01 | accepted | 1.43 s | r-20261225T060041-70d888d6 |  |
| 7 | 40 | claude -p, text into a log | SIM-01 | accepted | 1.6 s | r-20261225T060042-113a0925 |  |
| 7 | 41 | claude -p, JSON into a log | SIM-01 | accepted | 1.42 s | r-20261225T060044-0be180c7 |  |
| 7 | 42 | in a terminal | SIM-01 | accepted | 2.18 s | r-20261225T060045-0a5afbc7 |  |
| 7 | 43 | Agent SDK | SIM-01 | accepted | 1.58 s | r-20261225T060048-df3dcc6e |  |
| 7 | 44 | claude -p | SIM-01 | accepted | 1.46 s | r-20261225T060049-fa027b27 |  |
| 8 | 45 | claude -p, JSON into a log | SIM-01 | accepted | 1.42 s | r-20261225T060051-1fdfa6a0 |  |
| 8 | 46 | in a terminal | SIM-01 | accepted | 2.15 s | r-20261225T060052-27a10618 |  |
| 8 | 47 | claude -p | SIM-01 | accepted | 1.6 s | r-20261225T060055-31139950 |  |
| 8 | 48 | Agent SDK | SIM-01 | accepted | 1.56 s | r-20261225T060056-7bf36acc |  |
| 8 | 49 | claude -p, text into a log | SIM-01 | accepted | 1.48 s | r-20261225T060058-5c42306d |  |
| 9 | 50 | Agent SDK | SIM-01 | accepted | 1.55 s | r-20261225T060059-ea40d058 |  |
| 9 | 51 | claude -p, JSON into a log | SIM-01 | accepted | 1.46 s | r-20261225T060101-f7fa4ab4 |  |
| 9 | 52 | claude -p | SIM-01 | accepted | 1.48 s | r-20261225T060103-5fcd4b4d |  |
| 9 | 53 | in a terminal | SIM-01 | accepted | 2.14 s | r-20261225T060104-544f439f |  |
| 9 | 54 | claude -p, text into a log | SIM-01 | accepted | 1.49 s | r-20261225T060106-4cca739f |  |
| 10 | 55 | in a terminal | SIM-01 | accepted | 2.48 s | r-20261225T060108-1ac14e22 |  |
| 10 | 56 | claude -p, JSON into a log | SIM-01 | accepted | 1.47 s | r-20261225T060110-82916a72 |  |
| 10 | 57 | claude -p | SIM-01 | accepted | 1.47 s | r-20261225T060112-b8ea7b62 |  |
| 10 | 58 | claude -p, text into a log | SIM-01 | accepted | 1.49 s | r-20261225T060114-cb4b5fe8 |  |
| 10 | 59 | Agent SDK | SIM-01 | accepted | 1.56 s | r-20261225T060115-d758f2d5 |  |
| 11 | 60 | claude -p, text into a log | SIM-01 | accepted | 1.46 s | r-20261225T060117-df882f96 |  |
| 11 | 61 | in a terminal | SIM-01 | accepted | 2.18 s | r-20261225T060118-ff268ea1 |  |
| 11 | 62 | claude -p, JSON into a log | SIM-01 | accepted | 1.51 s | r-20261225T060121-8f5f27f7 |  |
| 11 | 63 | Agent SDK | SIM-01 | accepted | 1.59 s | r-20261225T060122-b7659918 |  |
| 11 | 64 | claude -p | SIM-01 | accepted | 1.46 s | r-20261225T060124-5e613636 |  |
| 12 | 65 | claude -p, text into a log | SIM-01 | accepted | 1.47 s | r-20261225T060125-42c253b1 |  |
| 12 | 66 | claude -p | SIM-01 | accepted | 1.47 s | r-20261225T060127-1116dec9 |  |
| 12 | 67 | in a terminal | SIM-01 | accepted | 2.19 s | r-20261225T060128-1af4be9c |  |
| 12 | 68 | Agent SDK | SIM-01 | accepted | 1.59 s | r-20261225T060131-f2be435f |  |
| 12 | 69 | claude -p, JSON into a log | SIM-01 | accepted | 1.65 s | r-20261225T060132-d32647ea |  |
| 13 | 70 | claude -p | SIM-01 | accepted | 1.48 s | r-20261225T060134-237b6bea |  |
| 13 | 71 | claude -p, text into a log | SIM-01 | accepted | 1.52 s | r-20261225T060136-c643666e |  |
| 13 | 72 | Agent SDK | SIM-01 | accepted | 1.58 s | r-20261225T060137-a07c5c42 |  |
| 13 | 73 | in a terminal | SIM-01 | accepted | 2.18 s | r-20261225T060139-5a1c03a7 |  |
| 13 | 74 | claude -p, JSON into a log | SIM-01 | accepted | 1.45 s | r-20261225T060141-d0298412 |  |
| 14 | 75 | claude -p, JSON into a log | SIM-01 | accepted | 1.45 s | r-20261225T060143-ff06f4e0 |  |
| 14 | 76 | claude -p | SIM-01 | accepted | 1.45 s | r-20261225T060144-7bec08e5 |  |
| 14 | 77 | Agent SDK | SIM-01 | accepted | 1.57 s | r-20261225T060146-431ca4a4 |  |
| 14 | 78 | claude -p, text into a log | SIM-01 | accepted | 1.68 s | r-20261225T060147-db8dc8f5 |  |
| 14 | 79 | in a terminal | SIM-01 | accepted | 2.1 s | r-20261225T060149-7d5bdc19 |  |

