## EXP-P07: A server of MCP that starts for each session, or one that is there

Expected: Starting Node and its modules is most of what a session waits for. Through the proxy the server is there already, and what is left is the start of the shim.

### through the proxy: not enough to tell

- yes: 20 blocks have runs that count
- not sure: accepted: 20 of 20 against 20 of 20 of the baseline. The difference is 0.0% (from -16.1% to 16.1%, at 95.0%), and it may be 5.0% worse. To show that takes about 73 runs of each arm, if both are equally good
- yes: \`start\_ms\` is 46.34x (from 43.57x to 47.12x, at 95.0%) as good, which improves it by 97.8% (from 97.7% to 97.9%, at 95.0%). More than 5.0% was asked

### Arms, by start\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| it starts each time | baseline | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 175 ms \[174 ms to 176 ms\] | 179 ms | 20 of 100 runs | 0 |
| through the proxy | candidate | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 3.77 ms \[3.72 ms to 4.01 ms\] | 4.34 ms | 20 of 100 runs | 0 |

### How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| it starts each time | 173 ms | 179 ms | 1.98 ms | 0.917 ms | unknown | unknown | unknown | \~12/h | 20 accepted |
| through the proxy | 3.55 ms | 4.8 ms | 0.335 ms | 0.162 ms | unknown | unknown | unknown | \~12/h | 20 accepted |

### through the proxy against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 20 of 20 | 20 of 20 | 175 ms | 3.77 ms | 46.34x \[43.57x to 47.12x\] |  |
| all, geometric mean | 20 of 20 | 20 of 20 |  |  | 46.34x \[43.57x to 47.12x\] |  |

### Other metrics: medians of accepted runs

| metric | it starts each time | through the proxy |
|---|---:|---:|
| list\_ms | 5.85 ms | 1.57 ms |
| ready\_ms | 169 ms | 2.18 ms |

### Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 0 | through the proxy | the command | accepted | 4.8 ms | r-20261224T205409-a683e38e |  |
| 0 | 1 | it starts each time | the command | accepted | 174 ms | r-20261224T205411-4173a90a |  |
| 1 | 2 | through the proxy | the command | accepted | 4.23 ms | r-20261224T205412-108cbfd9 |  |
| 1 | 3 | it starts each time | the command | accepted | 175 ms | r-20261224T205413-2fe7d154 |  |
| 2 | 4 | through the proxy | the command | accepted | 4.03 ms | r-20261224T205414-c340a15a |  |
| 2 | 5 | it starts each time | the command | accepted | 176 ms | r-20261224T205415-daca413d |  |
| 3 | 6 | through the proxy | the command | accepted | 4.31 ms | r-20261224T205417-bec79e93 |  |
| 3 | 7 | it starts each time | the command | accepted | 175 ms | r-20261224T205418-e0e6be9b |  |
| 4 | 8 | through the proxy | the command | accepted | 4.1 ms | r-20261224T205419-c8ff85e2 |  |
| 4 | 9 | it starts each time | the command | accepted | 174 ms | r-20261224T205420-4c4545c6 |  |
| 5 | 10 | through the proxy | the command | accepted | 4 ms | r-20261224T205421-db5b7cd8 |  |
| 5 | 11 | it starts each time | the command | accepted | 174 ms | r-20261224T205423-635d2248 |  |
| 6 | 12 | through the proxy | the command | accepted | 3.74 ms | r-20261224T205424-dd6f321d |  |
| 6 | 13 | it starts each time | the command | accepted | 176 ms | r-20261224T205425-734aea33 |  |
| 7 | 14 | through the proxy | the command | accepted | 3.74 ms | r-20261224T205426-40347f76 |  |
| 7 | 15 | it starts each time | the command | accepted | 177 ms | r-20261224T205427-fff4aaa0 |  |
| 8 | 16 | through the proxy | the command | accepted | 3.7 ms | r-20261224T205428-ced74c0e |  |
| 8 | 17 | it starts each time | the command | accepted | 174 ms | r-20261224T205430-00ac8c4d |  |
| 9 | 18 | through the proxy | the command | accepted | 3.73 ms | r-20261224T205431-f92485c6 |  |
| 9 | 19 | it starts each time | the command | accepted | 179 ms | r-20261224T205432-cdaa6f9b |  |
| 10 | 20 | it starts each time | the command | accepted | 179 ms | r-20261224T205433-bf3af4de |  |
| 10 | 21 | through the proxy | the command | accepted | 3.71 ms | r-20261224T205434-655ae0af |  |
| 11 | 22 | through the proxy | the command | accepted | 3.92 ms | r-20261224T205436-14463f8c |  |
| 11 | 23 | it starts each time | the command | accepted | 173 ms | r-20261224T205437-cc56ad0f |  |
| 12 | 24 | it starts each time | the command | accepted | 174 ms | r-20261224T205438-d6e3e0ed |  |
| 12 | 25 | through the proxy | the command | accepted | 3.72 ms | r-20261224T205439-f9577ba6 |  |
| 13 | 26 | it starts each time | the command | accepted | 175 ms | r-20261224T205440-2c41c731 |  |
| 13 | 27 | through the proxy | the command | accepted | 3.55 ms | r-20261224T205441-b5f04abb |  |
| 14 | 28 | it starts each time | the command | accepted | 176 ms | r-20261224T205443-a0dae123 |  |
| 14 | 29 | through the proxy | the command | accepted | 3.63 ms | r-20261224T205444-649f0077 |  |
| 15 | 30 | it starts each time | the command | accepted | 177 ms | r-20261224T205445-bd0bd88b |  |
| 15 | 31 | through the proxy | the command | accepted | 3.81 ms | r-20261224T205446-86c29c74 |  |
| 16 | 32 | through the proxy | the command | accepted | 4.25 ms | r-20261224T205447-04648cd3 |  |
| 16 | 33 | it starts each time | the command | accepted | 176 ms | r-20261224T205449-04745fde |  |
| 17 | 34 | through the proxy | the command | accepted | 3.95 ms | r-20261224T205450-99620f51 |  |
| 17 | 35 | it starts each time | the command | accepted | 174 ms | r-20261224T205451-3cfb830f |  |
| 18 | 36 | through the proxy | the command | accepted | 3.64 ms | r-20261224T205452-b2636cff |  |
| 18 | 37 | it starts each time | the command | accepted | 175 ms | r-20261224T205453-bc7d708a |  |
| 19 | 38 | through the proxy | the command | accepted | 3.59 ms | r-20261224T205455-45e9c0de |  |
| 19 | 39 | it starts each time | the command | accepted | 175 ms | r-20261224T205456-894b25b7 |  |

