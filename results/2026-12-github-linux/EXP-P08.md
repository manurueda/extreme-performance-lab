## EXP-P08: The two ages of the protocol of MCP, with one call and with eight at once

Expected: A call that does nothing says what the protocol and the server cost. That should be a millisecond or so, in both ages, and far less than a round of the model.

### the new one, one call: reject

- yes: 20 blocks have runs that count
- not sure: accepted: 20 of 20 against 20 of 20 of the baseline. The difference is 0.0% (from -22.3% to 22.3%, at 98.3%), and it may be 5.0% worse. To show that takes about 109 runs of each arm, if both are equally good
- NO: \`call\_ms\` is 0.64x (from 0.62x to 0.64x, at 98.3%) as good, which improves it by -56.7% (from -61.3% to -55.2%, at 98.3%). More than 5.0% was asked

### the old one, eight at once: reject

- yes: 20 blocks have runs that count
- not sure: accepted: 20 of 20 against 20 of 20 of the baseline. The difference is 0.0% (from -22.3% to 22.3%, at 98.3%), and it may be 5.0% worse. To show that takes about 109 runs of each arm, if both are equally good
- NO: \`call\_ms\` is 0.30x (from 0.30x to 0.31x, at 98.3%) as good, which improves it by -230.0% (from -238.7% to -224.5%, at 98.3%). More than 5.0% was asked

### the new one, eight at once: reject

- yes: 20 blocks have runs that count
- not sure: accepted: 20 of 20 against 20 of 20 of the baseline. The difference is 0.0% (from -22.3% to 22.3%, at 98.3%), and it may be 5.0% worse. To show that takes about 109 runs of each arm, if both are equally good
- NO: \`call\_ms\` is 0.15x (from 0.14x to 0.15x, at 98.3%) as good, which improves it by -580.4% (from -608.0% to -573.5%, at 98.3%). More than 5.0% was asked

- there are 3 candidates, so each interval is at 98.33% for all of them together to be at 95%

### Arms, by call\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| the old one, one call | baseline | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 0.128 ms \[0.126 ms to 0.129 ms\] | 0.131 ms | 20 of 100 runs | 0 |
| the new one, one call | candidate | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 0.201 ms \[0.2 ms to 0.203 ms\] | 0.205 ms | 20 of 100 runs | 0 |
| the old one, eight at once | candidate | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 0.424 ms \[0.417 ms to 0.426 ms\] | 0.439 ms | 20 of 100 runs | 0 |
| the new one, eight at once | candidate | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 0.874 ms \[0.869 ms to 0.89 ms\] | 0.904 ms | 20 of 100 runs | 0 |

### How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| the old one, one call | 0.121 ms | 0.139 ms | 0.004 ms | 0.002 ms | unknown | unknown | unknown | \~12/h | 20 accepted |
| the new one, one call | 0.193 ms | 0.205 ms | 0.004 ms | 0.002 ms | unknown | unknown | unknown | \~12/h | 20 accepted |
| the old one, eight at once | 0.41 ms | 0.447 ms | 0.01 ms | 0.007 ms | unknown | unknown | unknown | \~12/h | 20 accepted |
| the new one, eight at once | 0.838 ms | 0.913 ms | 0.024 ms | 0.014 ms | unknown | unknown | unknown | \~12/h | 20 accepted |

### the new one, one call against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 20 of 20 | 20 of 20 | 0.128 ms | 0.201 ms | 0.64x \[0.62x to 0.64x\] |  |
| all, geometric mean | 20 of 20 | 20 of 20 |  |  | 0.64x \[0.62x to 0.64x\] |  |

### the old one, eight at once against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 20 of 20 | 20 of 20 | 0.128 ms | 0.424 ms | 0.30x \[0.30x to 0.31x\] |  |
| all, geometric mean | 20 of 20 | 20 of 20 |  |  | 0.30x \[0.30x to 0.31x\] |  |

### the new one, eight at once against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 20 of 20 | 20 of 20 | 0.128 ms | 0.874 ms | 0.15x \[0.14x to 0.15x\] |  |
| all, geometric mean | 20 of 20 | 20 of 20 |  |  | 0.15x \[0.14x to 0.15x\] |  |

### Other metrics: medians of accepted runs

| metric | the old one, one call | the new one, one call | the old one, eight at once | the new one, eight at once |
|---|---:|---:|---:|---:|
| answer\_bytes | 50 B | 1.21 KiB | 50 B | 1.21 KiB |
| calls\_per\_s | 6,894/s | 4,076/s | 15,655/s | 6,606/s |

### Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 0 | the new one, eight at once | the command | accepted | 0.874 ms | r-20261224T205457-fc6ef255 |  |
| 0 | 1 | the new one, one call | the command | accepted | 0.203 ms | r-20261224T205457-502d97f1 |  |
| 0 | 2 | the old one, eight at once | the command | accepted | 0.426 ms | r-20261224T205458-e5d61ce9 |  |
| 0 | 3 | the old one, one call | the command | accepted | 0.129 ms | r-20261224T205458-edc1adc6 |  |
| 1 | 4 | the old one, eight at once | the command | accepted | 0.425 ms | r-20261224T205459-30335dde |  |
| 1 | 5 | the old one, one call | the command | accepted | 0.129 ms | r-20261224T205500-56eb973e |  |
| 1 | 6 | the new one, eight at once | the command | accepted | 0.872 ms | r-20261224T205500-e80ea36d |  |
| 1 | 7 | the new one, one call | the command | accepted | 0.204 ms | r-20261224T205501-dc3eac9c |  |
| 2 | 8 | the new one, eight at once | the command | accepted | 0.864 ms | r-20261224T205501-a2fd3b6a |  |
| 2 | 9 | the new one, one call | the command | accepted | 0.205 ms | r-20261224T205501-88e30805 |  |
| 2 | 10 | the old one, eight at once | the command | accepted | 0.447 ms | r-20261224T205501-dcdee238 |  |
| 2 | 11 | the old one, one call | the command | accepted | 0.13 ms | r-20261224T205502-ff9d1644 |  |
| 3 | 12 | the new one, eight at once | the command | accepted | 0.868 ms | r-20261224T205503-301b9f24 |  |
| 3 | 13 | the new one, one call | the command | accepted | 0.199 ms | r-20261224T205503-e4852483 |  |
| 3 | 14 | the old one, eight at once | the command | accepted | 0.439 ms | r-20261224T205503-99e84247 |  |
| 3 | 15 | the old one, one call | the command | accepted | 0.128 ms | r-20261224T205504-b02e09b5 |  |
| 4 | 16 | the old one, one call | the command | accepted | 0.127 ms | r-20261224T205505-62491404 |  |
| 4 | 17 | the old one, eight at once | the command | accepted | 0.415 ms | r-20261224T205505-6a271176 |  |
| 4 | 18 | the new one, eight at once | the command | accepted | 0.894 ms | r-20261224T205506-755edffa |  |
| 4 | 19 | the new one, one call | the command | accepted | 0.203 ms | r-20261224T205506-ac96bb86 |  |
| 5 | 20 | the new one, one call | the command | accepted | 0.193 ms | r-20261224T205506-849d0872 |  |
| 5 | 21 | the new one, eight at once | the command | accepted | 0.881 ms | r-20261224T205507-b6f2e4f0 |  |
| 5 | 22 | the old one, eight at once | the command | accepted | 0.41 ms | r-20261224T205507-1851215e |  |
| 5 | 23 | the old one, one call | the command | accepted | 0.123 ms | r-20261224T205508-7f2ce026 |  |
| 6 | 24 | the old one, eight at once | the command | accepted | 0.423 ms | r-20261224T205508-f084774b |  |
| 6 | 25 | the new one, eight at once | the command | accepted | 0.838 ms | r-20261224T205509-c0e251ed |  |
| 6 | 26 | the old one, one call | the command | accepted | 0.128 ms | r-20261224T205509-5819f1bd |  |
| 6 | 27 | the new one, one call | the command | accepted | 0.204 ms | r-20261224T205510-101cbfb2 |  |
| 7 | 28 | the new one, one call | the command | accepted | 0.201 ms | r-20261224T205510-7c92fc10 |  |
| 7 | 29 | the old one, eight at once | the command | accepted | 0.417 ms | r-20261224T205511-d0aeb0a3 |  |
| 7 | 30 | the new one, eight at once | the command | accepted | 0.891 ms | r-20261224T205511-24025f3f |  |
| 7 | 31 | the old one, one call | the command | accepted | 0.121 ms | r-20261224T205512-0f9154c6 |  |
| 8 | 32 | the old one, eight at once | the command | accepted | 0.424 ms | r-20261224T205512-827d5c55 |  |
| 8 | 33 | the new one, eight at once | the command | accepted | 0.86 ms | r-20261224T205513-56d9bb08 |  |
| 8 | 34 | the new one, one call | the command | accepted | 0.201 ms | r-20261224T205513-63581619 |  |
| 8 | 35 | the old one, one call | the command | accepted | 0.129 ms | r-20261224T205513-bd35ba48 |  |
| 9 | 36 | the new one, eight at once | the command | accepted | 0.869 ms | r-20261224T205514-91ba39c8 |  |
| 9 | 37 | the old one, one call | the command | accepted | 0.129 ms | r-20261224T205514-39701069 |  |
| 9 | 38 | the old one, eight at once | the command | accepted | 0.416 ms | r-20261224T205515-ddd45175 |  |
| 9 | 39 | the new one, one call | the command | accepted | 0.204 ms | r-20261224T205516-e76fca30 |  |
| 10 | 40 | the old one, eight at once | the command | accepted | 0.425 ms | r-20261224T205516-d7ae7d23 |  |
| 10 | 41 | the old one, one call | the command | accepted | 0.123 ms | r-20261224T205517-47719377 |  |
| 10 | 42 | the new one, one call | the command | accepted | 0.201 ms | r-20261224T205517-bceede3b |  |
| 10 | 43 | the new one, eight at once | the command | accepted | 0.87 ms | r-20261224T205518-9a734e27 |  |
| 11 | 44 | the old one, eight at once | the command | accepted | 0.419 ms | r-20261224T205518-27111297 |  |
| 11 | 45 | the new one, one call | the command | accepted | 0.204 ms | r-20261224T205519-2d16201f |  |
| 11 | 46 | the new one, eight at once | the command | accepted | 0.873 ms | r-20261224T205519-8aedb49a |  |
| 11 | 47 | the old one, one call | the command | accepted | 0.128 ms | r-20261224T205519-f90e332f |  |
| 12 | 48 | the old one, one call | the command | accepted | 0.13 ms | r-20261224T205520-d6cf2770 |  |
| 12 | 49 | the new one, eight at once | the command | accepted | 0.852 ms | r-20261224T205521-a1d3ef94 |  |
| 12 | 50 | the new one, one call | the command | accepted | 0.2 ms | r-20261224T205521-f9425911 |  |
| 12 | 51 | the old one, eight at once | the command | accepted | 0.434 ms | r-20261224T205521-b62fcb49 |  |
| 13 | 52 | the old one, one call | the command | accepted | 0.123 ms | r-20261224T205522-70690af4 |  |
| 13 | 53 | the new one, one call | the command | accepted | 0.199 ms | r-20261224T205523-be3e338f |  |
| 13 | 54 | the new one, eight at once | the command | accepted | 0.887 ms | r-20261224T205523-912aab3f |  |
| 13 | 55 | the old one, eight at once | the command | accepted | 0.431 ms | r-20261224T205523-d86ab09b |  |
| 14 | 56 | the old one, eight at once | the command | accepted | 0.415 ms | r-20261224T205524-08a0261f |  |
| 14 | 57 | the old one, one call | the command | accepted | 0.121 ms | r-20261224T205525-f1cf692e |  |
| 14 | 58 | the new one, one call | the command | accepted | 0.202 ms | r-20261224T205525-223a805c |  |
| 14 | 59 | the new one, eight at once | the command | accepted | 0.913 ms | r-20261224T205526-9f9a7c70 |  |
| 15 | 60 | the old one, one call | the command | accepted | 0.139 ms | r-20261224T205526-42bc2e11 |  |
| 15 | 61 | the new one, one call | the command | accepted | 0.201 ms | r-20261224T205527-81ba0584 |  |
| 15 | 62 | the new one, eight at once | the command | accepted | 0.899 ms | r-20261224T205527-6d980ae0 |  |
| 15 | 63 | the old one, eight at once | the command | accepted | 0.425 ms | r-20261224T205527-33805da2 |  |
| 16 | 64 | the new one, eight at once | the command | accepted | 0.842 ms | r-20261224T205528-dc80ba81 |  |
| 16 | 65 | the old one, one call | the command | accepted | 0.126 ms | r-20261224T205528-ca295be6 |  |
| 16 | 66 | the old one, eight at once | the command | accepted | 0.412 ms | r-20261224T205529-a547cdf5 |  |
| 16 | 67 | the new one, one call | the command | accepted | 0.2 ms | r-20261224T205530-80394fea |  |
| 17 | 68 | the old one, one call | the command | accepted | 0.13 ms | r-20261224T205530-1cf3da4d |  |
| 17 | 69 | the old one, eight at once | the command | accepted | 0.418 ms | r-20261224T205530-4a7216b0 |  |
| 17 | 70 | the new one, eight at once | the command | accepted | 0.888 ms | r-20261224T205531-4350b516 |  |
| 17 | 71 | the new one, one call | the command | accepted | 0.193 ms | r-20261224T205531-66f71710 |  |
| 18 | 72 | the old one, eight at once | the command | accepted | 0.421 ms | r-20261224T205532-1b2f1c60 |  |
| 18 | 73 | the new one, one call | the command | accepted | 0.2 ms | r-20261224T205532-a4592e58 |  |
| 18 | 74 | the new one, eight at once | the command | accepted | 0.892 ms | r-20261224T205533-46b9fd32 |  |
| 18 | 75 | the old one, one call | the command | accepted | 0.129 ms | r-20261224T205533-4aa7aab7 |  |
| 19 | 76 | the old one, one call | the command | accepted | 0.128 ms | r-20261224T205534-8c24259e |  |
| 19 | 77 | the new one, eight at once | the command | accepted | 0.903 ms | r-20261224T205534-0eecb53d |  |
| 19 | 78 | the old one, eight at once | the command | accepted | 0.436 ms | r-20261224T205535-2e2ed64a |  |
| 19 | 79 | the new one, one call | the command | accepted | 0.205 ms | r-20261224T205535-7d278804 |  |

