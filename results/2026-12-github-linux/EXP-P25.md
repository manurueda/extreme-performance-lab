## \[SIMULATED\] EXP-P25: A task in our terminal, in tmux, in Zellij, or in a real window

> [!WARNING]
> SIMULATED: our own provider answered in the place of the model. This says nothing about the quality of the work or the speed of the model.

Expected: Claude Code writes far less than any of them reads, so all should take the same but for some milliseconds. If one is slower here, where nobody waits for a model, that is the most that it can matter.

### \[SIMULATED\] tmux, in the tasks to develop with: reject

- yes: 15 blocks have runs that count
- not sure: accepted: 15 of 15 against 15 of 15 of the baseline. The difference is 0.0% (from -33.3% to 33.3%, at 99.4%), and it may be 5.0% worse. To show that takes about 143 runs of each arm, if both are equally good
- NO: \`tvc\_ms\` is 0.99x (from 0.97x to 1.02x, at 99.4%) as good, which improves it by -0.9% (from -2.8% to 2.4%, at 99.4%). More than 5.0% was asked
- yes: an accepted task costs 1.00x (from 1.00x to 1.00x, at 99.4%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

### \[SIMULATED\] zellij, in the tasks to develop with: reject

- yes: 15 blocks have runs that count
- not sure: accepted: 15 of 15 against 15 of 15 of the baseline. The difference is 0.0% (from -33.3% to 33.3%, at 99.4%), and it may be 5.0% worse. To show that takes about 143 runs of each arm, if both are equally good
- NO: \`tvc\_ms\` is 0.98x (from 0.92x to 1.02x, at 99.4%) as good, which improves it by -1.8% (from -8.7% to 2.2%, at 99.4%). More than 5.0% was asked
- yes: an accepted task costs 1.00x (from 1.00x to 1.00x, at 99.4%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

- there are 8 candidates, so each interval is at 99.38% for all of them together to be at 95%
- no run that counts of: ghostty, rio, tern, tern-stencil, alacritty, apple-terminal

### \[SIMULATED\] Arms, by tvc\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| ours, that draws nothing | baseline | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 2.11 s \[2.08 s to 2.17 s\] | 15 of 20 runs | 15 of 100 runs | 0 |
| tmux | candidate | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 2.13 s \[2.11 s to 2.15 s\] | 15 of 20 runs | 15 of 100 runs | 0 |
| zellij | candidate | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 2.14 s \[2.12 s to 2.25 s\] | 15 of 20 runs | 15 of 100 runs | 0 |
| ghostty | candidate | 0 of 0 | unknown | 0 | unknown | unknown | unknown | 0 |
| rio | candidate | 0 of 0 | unknown | 0 | unknown | unknown | unknown | 0 |
| tern | candidate | 0 of 0 | unknown | 0 | unknown | unknown | unknown | 0 |
| tern-stencil | candidate | 0 of 0 | unknown | 0 | unknown | unknown | unknown | 0 |
| alacritty | candidate | 0 of 0 | unknown | 0 | unknown | unknown | unknown | 0 |
| apple-terminal | candidate | 0 of 0 | unknown | 0 | unknown | unknown | unknown | 0 |

### \[SIMULATED\] How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| ours, that draws nothing | 2.05 s | 2.22 s | 68.8 ms | 31.4 ms | 2.12 s | \$0.0378 | 117,581 | \~1,698/h | 15 accepted |
| tmux | 2.09 s | 2.41 s | 30.4 ms | 14 ms | 2.14 s | \$0.0378 | 117,581 | \~1,679/h | 15 accepted |
| zellij | 2.08 s | 2.44 s | 151 ms | 37.3 ms | 2.19 s | \$0.0378 | 117,581 | \~1,640/h | 15 accepted |

### \[SIMULATED\] tmux against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 15 of 15 | 15 of 15 | 2.11 s | 2.13 s | 0.99x \[0.97x to 1.02x\] | 0.99x \[0.94x to 1.01x\] |
| all, geometric mean | 15 of 15 | 15 of 15 |  |  | 0.99x \[0.97x to 1.02x\] | 0.99x \[0.94x to 1.01x\] |

### \[SIMULATED\] zellij against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 15 of 15 | 15 of 15 | 2.11 s | 2.14 s | 0.98x \[0.92x to 1.02x\] | 0.97x \[0.93x to 0.99x\] |
| all, geometric mean | 15 of 15 | 15 of 15 |  |  | 0.98x \[0.92x to 1.02x\] | 0.97x \[0.93x to 0.99x\] |

### \[SIMULATED\] How the machine was

| arm | processors, median | memory, median of the most | swap, median of the most | memory pressure, the worst | heat, the worst | temperature, the most |
|---|---:|---:|---:|---|---|---:|
| ours, that draws nothing | 40.2% | 1.14 GiB | 0 B | normal in all 15 | unknown | unknown |
| tmux | 28.6% | 1.16 GiB | 0 B | normal in all 15 | unknown | unknown |
| zellij | 43.2% | 1.18 GiB | 0 B | normal in all 15 | unknown | unknown |

### \[SIMULATED\] Other metrics: medians of accepted runs

| metric | ours, that draws nothing | tmux | zellij |
|---|---:|---:|---:|
| agents | 0 | 0 | 0 |
| agents\_peak | 0 | 0 | 0 |
| cache\_read\_tokens | 115,000 | 115,000 | 115,000 |
| cache\_share | 98% | 98% | 98% |
| cache\_write\_tokens | 0 | 0 | 0 |
| cost\_usd | \$0.0378 | \$0.0378 | \$0.0378 |
| cpu\_ratio | 40.2% | 28.6% | 43.2% |
| first\_delivery\_ms | 1.87 s | 1.89 s | 1.91 s |
| input\_tokens | 2,300 | 2,300 | 2,300 |
| max\_rss\_bytes | 280 MiB | 280 MiB | 281 MiB |
| memory\_pressure\_ratio | 0% | 0% | 0% |
| memory\_pressure\_worst | normal | normal | normal |
| memory\_used\_bytes | 1.14 GiB | 1.16 GiB | 1.18 GiB |
| output\_tokens | 281 | 281 | 281 |
| phase\_generation\_ms | 60.7 ms | 58.3 ms | 58.8 ms |
| phase\_hooks\_ms | 11 ms | 10 ms | 11 ms |
| phase\_mcp\_ms | 0 ms | 0 ms | 0 ms |
| phase\_runtime\_ms | 876 ms | 892 ms | 893 ms |
| phase\_tools\_ms | 931 ms | 938 ms | 944 ms |
| phase\_waiting\_ms | 185 ms | 181 ms | 183 ms |
| requests | 23 | 23 | 23 |
| requests\_failed | 0 | 0 | 0 |
| retries | 0 | 0 | 0 |
| swap\_used\_bytes | 0 B | 0 B | 0 B |
| terminal\_cpu\_ms | unknown | 5.78 ms | 289 ms |
| terminal\_memory\_bytes | unknown | 11.3 MiB | 102 MiB |
| throttled | 0 | 0 | 0 |
| tps\_active | 2,353/s | 2,482/s | 2,474/s |
| tps\_task | 133/s | 132/s | 131/s |
| ttft\_ms\_p50 | 8 ms | 8 ms | 8 ms |
| ttft\_ms\_p95 | 9.9 ms | 9.9 ms | 9 ms |
| validation\_ms | 3.81 ms | 3.97 ms | 3.9 ms |

### \[SIMULATED\] Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 11 | zellij | SIM-01 | accepted | 2.18 s | r-20261225T060203-331fb778 |  |
| 0 | 12 | tmux | SIM-01 | accepted | 2.41 s | r-20261225T060208-251c9d27 |  |
| 0 | 17 | ours, that draws nothing | SIM-01 | accepted | 2.07 s | r-20261225T060213-4ec08374 |  |
| 1 | 19 | tmux | SIM-01 | accepted | 2.11 s | r-20261225T060215-adbd1a06 |  |
| 1 | 23 | ours, that draws nothing | SIM-01 | accepted | 2.07 s | r-20261225T060219-bd63d672 |  |
| 1 | 26 | zellij | SIM-01 | accepted | 2.13 s | r-20261225T060221-21e95ef1 |  |
| 2 | 27 | zellij | SIM-01 | accepted | 2.25 s | r-20261225T060226-5029bca2 |  |
| 2 | 30 | ours, that draws nothing | SIM-01 | accepted | 2.09 s | r-20261225T060231-6ebc743b |  |
| 2 | 35 | tmux | SIM-01 | accepted | 2.13 s | r-20261225T060233-ad4f6e84 |  |
| 3 | 36 | tmux | SIM-01 | accepted | 2.13 s | r-20261225T060237-1ef36258 |  |
| 3 | 38 | zellij | SIM-01 | accepted | 2.28 s | r-20261225T060241-ef0f6923 |  |
| 3 | 44 | ours, that draws nothing | SIM-01 | accepted | 2.21 s | r-20261225T060246-d708ae2f |  |
| 4 | 47 | ours, that draws nothing | SIM-01 | accepted | 2.08 s | r-20261225T060249-361f4722 |  |
| 4 | 50 | tmux | SIM-01 | accepted | 2.09 s | r-20261225T060251-cee3d355 |  |
| 4 | 53 | zellij | SIM-01 | accepted | 2.16 s | r-20261225T060255-2c1cfb36 |  |
| 5 | 59 | zellij | SIM-01 | accepted | 2.13 s | r-20261225T060300-2f33648b |  |
| 5 | 60 | tmux | SIM-01 | accepted | 2.12 s | r-20261225T060305-876e354f |  |
| 5 | 62 | ours, that draws nothing | SIM-01 | accepted | 2.11 s | r-20261225T060309-e5e819e9 |  |
| 6 | 66 | ours, that draws nothing | SIM-01 | accepted | 2.13 s | r-20261225T060311-22f59c12 |  |
| 6 | 70 | tmux | SIM-01 | accepted | 2.14 s | r-20261225T060313-ebbd272c |  |
| 6 | 71 | zellij | SIM-01 | accepted | 2.44 s | r-20261225T060318-b9f8ec94 |  |
| 7 | 76 | zellij | SIM-01 | accepted | 2.14 s | r-20261225T060323-065b9cd8 |  |
| 7 | 79 | ours, that draws nothing | SIM-01 | accepted | 2.11 s | r-20261225T060327-9ac60a35 |  |
| 7 | 80 | tmux | SIM-01 | accepted | 2.16 s | r-20261225T060330-48e1f293 |  |
| 8 | 82 | ours, that draws nothing | SIM-01 | accepted | 2.1 s | r-20261225T060334-714076ae |  |
| 8 | 87 | tmux | SIM-01 | accepted | 2.11 s | r-20261225T060336-fd6c9273 |  |
| 8 | 89 | zellij | SIM-01 | accepted | 2.08 s | r-20261225T060340-27e81ece |  |
| 9 | 94 | ours, that draws nothing | SIM-01 | accepted | 2.09 s | r-20261225T060345-29d5d335 |  |
| 9 | 96 | tmux | SIM-01 | accepted | 2.13 s | r-20261225T060347-e4261ede |  |
| 9 | 98 | zellij | SIM-01 | accepted | 2.37 s | r-20261225T060352-3fd641a3 |  |
| 10 | 100 | zellij | SIM-01 | accepted | 2.11 s | r-20261225T060356-5dff2c42 |  |
| 10 | 104 | ours, that draws nothing | SIM-01 | accepted | 2.05 s | r-20261225T060401-d29df3ad |  |
| 10 | 105 | tmux | SIM-01 | accepted | 2.1 s | r-20261225T060403-08f59971 |  |
| 11 | 109 | zellij | SIM-01 | accepted | 2.11 s | r-20261225T060407-1f67be02 |  |
| 11 | 113 | tmux | SIM-01 | accepted | 2.15 s | r-20261225T060412-1bea009b |  |
| 11 | 116 | ours, that draws nothing | SIM-01 | accepted | 2.17 s | r-20261225T060416-7124e6c4 |  |
| 12 | 118 | ours, that draws nothing | SIM-01 | accepted | 2.22 s | r-20261225T060419-6cd039a0 |  |
| 12 | 119 | zellij | SIM-01 | accepted | 2.3 s | r-20261225T060421-820d83c7 |  |
| 12 | 122 | tmux | SIM-01 | accepted | 2.09 s | r-20261225T060426-d47af3e5 |  |
| 13 | 127 | tmux | SIM-01 | accepted | 2.17 s | r-20261225T060430-4240ffdb |  |
| 13 | 129 | zellij | SIM-01 | accepted | 2.12 s | r-20261225T060434-27d406e8 |  |
| 13 | 130 | ours, that draws nothing | SIM-01 | accepted | 2.17 s | r-20261225T060439-e80500c8 |  |
| 14 | 137 | tmux | SIM-01 | accepted | 2.12 s | r-20261225T060441-f39a74de |  |
| 14 | 138 | ours, that draws nothing | SIM-01 | accepted | 2.13 s | r-20261225T060445-61688e82 |  |
| 14 | 141 | zellij | SIM-01 | accepted | 2.11 s | r-20261225T060448-54fb3c23 |  |

