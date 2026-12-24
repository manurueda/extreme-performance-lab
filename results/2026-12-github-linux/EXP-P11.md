## \[SIMULATED\] EXP-P11: What measuring costs, with a provider that answers at once

> [!WARNING]
> SIMULATED: our own provider answered in the place of the model. This says nothing about the quality of the work or the speed of the model.

Expected: Measuring takes time too. Here nearly all the time is of Claude Code itself, so a cost that nobody would notice in a task should be seen.

### \[SIMULATED\] cc-profiler: reject

- yes: 30 blocks have runs that count
- not sure: accepted: 30 of 30 against 30 of 30 of the baseline. The difference is 0.0% (from -14.3% to 14.3%, at 97.5%), and it may be 5.0% worse. To show that takes about 96 runs of each arm, if both are equally good
- NO: \`wall\_ms\` is 0.97x (from 0.92x to 1.00x, at 97.5%) as good, which improves it by -2.6% (from -8.3% to 0.3%, at 97.5%). More than 5.0% was asked
- yes: an accepted task costs 1.00x (from 1.00x to 1.00x, at 97.5%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

### \[SIMULATED\] cc-profiler with hooks: reject

- yes: 30 blocks have runs that count
- not sure: accepted: 30 of 30 against 30 of 30 of the baseline. The difference is 0.0% (from -14.3% to 14.3%, at 97.5%), and it may be 5.0% worse. To show that takes about 96 runs of each arm, if both are equally good
- NO: \`wall\_ms\` is 0.93x (from 0.90x to 0.94x, at 97.5%) as good, which improves it by -7.9% (from -10.9% to -6.1%, at 97.5%). More than 5.0% was asked
- yes: an accepted task costs 1.00x (from 1.00x to 1.00x, at 97.5%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

- there are 2 candidates, so each interval is at 97.50% for all of them together to be at 95%

### \[SIMULATED\] Arms, by wall\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| alone | baseline | 30 of 30 | 100% \[88.6% to 100%\] | 30 | 1.09 s \[1.06 s to 1.1 s\] | 1.15 s | 30 of 100 runs | 0 |
| cc-profiler | candidate | 30 of 30 | 100% \[88.6% to 100%\] | 30 | 1.11 s \[1.09 s to 1.17 s\] | 1.22 s | 30 of 100 runs | 0 |
| cc-profiler with hooks | candidate | 30 of 30 | 100% \[88.6% to 100%\] | 30 | 1.17 s \[1.16 s to 1.18 s\] | 1.24 s | 30 of 100 runs | 0 |

### \[SIMULATED\] How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| alone | 1.01 s | 1.16 s | 56.5 ms | 32.6 ms | unknown | \$0.0185 | unknown | \~3,326/h | 30 accepted |
| cc-profiler | 1.04 s | 1.28 s | 97.8 ms | 52.1 ms | unknown | \$0.0185 | unknown | \~3,182/h | 30 accepted |
| cc-profiler with hooks | 1.12 s | 1.28 s | 41.2 ms | 21.6 ms | unknown | \$0.0185 | unknown | \~3,058/h | 30 accepted |

### \[SIMULATED\] cc-profiler against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 30 of 30 | 30 of 30 | 1.09 s | 1.11 s | 0.97x \[0.92x to 1.00x\] |  |
| all, geometric mean | 30 of 30 | 30 of 30 |  |  | 0.97x \[0.92x to 1.00x\] |  |

### \[SIMULATED\] cc-profiler with hooks against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 30 of 30 | 30 of 30 | 1.09 s | 1.17 s | 0.93x \[0.90x to 0.94x\] |  |
| all, geometric mean | 30 of 30 | 30 of 30 |  |  | 0.93x \[0.90x to 0.94x\] |  |

### \[SIMULATED\] Other metrics: medians of accepted runs

| metric | alone | cc-profiler | cc-profiler with hooks |
|---|---:|---:|---:|
| cost\_usd | \$0.0185 | \$0.0185 | \$0.0185 |
| max\_rss\_bytes | 152 MiB | 154 MiB | 158 MiB |
| system\_ms | 318 ms | 388 ms | 460 ms |
| user\_ms | 645 ms | 694 ms | 786 ms |

### \[SIMULATED\] Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 6 | cc-profiler with hooks | the command | accepted | 1.12 s | r-20261224T195404-e7166d23 |  |
| 0 | 7 | cc-profiler | the command | accepted | 1.04 s | r-20261224T195405-aeb573eb |  |
| 0 | 8 | alone | the command | accepted | 1.02 s | r-20261224T195406-823aaef2 |  |
| 1 | 9 | cc-profiler | the command | accepted | 1.06 s | r-20261224T195407-07579fe5 |  |
| 1 | 10 | cc-profiler with hooks | the command | accepted | 1.13 s | r-20261224T195408-43c00b4e |  |
| 1 | 11 | alone | the command | accepted | 1.09 s | r-20261224T195409-09ac7143 |  |
| 2 | 12 | cc-profiler with hooks | the command | accepted | 1.17 s | r-20261224T195410-39d65e34 |  |
| 2 | 13 | cc-profiler | the command | accepted | 1.11 s | r-20261224T195411-38daac3e |  |
| 2 | 14 | alone | the command | accepted | 1.14 s | r-20261224T195412-40984799 |  |
| 3 | 15 | cc-profiler with hooks | the command | accepted | 1.14 s | r-20261224T195414-f04956d3 |  |
| 3 | 16 | cc-profiler | the command | accepted | 1.11 s | r-20261224T195415-68ad756c |  |
| 3 | 17 | alone | the command | accepted | 1.01 s | r-20261224T195416-d8448ed1 |  |
| 4 | 18 | cc-profiler with hooks | the command | accepted | 1.16 s | r-20261224T195417-2ce12c28 |  |
| 4 | 19 | cc-profiler | the command | accepted | 1.11 s | r-20261224T195418-c53b82bd |  |
| 4 | 20 | alone | the command | accepted | 1.1 s | r-20261224T195419-ce82ee0f |  |
| 5 | 21 | cc-profiler with hooks | the command | accepted | 1.13 s | r-20261224T195420-3eaaf782 |  |
| 5 | 22 | cc-profiler | the command | accepted | 1.17 s | r-20261224T195422-692e052a |  |
| 5 | 23 | alone | the command | accepted | 1.11 s | r-20261224T195423-c6aa89cf |  |
| 6 | 24 | cc-profiler | the command | accepted | 1.22 s | r-20261224T195424-217076f0 |  |
| 6 | 25 | cc-profiler with hooks | the command | accepted | 1.18 s | r-20261224T195425-75369aa2 |  |
| 6 | 26 | alone | the command | accepted | 1.08 s | r-20261224T195426-4437e18a |  |
| 7 | 27 | cc-profiler | the command | accepted | 1.2 s | r-20261224T195428-1a891331 |  |
| 7 | 28 | cc-profiler with hooks | the command | accepted | 1.15 s | r-20261224T195429-b12f04b7 |  |
| 7 | 29 | alone | the command | accepted | 1.09 s | r-20261224T195430-9396f3c3 |  |
| 8 | 30 | cc-profiler | the command | accepted | 1.05 s | r-20261224T195431-3d3bc193 |  |
| 8 | 31 | cc-profiler with hooks | the command | accepted | 1.14 s | r-20261224T195432-8c7eaebc |  |
| 8 | 32 | alone | the command | accepted | 1.02 s | r-20261224T195433-5109790c |  |
| 9 | 33 | cc-profiler with hooks | the command | accepted | 1.12 s | r-20261224T195434-70260cbc |  |
| 9 | 34 | cc-profiler | the command | accepted | 1.12 s | r-20261224T195435-db663d5e |  |
| 9 | 35 | alone | the command | accepted | 1.05 s | r-20261224T195437-b4e8c59c |  |
| 10 | 36 | cc-profiler | the command | accepted | 1.07 s | r-20261224T195438-24f5a072 |  |
| 10 | 37 | alone | the command | accepted | 1.02 s | r-20261224T195439-60842fd4 |  |
| 10 | 38 | cc-profiler with hooks | the command | accepted | 1.17 s | r-20261224T195440-ef58684c |  |
| 11 | 39 | cc-profiler | the command | accepted | 1.09 s | r-20261224T195441-cadc87ea |  |
| 11 | 40 | cc-profiler with hooks | the command | accepted | 1.25 s | r-20261224T195442-81e6751b |  |
| 11 | 41 | alone | the command | accepted | 1.04 s | r-20261224T195443-673f4e6e |  |
| 12 | 42 | alone | the command | accepted | 1.1 s | r-20261224T195445-ceb3da9f |  |
| 12 | 43 | cc-profiler with hooks | the command | accepted | 1.18 s | r-20261224T195446-3699a1d6 |  |
| 12 | 44 | cc-profiler | the command | accepted | 1.18 s | r-20261224T195447-cc0796b9 |  |
| 13 | 45 | alone | the command | accepted | 1.08 s | r-20261224T195448-cc775b8c |  |
| 13 | 46 | cc-profiler with hooks | the command | accepted | 1.19 s | r-20261224T195449-3f4f86b4 |  |
| 13 | 47 | cc-profiler | the command | accepted | 1.09 s | r-20261224T195450-1c3feca2 |  |
| 14 | 48 | cc-profiler | the command | accepted | 1.08 s | r-20261224T195452-d0a900b8 |  |
| 14 | 49 | alone | the command | accepted | 1.09 s | r-20261224T195453-1a412ade |  |
| 14 | 50 | cc-profiler with hooks | the command | accepted | 1.14 s | r-20261224T195454-6d670eb5 |  |
| 15 | 51 | alone | the command | accepted | 1.01 s | r-20261224T195455-32e6c167 |  |
| 15 | 52 | cc-profiler with hooks | the command | accepted | 1.22 s | r-20261224T195456-9beaa341 |  |
| 15 | 53 | cc-profiler | the command | accepted | 1.04 s | r-20261224T195457-3d8009ff |  |
| 16 | 54 | alone | the command | accepted | 1.09 s | r-20261224T195458-54c74aaa |  |
| 16 | 55 | cc-profiler with hooks | the command | accepted | 1.15 s | r-20261224T195459-0b04543a |  |
| 16 | 56 | cc-profiler | the command | accepted | 1.2 s | r-20261224T195501-3d88f4b4 |  |
| 17 | 57 | alone | the command | accepted | 1.04 s | r-20261224T195502-9864c86f |  |
| 17 | 58 | cc-profiler with hooks | the command | accepted | 1.17 s | r-20261224T195503-d6806f5e |  |
| 17 | 59 | cc-profiler | the command | accepted | 1.09 s | r-20261224T195504-6617b5af |  |
| 18 | 60 | cc-profiler | the command | accepted | 1.21 s | r-20261224T195505-4338121f |  |
| 18 | 61 | cc-profiler with hooks | the command | accepted | 1.22 s | r-20261224T195506-e824ae19 |  |
| 18 | 62 | alone | the command | accepted | 1.14 s | r-20261224T195508-5401cbff |  |
| 19 | 63 | cc-profiler with hooks | the command | accepted | 1.16 s | r-20261224T195509-0dad2e2b |  |
| 19 | 64 | cc-profiler | the command | accepted | 1.08 s | r-20261224T195510-31858f22 |  |
| 19 | 65 | alone | the command | accepted | 1.13 s | r-20261224T195511-7d05856a |  |
| 20 | 66 | cc-profiler | the command | accepted | 1.2 s | r-20261224T195512-7014f649 |  |
| 20 | 67 | alone | the command | accepted | 1.06 s | r-20261224T195514-d5148675 |  |
| 20 | 68 | cc-profiler with hooks | the command | accepted | 1.18 s | r-20261224T195515-df0ce68d |  |
| 21 | 69 | cc-profiler | the command | accepted | 1.1 s | r-20261224T195516-169b8a11 |  |
| 21 | 70 | cc-profiler with hooks | the command | accepted | 1.17 s | r-20261224T195517-a7a01b00 |  |
| 21 | 71 | alone | the command | accepted | 1.16 s | r-20261224T195519-5b9c9ca0 |  |
| 22 | 72 | alone | the command | accepted | 1.12 s | r-20261224T195520-15d638d9 |  |
| 22 | 73 | cc-profiler | the command | accepted | 1.21 s | r-20261224T195521-90adea3c |  |
| 22 | 74 | cc-profiler with hooks | the command | accepted | 1.17 s | r-20261224T195522-76fa6982 |  |
| 23 | 75 | cc-profiler with hooks | the command | accepted | 1.18 s | r-20261224T195523-c2759cc7 |  |
| 23 | 76 | cc-profiler | the command | accepted | 1.17 s | r-20261224T195524-15c17747 |  |
| 23 | 77 | alone | the command | accepted | 1.09 s | r-20261224T195526-2fbc1e0b |  |
| 24 | 78 | cc-profiler | the command | accepted | 1.17 s | r-20261224T195527-bb27accb |  |
| 24 | 79 | cc-profiler with hooks | the command | accepted | 1.23 s | r-20261224T195528-12d0bf5f |  |
| 24 | 80 | alone | the command | accepted | 1.16 s | r-20261224T195529-d606dd85 |  |
| 25 | 81 | cc-profiler with hooks | the command | accepted | 1.23 s | r-20261224T195530-90809070 |  |
| 25 | 82 | alone | the command | accepted | 1.1 s | r-20261224T195532-5820c970 |  |
| 25 | 83 | cc-profiler | the command | accepted | 1.07 s | r-20261224T195533-8bb4a08a |  |
| 26 | 84 | alone | the command | accepted | 1.13 s | r-20261224T195534-69a1c9a7 |  |
| 26 | 85 | cc-profiler with hooks | the command | accepted | 1.28 s | r-20261224T195535-66c78334 |  |
| 26 | 86 | cc-profiler | the command | accepted | 1.14 s | r-20261224T195536-80e8894e |  |
| 27 | 87 | alone | the command | accepted | 1.06 s | r-20261224T195538-e5257acc |  |
| 27 | 88 | cc-profiler | the command | accepted | 1.28 s | r-20261224T195539-25690114 |  |
| 27 | 89 | cc-profiler with hooks | the command | accepted | 1.19 s | r-20261224T195540-8e366442 |  |
| 28 | 90 | cc-profiler with hooks | the command | accepted | 1.17 s | r-20261224T195541-ba73872f |  |
| 28 | 91 | alone | the command | accepted | 1.07 s | r-20261224T195543-a06e2bc3 |  |
| 28 | 92 | cc-profiler | the command | accepted | 1.18 s | r-20261224T195544-05169554 |  |
| 29 | 93 | alone | the command | accepted | 1.08 s | r-20261224T195545-655280d2 |  |
| 29 | 94 | cc-profiler with hooks | the command | accepted | 1.21 s | r-20261224T195546-9169b1bb |  |
| 29 | 95 | cc-profiler | the command | accepted | 1.09 s | r-20261224T195547-06258102 |  |

