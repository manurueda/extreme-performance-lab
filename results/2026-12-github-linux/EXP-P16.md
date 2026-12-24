## \[SIMULATED\] EXP-P16: What Claude Code prints: a stream, text, JSON, a terminal, or the Agent SDK

> [!WARNING]
> SIMULATED: our own provider answered in the place of the model. This says nothing about the quality of the work or the speed of the model.

Expected: All of them are the same Claude Code. The SDK starts Node before, and in a terminal it draws what it does, so both should take somewhat longer than \`claude -p\`. Printing only the answer into a log saves some hundreds of lines of JSON, which nobody should notice.

### \[SIMULATED\] claude -p, text into a log, in the tasks to develop with: reject

- yes: 15 blocks have runs that count
- not sure: accepted: 15 of 15 against 15 of 15 of the baseline. The difference is 0.0% (from -29.4% to 29.4%, at 98.8%), and it may be 5.0% worse. To show that takes about 119 runs of each arm, if both are equally good
- NO: \`tvc\_ms\` is 1.00x (from 0.98x to 1.02x, at 98.8%) as good, which improves it by 0.4% (from -1.6% to 2.4%, at 98.8%). More than 5.0% was asked
- yes: an accepted task costs 1.00x (from 1.00x to 1.00x, at 98.8%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

### \[SIMULATED\] claude -p, JSON into a log, in the tasks to develop with: reject

- yes: 15 blocks have runs that count
- not sure: accepted: 15 of 15 against 15 of 15 of the baseline. The difference is 0.0% (from -29.4% to 29.4%, at 98.8%), and it may be 5.0% worse. To show that takes about 119 runs of each arm, if both are equally good
- NO: \`tvc\_ms\` is 0.99x (from 0.97x to 1.02x, at 98.8%) as good, which improves it by -0.8% (from -3.1% to 1.6%, at 98.8%). More than 5.0% was asked
- yes: an accepted task costs 1.00x (from 1.00x to 1.00x, at 98.8%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

### \[SIMULATED\] in a terminal, in the tasks to develop with: reject

- yes: 15 blocks have runs that count
- not sure: accepted: 15 of 15 against 15 of 15 of the baseline. The difference is 0.0% (from -29.4% to 29.4%, at 98.8%), and it may be 5.0% worse. To show that takes about 119 runs of each arm, if both are equally good
- NO: \`tvc\_ms\` is 0.61x (from 0.60x to 0.62x, at 98.8%) as good, which improves it by -63.9% (from -67.3% to -61.9%, at 98.8%). More than 5.0% was asked
- yes: an accepted task costs 1.04x (from 1.04x to 1.04x, at 98.8%) as much, and it may cost 1.10x
- the plans were not the same: \`requests\` 22 (from 22 to 22, in 15 runs) with the baseline and 23 (from 23 to 23, in 15 runs) with the candidate. Claude chooses them, so some of the difference can be of the plan and not of what was changed. Among the runs with the same number of agents, 15 of the baseline and 15 of the candidate, it is 0.61x as good (from 0.60x to 0.62x)
- the provider was simulated: this says nothing about the quality of the work

### \[SIMULATED\] Agent SDK, in the tasks to develop with: reject

- yes: 15 blocks have runs that count
- not sure: accepted: 15 of 15 against 15 of 15 of the baseline. The difference is 0.0% (from -29.4% to 29.4%, at 98.8%), and it may be 5.0% worse. To show that takes about 119 runs of each arm, if both are equally good
- NO: \`tvc\_ms\` is 0.92x (from 0.91x to 0.94x, at 98.8%) as good, which improves it by -8.3% (from -10.0% to -6.3%, at 98.8%). More than 5.0% was asked
- yes: an accepted task costs 1.00x (from 1.00x to 1.00x, at 98.8%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

- there are 4 candidates, so each interval is at 98.75% for all of them together to be at 95%

### \[SIMULATED\] Arms, by tvc\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| claude -p | baseline | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 1.82 s \[1.8 s to 1.84 s\] | 15 of 20 runs | 15 of 100 runs | 0 |
| claude -p, text into a log | candidate | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 1.81 s \[1.79 s to 1.83 s\] | 15 of 20 runs | 15 of 100 runs | 0 |
| claude -p, JSON into a log | candidate | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 1.83 s \[1.81 s to 1.85 s\] | 15 of 20 runs | 15 of 100 runs | 0 |
| in a terminal | candidate | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 2.98 s \[2.97 s to 3 s\] | 15 of 20 runs | 15 of 100 runs | 0 |
| Agent SDK | candidate | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 1.97 s \[1.95 s to 1.98 s\] | 15 of 20 runs | 15 of 100 runs | 0 |

### \[SIMULATED\] How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| claude -p | 1.78 s | 2.1 s | 39.3 ms | 20.4 ms | 1.84 s | \$0.0364 | 112,478 | \~1,960/h | 15 accepted |
| claude -p, text into a log | 1.78 s | 1.91 s | 39.2 ms | 19.9 ms | 1.82 s | \$0.0364 | 112,478 | \~1,978/h | 15 accepted |
| claude -p, JSON into a log | 1.78 s | 1.88 s | 54.9 ms | 26.1 ms | 1.83 s | \$0.0364 | 112,478 | \~1,972/h | 15 accepted |
| in a terminal | 2.94 s | 3.54 s | 36.1 ms | 14.4 ms | 3.03 s | \$0.0378 | 117,581 | \~1,190/h | 15 accepted |
| Agent SDK | 1.9 s | 2.12 s | 33.3 ms | 20.8 ms | 1.97 s | \$0.0364 | 112,478 | \~1,825/h | 15 accepted |

### \[SIMULATED\] claude -p, text into a log against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 15 of 15 | 15 of 15 | 1.82 s | 1.81 s | 1.00x \[0.98x to 1.02x\] | 1.01x \[0.99x to 1.06x\] |
| all, geometric mean | 15 of 15 | 15 of 15 |  |  | 1.00x \[0.98x to 1.02x\] | 1.01x \[0.99x to 1.06x\] |

### \[SIMULATED\] claude -p, JSON into a log against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 15 of 15 | 15 of 15 | 1.82 s | 1.83 s | 0.99x \[0.97x to 1.02x\] | 1.01x \[0.99x to 1.07x\] |
| all, geometric mean | 15 of 15 | 15 of 15 |  |  | 0.99x \[0.97x to 1.02x\] | 1.01x \[0.99x to 1.07x\] |

### \[SIMULATED\] in a terminal against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 15 of 15 | 15 of 15 | 1.82 s | 2.98 s | 0.61x \[0.60x to 0.62x\] | 0.61x \[0.58x to 0.63x\] |
| all, geometric mean | 15 of 15 | 15 of 15 |  |  | 0.61x \[0.60x to 0.62x\] | 0.61x \[0.58x to 0.63x\] |

### \[SIMULATED\] Agent SDK against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 15 of 15 | 15 of 15 | 1.82 s | 1.97 s | 0.92x \[0.91x to 0.94x\] | 0.93x \[0.91x to 0.97x\] |
| all, geometric mean | 15 of 15 | 15 of 15 |  |  | 0.92x \[0.91x to 0.94x\] | 0.93x \[0.91x to 0.97x\] |

### \[SIMULATED\] How the machine was

| arm | processors, median | memory, median of the most | swap, median of the most | memory pressure, the worst | heat, the worst | temperature, the most |
|---|---:|---:|---:|---|---|---:|
| claude -p | 38.5% | 1.42 GiB | 0 B | normal in all 15 | unknown | unknown |
| claude -p, text into a log | 40.9% | 1.42 GiB | 0 B | normal in all 15 | unknown | unknown |
| claude -p, JSON into a log | 43.9% | 1.44 GiB | 0 B | normal in all 15 | unknown | unknown |
| in a terminal | 40.9% | 1.49 GiB | 0 B | normal in all 15 | unknown | unknown |
| Agent SDK | 36.3% | 1.45 GiB | 0 B | normal in all 15 | unknown | unknown |

### \[SIMULATED\] Other metrics: medians of accepted runs

| metric | claude -p | claude -p, text into a log | claude -p, JSON into a log | in a terminal | Agent SDK |
|---|---:|---:|---:|---:|---:|
| agents | 0 | 0 | 0 | 0 | 0 |
| agents\_peak | 0 | 0 | 0 | 0 | 0 |
| cache\_read\_tokens | 110,000 | 110,000 | 110,000 | 115,000 | 110,000 |
| cache\_share | 98% | 98% | 98% | 98% | 98% |
| cache\_write\_tokens | 0 | 0 | 0 | 0 | 0 |
| cost\_usd | \$0.0364 | \$0.0364 | \$0.0364 | \$0.0378 | \$0.0364 |
| cpu\_ratio | 38.5% | 40.9% | 43.9% | 40.9% | 36.3% |
| first\_delivery\_ms | 1.68 s | 1.66 s | 1.66 s | 2.36 s | 1.78 s |
| input\_tokens | 2,200 | 2,200 | 2,200 | 2,300 | 2,200 |
| max\_rss\_bytes | 233 MiB | 229 MiB | 230 MiB | 289 MiB | 291 MiB |
| memory\_pressure\_ratio | 0% | 0% | 0% | 0% | 0% |
| memory\_pressure\_worst | normal | normal | normal | normal | normal |
| memory\_used\_bytes | 1.42 GiB | 1.42 GiB | 1.44 GiB | 1.49 GiB | 1.45 GiB |
| output\_tokens | 278 | 278 | 278 | 281 | 278 |
| phase\_generation\_ms | 48.3 ms | 44 ms | 45 ms | 86.4 ms | 52.6 ms |
| phase\_hooks\_ms | 0 ms | 6 ms | 6 ms | 17 ms | 0 ms |
| phase\_mcp\_ms | 0 ms | 0 ms | 0 ms | 0 ms | 0 ms |
| phase\_runtime\_ms | 417 ms | 425 ms | 423 ms | 1.4 s | 570 ms |
| phase\_tools\_ms | 1.14 s | 1.13 s | 1.13 s | 1.24 s | 1.1 s |
| phase\_waiting\_ms | 173 ms | 170 ms | 169 ms | 186 ms | 181 ms |
| requests | 22 | 22 | 22 | 23 | 22 |
| requests\_failed | 0 | 0 | 0 | 0 | 0 |
| retries | 0 | 0 | 0 | 0 | 0 |
| swap\_used\_bytes | 0 B | 0 B | 0 B | 0 B | 0 B |
| throttled | 0 | 0 | 0 | 0 | 0 |
| tps\_active | 2,277/s | 2,514/s | 2,512/s | 1,780/s | 2,074/s |
| tps\_peak\_1s | 236/s (in 6 of 15) | unknown | unknown | unknown | unknown |
| tps\_task | 153/s | 153/s | 152/s | 94.3/s | 141/s |
| ttft\_ms\_p50 | 8 ms | 8 ms | 8 ms | 8 ms | 8 ms |
| ttft\_ms\_p95 | 8.95 ms | 8.95 ms | 8 ms | 10.8 ms | 11.8 ms |
| validation\_ms | 5.72 ms | 5.76 ms | 5.65 ms | 5.38 ms | 5.64 ms |

### \[SIMULATED\] Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 5 | Agent SDK | SIM-01 | accepted | 1.99 s | r-20261224T233647-28c74d48 |  |
| 0 | 6 | claude -p, text into a log | SIM-01 | accepted | 1.81 s | r-20261224T233649-8bad8a75 |  |
| 0 | 7 | claude -p, JSON into a log | SIM-01 | accepted | 1.79 s | r-20261224T233651-f034b5ff |  |
| 0 | 8 | in a terminal | SIM-01 | accepted | 2.98 s | r-20261224T233653-c4726235 |  |
| 0 | 9 | claude -p | SIM-01 | accepted | 1.82 s | r-20261224T233656-3c361bf1 |  |
| 1 | 10 | claude -p, JSON into a log | SIM-01 | accepted | 1.78 s | r-20261224T233658-fec53ab1 |  |
| 1 | 11 | claude -p | SIM-01 | accepted | 1.8 s | r-20261224T233700-a1eae4d7 |  |
| 1 | 12 | in a terminal | SIM-01 | accepted | 3.54 s | r-20261224T233702-94a23387 |  |
| 1 | 13 | Agent SDK | SIM-01 | accepted | 2.12 s | r-20261224T233706-8a71e612 |  |
| 1 | 14 | claude -p, text into a log | SIM-01 | accepted | 1.91 s | r-20261224T233708-0cc6b66e |  |
| 2 | 15 | Agent SDK | SIM-01 | accepted | 2.05 s | r-20261224T233710-7c7bcbea |  |
| 2 | 16 | claude -p, JSON into a log | SIM-01 | accepted | 1.87 s | r-20261224T233712-d244c568 |  |
| 2 | 17 | claude -p, text into a log | SIM-01 | accepted | 1.78 s | r-20261224T233714-b8f73418 |  |
| 2 | 18 | in a terminal | SIM-01 | accepted | 2.98 s | r-20261224T233716-00ca1227 |  |
| 2 | 19 | claude -p | SIM-01 | accepted | 1.8 s | r-20261224T233719-3401df8f |  |
| 3 | 20 | Agent SDK | SIM-01 | accepted | 1.93 s | r-20261224T233721-e48223dc |  |
| 3 | 21 | claude -p, text into a log | SIM-01 | accepted | 1.79 s | r-20261224T233723-fb6a064a |  |
| 3 | 22 | in a terminal | SIM-01 | accepted | 2.98 s | r-20261224T233725-ee8f9ba1 |  |
| 3 | 23 | claude -p, JSON into a log | SIM-01 | accepted | 1.84 s | r-20261224T233728-50763c9f |  |
| 3 | 24 | claude -p | SIM-01 | accepted | 1.89 s | r-20261224T233730-585810b8 |  |
| 4 | 25 | Agent SDK | SIM-01 | accepted | 1.97 s | r-20261224T233732-2124ef0d |  |
| 4 | 26 | claude -p | SIM-01 | accepted | 2.1 s | r-20261224T233734-57921901 |  |
| 4 | 27 | in a terminal | SIM-01 | accepted | 2.94 s | r-20261224T233736-4c5bedc0 |  |
| 4 | 28 | claude -p, JSON into a log | SIM-01 | accepted | 1.78 s | r-20261224T233739-ebe5dd16 |  |
| 4 | 29 | claude -p, text into a log | SIM-01 | accepted | 1.83 s | r-20261224T233741-657acf1f |  |
| 5 | 30 | claude -p, text into a log | SIM-01 | accepted | 1.86 s | r-20261224T233743-8b9477fd |  |
| 5 | 31 | claude -p, JSON into a log | SIM-01 | accepted | 1.81 s | r-20261224T233745-cad7f0d4 |  |
| 5 | 32 | Agent SDK | SIM-01 | accepted | 1.98 s | r-20261224T233747-adec831b |  |
| 5 | 33 | in a terminal | SIM-01 | accepted | 3 s | r-20261224T233749-485f1b4c |  |
| 5 | 34 | claude -p | SIM-01 | accepted | 1.84 s | r-20261224T233752-ba1e11d9 |  |
| 6 | 35 | in a terminal | SIM-01 | accepted | 2.97 s | r-20261224T233754-7c6d8483 |  |
| 6 | 36 | claude -p, JSON into a log | SIM-01 | accepted | 1.85 s | r-20261224T233757-9ed19ce7 |  |
| 6 | 37 | Agent SDK | SIM-01 | accepted | 1.95 s | r-20261224T233759-86245f4d |  |
| 6 | 38 | claude -p | SIM-01 | accepted | 1.8 s | r-20261224T233801-927dbf09 |  |
| 6 | 39 | claude -p, text into a log | SIM-01 | accepted | 1.83 s | r-20261224T233803-7651c67e |  |
| 7 | 40 | claude -p, text into a log | SIM-01 | accepted | 1.83 s | r-20261224T233805-cd65f014 |  |
| 7 | 41 | claude -p, JSON into a log | SIM-01 | accepted | 1.79 s | r-20261224T233807-5b53ebe7 |  |
| 7 | 42 | in a terminal | SIM-01 | accepted | 2.98 s | r-20261224T233808-7960e774 |  |
| 7 | 43 | Agent SDK | SIM-01 | accepted | 1.95 s | r-20261224T233812-7863e167 |  |
| 7 | 44 | claude -p | SIM-01 | accepted | 1.78 s | r-20261224T233814-9243c135 |  |
| 8 | 45 | claude -p, JSON into a log | SIM-01 | accepted | 1.85 s | r-20261224T233815-8d2afce3 |  |
| 8 | 46 | in a terminal | SIM-01 | accepted | 3.06 s | r-20261224T233817-8f144c31 |  |
| 8 | 47 | claude -p | SIM-01 | accepted | 1.84 s | r-20261224T233821-c0583027 |  |
| 8 | 48 | Agent SDK | SIM-01 | accepted | 1.98 s | r-20261224T233822-8346d660 |  |
| 8 | 49 | claude -p, text into a log | SIM-01 | accepted | 1.79 s | r-20261224T233825-ef3e897a |  |
| 9 | 50 | Agent SDK | SIM-01 | accepted | 1.96 s | r-20261224T233826-624cec4b |  |
| 9 | 51 | claude -p, JSON into a log | SIM-01 | accepted | 1.81 s | r-20261224T233828-5187fd94 |  |
| 9 | 52 | claude -p | SIM-01 | accepted | 1.8 s | r-20261224T233830-e001ec91 |  |
| 9 | 53 | in a terminal | SIM-01 | accepted | 3.06 s | r-20261224T233832-7a4003cf |  |
| 9 | 54 | claude -p, text into a log | SIM-01 | accepted | 1.79 s | r-20261224T233835-66777ce4 |  |
| 10 | 55 | in a terminal | SIM-01 | accepted | 3.02 s | r-20261224T233837-cf047c18 |  |
| 10 | 56 | claude -p, JSON into a log | SIM-01 | accepted | 1.83 s | r-20261224T233840-8a8e4f80 |  |
| 10 | 57 | claude -p | SIM-01 | accepted | 1.83 s | r-20261224T233842-a73c0a80 |  |
| 10 | 58 | claude -p, text into a log | SIM-01 | accepted | 1.83 s | r-20261224T233844-abc0a03b |  |
| 10 | 59 | Agent SDK | SIM-01 | accepted | 1.97 s | r-20261224T233846-49963c81 |  |
| 11 | 60 | claude -p, text into a log | SIM-01 | accepted | 1.79 s | r-20261224T233848-bfa0f4ee |  |
| 11 | 61 | in a terminal | SIM-01 | accepted | 2.97 s | r-20261224T233850-ba2672bf |  |
| 11 | 62 | claude -p, JSON into a log | SIM-01 | accepted | 1.82 s | r-20261224T233853-e2e35fc0 |  |
| 11 | 63 | Agent SDK | SIM-01 | accepted | 1.95 s | r-20261224T233855-a7da57f3 |  |
| 11 | 64 | claude -p | SIM-01 | accepted | 1.83 s | r-20261224T233857-a29f7d75 |  |
| 12 | 65 | claude -p, text into a log | SIM-01 | accepted | 1.85 s | r-20261224T233859-3b239f37 |  |
| 12 | 66 | claude -p | SIM-01 | accepted | 1.84 s | r-20261224T233901-89c45b56 |  |
| 12 | 67 | in a terminal | SIM-01 | accepted | 2.96 s | r-20261224T233903-fcd55a40 |  |
| 12 | 68 | Agent SDK | SIM-01 | accepted | 1.98 s | r-20261224T233906-44087339 |  |
| 12 | 69 | claude -p, JSON into a log | SIM-01 | accepted | 1.83 s | r-20261224T233908-442dc9f6 |  |
| 13 | 70 | claude -p | SIM-01 | accepted | 1.79 s | r-20261224T233910-a6efd0ae |  |
| 13 | 71 | claude -p, text into a log | SIM-01 | accepted | 1.8 s | r-20261224T233912-3cdda254 |  |
| 13 | 72 | Agent SDK | SIM-01 | accepted | 1.9 s | r-20261224T233914-1e3ebbff |  |
| 13 | 73 | in a terminal | SIM-01 | accepted | 2.99 s | r-20261224T233916-b4ee3f01 |  |
| 13 | 74 | claude -p, JSON into a log | SIM-01 | accepted | 1.86 s | r-20261224T233919-0f00f91c |  |
| 14 | 75 | claude -p, JSON into a log | SIM-01 | accepted | 1.88 s | r-20261224T233921-4aec7421 |  |
| 14 | 76 | claude -p | SIM-01 | accepted | 1.79 s | r-20261224T233923-69f4cdfb |  |
| 14 | 77 | Agent SDK | SIM-01 | accepted | 1.91 s | r-20261224T233925-57beb07a |  |
| 14 | 78 | claude -p, text into a log | SIM-01 | accepted | 1.81 s | r-20261224T233927-8a299c3e |  |
| 14 | 79 | in a terminal | SIM-01 | accepted | 2.97 s | r-20261224T233929-720b2249 |  |

