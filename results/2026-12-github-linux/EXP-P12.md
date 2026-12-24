## \[SIMULATED\] EXP-P12: Twenty rounds of a tool, one after another or at once

> [!WARNING]
> SIMULATED: our own provider answered in the place of the model. This says nothing about the quality of the work or the speed of the model.

Expected: Each round is a request, a tool and what Claude Code does in between. With a provider that answers at once, that last part is what is left. In one answer the tools go together and there is only one round.

### \[SIMULATED\] Read, one after another, in the tasks to develop with: not enough to tell

- yes: 15 blocks have runs that count
- not sure: accepted: 15 of 15 against 15 of 15 of the baseline. The difference is 0.0% (from -27.6% to 27.6%, at 98.3%), and it may be 5.0% worse. To show that takes about 109 runs of each arm, if both are equally good
- yes: \`tvc\_ms\` is 1.66x (from 1.54x to 1.70x, at 98.3%) as good, which improves it by 39.8% (from 35.3% to 41.0%, at 98.3%). More than 5.0% was asked
- yes: an accepted task costs 1.01x (from 1.01x to 1.01x, at 98.3%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

### \[SIMULATED\] Bash, all in one answer, in the tasks to develop with: not enough to tell

- yes: 15 blocks have runs that count
- not sure: accepted: 15 of 15 against 15 of 15 of the baseline. The difference is 0.0% (from -27.6% to 27.6%, at 98.3%), and it may be 5.0% worse. To show that takes about 109 runs of each arm, if both are equally good
- yes: \`tvc\_ms\` is 1.55x (from 1.46x to 1.58x, at 98.3%) as good, which improves it by 35.3% (from 31.3% to 36.7%, at 98.3%). More than 5.0% was asked
- yes: an accepted task costs 0.27x (from 0.27x to 0.27x, at 98.3%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

### \[SIMULATED\] no tool, in the tasks to develop with: not enough to tell

- yes: 15 blocks have runs that count
- not sure: accepted: 15 of 15 against 15 of 15 of the baseline. The difference is 0.0% (from -27.6% to 27.6%, at 98.3%), and it may be 5.0% worse. To show that takes about 109 runs of each arm, if both are equally good
- yes: \`tvc\_ms\` is 2.22x (from 2.11x to 2.29x, at 98.3%) as good, which improves it by 54.9% (from 52.6% to 56.3%, at 98.3%). More than 5.0% was asked
- yes: an accepted task costs 0.09x (from 0.09x to 0.09x, at 98.3%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

- there are 3 candidates, so each interval is at 98.33% for all of them together to be at 95%

### \[SIMULATED\] Arms, by tvc\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| Bash, one after another | baseline | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 1.58 s \[1.56 s to 1.59 s\] | 15 of 20 runs | 15 of 100 runs | 0 |
| Read, one after another | candidate | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 949 ms \[932 ms to 993 ms\] | 15 of 20 runs | 15 of 100 runs | 0 |
| Bash, all in one answer | candidate | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 1.02 s \[1.01 s to 1.07 s\] | 15 of 20 runs | 15 of 100 runs | 0 |
| no tool | candidate | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 711 ms \[695 ms to 726 ms\] | 15 of 20 runs | 15 of 100 runs | 0 |

### \[SIMULATED\] How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| Bash, one after another | 1.52 s | 1.62 s | 34.2 ms | 16.6 ms | 1.57 s | \$0.0364 | 112,478 | \~2,286/h | 15 accepted |
| Read, one after another | 927 ms | 1.14 s | 74.2 ms | 22.3 ms | 978 ms | \$0.0368 | 112,498 | \~3,679/h | 15 accepted |
| Bash, all in one answer | 983 ms | 1.16 s | 66.7 ms | 33.3 ms | 1.04 s | \$0.0098 | 15,578 | \~3,458/h | 15 accepted |
| no tool | 671 ms | 782 ms | 39.6 ms | 15.7 ms | 715 ms | \$0.0032 | 10,218 | \~5,036/h | 15 accepted |

### \[SIMULATED\] Read, one after another against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 15 of 15 | 15 of 15 | 1.58 s | 949 ms | 1.66x \[1.54x to 1.70x\] | 1.61x \[1.52x to 1.65x\] |
| all, geometric mean | 15 of 15 | 15 of 15 |  |  | 1.66x \[1.54x to 1.70x\] | 1.61x \[1.52x to 1.65x\] |

### \[SIMULATED\] Bash, all in one answer against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 15 of 15 | 15 of 15 | 1.58 s | 1.02 s | 1.55x \[1.46x to 1.58x\] | 1.51x \[1.45x to 1.55x\] |
| all, geometric mean | 15 of 15 | 15 of 15 |  |  | 1.55x \[1.46x to 1.58x\] | 1.51x \[1.45x to 1.55x\] |

### \[SIMULATED\] no tool against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 15 of 15 | 15 of 15 | 1.58 s | 711 ms | 2.22x \[2.11x to 2.29x\] | 2.20x \[2.12x to 2.26x\] |
| all, geometric mean | 15 of 15 | 15 of 15 |  |  | 2.22x \[2.11x to 2.29x\] | 2.20x \[2.12x to 2.26x\] |

### \[SIMULATED\] Other metrics: medians of accepted runs

| metric | Bash, one after another | Read, one after another | Bash, all in one answer | no tool |
|---|---:|---:|---:|---:|
| agents | 0 | 0 | 0 | 0 |
| agents\_peak | 0 | 0 | 0 | 0 |
| cache\_read\_tokens | 110,000 | 110,000 | 15,000 | 10,000 |
| cache\_share | 98% | 98% | 98% | 98% |
| cache\_write\_tokens | 0 | 0 | 0 | 0 |
| cost\_usd | \$0.0364 | \$0.0368 | \$0.0098 | \$0.0032 |
| cpu\_ratio | 40.5% | 46.1% | 54.7% | 38.6% |
| first\_delivery\_ms | 1.39 s | 757 ms | 764 ms | 437 ms |
| input\_tokens | 2,200 | 2,200 | 300 | 200 |
| max\_rss\_bytes | 178 MiB | 163 MiB | 180 MiB | 179 MiB |
| memory\_used\_bytes | 1.03 GiB | 1.01 GiB | 1.05 GiB | 1.02 GiB |
| output\_tokens | 278 | 298 | 278 | 18 |
| phase\_generation\_ms | 35.7 ms | 39.8 ms | 8.93 ms | 5.99 ms |
| phase\_hooks\_ms | 0 ms | 0 ms | 0 ms | 0 ms |
| phase\_mcp\_ms | 0 ms | 0 ms | 0 ms | 0 ms |
| phase\_runtime\_ms | 412 ms | 409 ms | 394 ms | 404 ms |
| phase\_tools\_ms | 920 ms | 313 ms | 569 ms | 272 ms |
| phase\_waiting\_ms | 169 ms | 159 ms | 24 ms | 17 ms |
| requests | 22 | 22 | 3 | 2 |
| requests\_failed | 0 | 0 | 0 | 0 |
| retries | 0 | 0 | 0 | 0 |
| swap\_used\_bytes | 0 B | 0 B | 0 B | 0 B |
| throttled | 0 | 0 | 0 | 0 |
| tool\_ms\_p50 | 33.1 ms | 3.01 ms | 454 ms | 278 ms |
| tps\_active | 3,005/s | 3,380/s | 4,179/s | 1,236/s |
| tps\_peak\_1s | unknown | unknown | 278/s | unknown |
| tps\_task | 176/s | 314/s | 272/s | 25.3/s |
| ttft\_ms\_p50 | 8 ms | 7 ms | 8 ms | 8.5 ms |
| ttft\_ms\_p95 | 8 ms | 8 ms | unknown | unknown |
| validation\_ms | 4.58 ms | 4.6 ms | 4.6 ms | 4.57 ms |

### \[SIMULATED\] Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 4 | no tool | SIM-01 | accepted | 714 ms | r-20261224T195554-1f54d0f4 |  |
| 0 | 5 | Read, one after another | SIM-01 | accepted | 987 ms | r-20261224T195555-0c9b0b60 |  |
| 0 | 6 | Bash, all in one answer | SIM-01 | accepted | 1 s | r-20261224T195556-491f6ea1 |  |
| 0 | 7 | Bash, one after another | SIM-01 | accepted | 1.58 s | r-20261224T195557-a48ba561 |  |
| 1 | 8 | Bash, all in one answer | SIM-01 | accepted | 1.07 s | r-20261224T195558-c353ac1d |  |
| 1 | 9 | Bash, one after another | SIM-01 | accepted | 1.62 s | r-20261224T195600-21ea9fa6 |  |
| 1 | 10 | no tool | SIM-01 | accepted | 711 ms | r-20261224T195601-51a0a46e |  |
| 1 | 11 | Read, one after another | SIM-01 | accepted | 947 ms | r-20261224T195602-5ea49818 |  |
| 2 | 12 | no tool | SIM-01 | accepted | 747 ms | r-20261224T195603-344b6dad |  |
| 2 | 13 | Read, one after another | SIM-01 | accepted | 980 ms | r-20261224T195604-576a8a31 |  |
| 2 | 14 | Bash, all in one answer | SIM-01 | accepted | 1.02 s | r-20261224T195605-016958e8 |  |
| 2 | 15 | Bash, one after another | SIM-01 | accepted | 1.56 s | r-20261224T195606-a5961a6a |  |
| 3 | 16 | no tool | SIM-01 | accepted | 701 ms | r-20261224T195608-43436e95 |  |
| 3 | 17 | Read, one after another | SIM-01 | accepted | 949 ms | r-20261224T195609-e8af7ed4 |  |
| 3 | 18 | Bash, all in one answer | SIM-01 | accepted | 1.04 s | r-20261224T195610-b6a39567 |  |
| 3 | 19 | Bash, one after another | SIM-01 | accepted | 1.62 s | r-20261224T195611-090c3f3b |  |
| 4 | 20 | Bash, one after another | SIM-01 | accepted | 1.59 s | r-20261224T195613-496780b0 |  |
| 4 | 21 | Bash, all in one answer | SIM-01 | accepted | 1.01 s | r-20261224T195614-1b62531c |  |
| 4 | 22 | no tool | SIM-01 | accepted | 698 ms | r-20261224T195615-478a2771 |  |
| 4 | 23 | Read, one after another | SIM-01 | accepted | 1.02 s | r-20261224T195616-58bc6f9b |  |
| 5 | 24 | Read, one after another | SIM-01 | accepted | 932 ms | r-20261224T195617-3af7eb4d |  |
| 5 | 25 | no tool | SIM-01 | accepted | 680 ms | r-20261224T195618-9322b02e |  |
| 5 | 26 | Bash, all in one answer | SIM-01 | accepted | 1.11 s | r-20261224T195619-1cfc86de |  |
| 5 | 27 | Bash, one after another | SIM-01 | accepted | 1.59 s | r-20261224T195620-8f2a4ef5 |  |
| 6 | 28 | Bash, all in one answer | SIM-01 | accepted | 1.16 s | r-20261224T195622-30432c19 |  |
| 6 | 29 | no tool | SIM-01 | accepted | 679 ms | r-20261224T195623-df4464c5 |  |
| 6 | 30 | Bash, one after another | SIM-01 | accepted | 1.54 s | r-20261224T195624-af4a9fe6 |  |
| 6 | 31 | Read, one after another | SIM-01 | accepted | 930 ms | r-20261224T195625-9076c913 |  |
| 7 | 32 | Read, one after another | SIM-01 | accepted | 934 ms | r-20261224T195626-6b98bf96 |  |
| 7 | 33 | Bash, all in one answer | SIM-01 | accepted | 1.01 s | r-20261224T195627-90c8293f |  |
| 7 | 34 | no tool | SIM-01 | accepted | 755 ms | r-20261224T195628-c482c884 |  |
| 7 | 35 | Bash, one after another | SIM-01 | accepted | 1.58 s | r-20261224T195629-bc04f22c |  |
| 8 | 36 | Bash, all in one answer | SIM-01 | accepted | 987 ms | r-20261224T195631-8c2bf017 |  |
| 8 | 37 | no tool | SIM-01 | accepted | 671 ms | r-20261224T195632-8d69ebbf |  |
| 8 | 38 | Read, one after another | SIM-01 | accepted | 1.03 s | r-20261224T195633-e5d89061 |  |
| 8 | 39 | Bash, one after another | SIM-01 | accepted | 1.6 s | r-20261224T195634-e7a993c5 |  |
| 9 | 40 | no tool | SIM-01 | accepted | 726 ms | r-20261224T195636-ec8dd9b9 |  |
| 9 | 41 | Bash, one after another | SIM-01 | accepted | 1.58 s | r-20261224T195637-0d0e6e3e |  |
| 9 | 42 | Bash, all in one answer | SIM-01 | accepted | 1.1 s | r-20261224T195638-516b5f39 |  |
| 9 | 43 | Read, one after another | SIM-01 | accepted | 993 ms | r-20261224T195640-5820703d |  |
| 10 | 44 | Bash, all in one answer | SIM-01 | accepted | 995 ms | r-20261224T195641-ab9fb96e |  |
| 10 | 45 | Bash, one after another | SIM-01 | accepted | 1.57 s | r-20261224T195642-a8af43b0 |  |
| 10 | 46 | Read, one after another | SIM-01 | accepted | 929 ms | r-20261224T195644-ba84489f |  |
| 10 | 47 | no tool | SIM-01 | accepted | 707 ms | r-20261224T195645-c5c75ea3 |  |
| 11 | 48 | Bash, all in one answer | SIM-01 | accepted | 983 ms | r-20261224T195646-83d940cf |  |
| 11 | 49 | Read, one after another | SIM-01 | accepted | 927 ms | r-20261224T195647-6a576e18 |  |
| 11 | 50 | no tool | SIM-01 | accepted | 782 ms | r-20261224T195648-12583430 |  |
| 11 | 51 | Bash, one after another | SIM-01 | accepted | 1.52 s | r-20261224T195649-01f3fb51 |  |
| 12 | 52 | Bash, one after another | SIM-01 | accepted | 1.54 s | r-20261224T195650-17e8bd3e |  |
| 12 | 53 | no tool | SIM-01 | accepted | 695 ms | r-20261224T195652-bcec22d2 |  |
| 12 | 54 | Read, one after another | SIM-01 | accepted | 1.14 s | r-20261224T195653-68c473f6 |  |
| 12 | 55 | Bash, all in one answer | SIM-01 | accepted | 1.01 s | r-20261224T195654-1cb41738 |  |
| 13 | 56 | Bash, one after another | SIM-01 | accepted | 1.56 s | r-20261224T195655-dacfd3ac |  |
| 13 | 57 | Read, one after another | SIM-01 | accepted | 934 ms | r-20261224T195657-95dd5a07 |  |
| 13 | 58 | no tool | SIM-01 | accepted | 713 ms | r-20261224T195658-9df4c110 |  |
| 13 | 59 | Bash, all in one answer | SIM-01 | accepted | 1.07 s | r-20261224T195659-d3190e46 |  |
| 14 | 60 | Bash, all in one answer | SIM-01 | accepted | 1.06 s | r-20261224T195700-9a3168c4 |  |
| 14 | 61 | Bash, one after another | SIM-01 | accepted | 1.58 s | r-20261224T195701-9eb4755a |  |
| 14 | 62 | Read, one after another | SIM-01 | accepted | 1.05 s | r-20261224T195703-f6fb48b5 |  |
| 14 | 63 | no tool | SIM-01 | accepted | 746 ms | r-20261224T195704-e1440cce |  |

