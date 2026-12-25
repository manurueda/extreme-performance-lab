## \[SIMULATED\] EXP-P19: Builds and agents at once, and what they take from each other

> [!WARNING]
> SIMULATED: our own provider answered in the place of the model. This says nothing about the quality of the work or the speed of the model.

Expected: Compilers and linkers of several builds fill the processors, and every command of an agent waits behind them. With turns and one jobserver there are never more compilers than processors, so both should lose less.

### \[SIMULATED\] with turns and one jobserver: not enough to tell

- yes: 6 blocks have runs that count
- not sure: accepted: 6 of 6 against 6 of 6 of the baseline. The difference is 0.0% (from -39.0% to 39.0%, at 95.0%), and it may be 5.0% worse. To show that takes about 73 runs of each arm, if both are equally good
- not sure: \`wall\_ms\` is 1.07x (from 1.01x to 1.08x, at 95.0%) as good, which improves it by 6.7% (from 1.1% to 7.4%, at 95.0%). More than 5.0% was asked. If it is really that much better, about 105 blocks show it, 4 times of 5. More blocks than were written down are another experiment
- the provider was simulated: this says nothing about the quality of the work

### \[SIMULATED\] Arms, by wall\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| each build on its own | baseline | 6 of 6 | 100% \[61% to 100%\] | 6 | 30.6 s \[28.9 s to 32.3 s\] | 6 of 20 runs | 6 of 100 runs | 0 |
| with turns and one jobserver | candidate | 6 of 6 | 100% \[61% to 100%\] | 6 | 28.5 s \[28.1 s to 30.7 s\] | 6 of 20 runs | 6 of 100 runs | 0 |

### \[SIMULATED\] How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| each build on its own | 28.9 s | 32.9 s | 2.15 s | 1.37 s | unknown | unknown | unknown | \~118/h | 6 accepted |
| with turns and one jobserver | 27.9 s | 30.7 s | 1.69 s | 385 ms | unknown | unknown | unknown | \~124/h | 6 accepted |

### \[SIMULATED\] with turns and one jobserver against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 6 of 6 | 6 of 6 | 30.6 s | 28.5 s | 1.07x \[1.01x to 1.08x\] |  |
| all, geometric mean | 6 of 6 | 6 of 6 |  |  | 1.07x \[1.01x to 1.08x\] |  |

### \[SIMULATED\] How the machine was

| arm | processors, median | memory, median of the most | swap, median of the most | memory pressure, the worst | heat, the worst | temperature, the most |
|---|---:|---:|---:|---|---|---:|
| each build on its own | 95.8% | 2.56 GiB | 0 B | normal in all 6 | unknown | unknown |
| with turns and one jobserver | 92.7% | 2.04 GiB | 0 B | normal in all 6 | unknown | unknown |

### \[SIMULATED\] Other metrics: medians of accepted runs

| metric | each build on its own | with turns and one jobserver |
|---|---:|---:|
| agent\_lost\_ratio | 149% | 82% |
| agent\_wall\_ms | 7.12 s | 5.11 s |
| agents\_compilers\_ms | 21.7 s | 15.2 s |
| build\_lost\_ratio | 47.9% | 48.9% |
| build\_wall\_ms | 30.4 s | 27.2 s |
| cpu\_all\_ms | 1m 55s | 1m 43s |
| cpu\_ratio | 95.8% | 92.7% |
| linker\_busy\_ms | 2.42 s | 1.57 s |
| linker\_ms | 78 ms | 50.6 ms |
| memory\_pressure\_worst | normal | normal |
| memory\_used\_bytes | 2.56 GiB | 2.04 GiB |
| queue\_ms | 0 ms | 0.069 ms |
| rustc\_busy\_ms | 30.1 s | 28 s |
| rustc\_linker\_ms | 2.35 s | 1.49 s |
| rustc\_ms | 464 ms | 243 ms |
| rustc\_peak | 8 | 4 |
| swap\_used\_bytes | 0 B | 0 B |

### \[SIMULATED\] Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 0 | with turns and one jobserver | the command | accepted | 28.5 s | r-20261224T233633-3320efd6 |  |
| 0 | 1 | each build on its own | the command | accepted | 30.8 s | r-20261224T233925-8b29f0bd |  |
| 1 | 2 | with turns and one jobserver | the command | accepted | 30.7 s | r-20261224T234226-2f3220e0 |  |
| 1 | 3 | each build on its own | the command | accepted | 32.9 s | r-20261224T234529-c1b6f913 |  |
| 2 | 4 | with turns and one jobserver | the command | accepted | 30.6 s | r-20261224T234841-2e9bce12 |  |
| 2 | 5 | each build on its own | the command | accepted | 31.6 s | r-20261224T235144-7d093def |  |
| 3 | 6 | with turns and one jobserver | the command | accepted | 28.6 s | r-20261224T235449-6dcc3515 |  |
| 3 | 7 | each build on its own | the command | accepted | 28.9 s | r-20261224T235744-876205cc |  |
| 4 | 8 | with turns and one jobserver | the command | accepted | 28.4 s | r-20261225T000037-85782413 |  |
| 4 | 9 | each build on its own | the command | accepted | 28.9 s | r-20261225T000324-fb0772a3 |  |
| 5 | 10 | with turns and one jobserver | the command | accepted | 27.9 s | r-20261225T000615-468c6473 |  |
| 5 | 11 | each build on its own | the command | accepted | 30.4 s | r-20261225T000904-68f0451f |  |

