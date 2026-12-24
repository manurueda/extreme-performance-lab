## \[SIMULATED\] EXP-P20: Without plugins, with one that is empty, and with five that bring something

> [!WARNING]
> SIMULATED: our own provider answered in the place of the model. This says nothing about the quality of the work or the speed of the model.

Expected: A plugin with nothing but its manifest is one file more to read, and nobody notices. Commands, skills and profiles of agents are read at the start and put their descriptions in front of the model, and a hook starts a program each time. With five small ones it should still be less than a tenth of a second.

### \[SIMULATED\] an empty one, in the tasks to develop with: reject

- yes: 15 blocks have runs that count
- not sure: accepted: 15 of 15 against 15 of 15 of the baseline. The difference is 0.0% (from -25.1% to 25.1%, at 97.5%), and it may be 5.0% worse. To show that takes about 96 runs of each arm, if both are equally good
- NO: \`tvc\_ms\` is 1.01x (from 0.98x to 1.02x, at 97.5%) as good, which improves it by 0.6% (from -2.2% to 2.3%, at 97.5%). More than 5.0% was asked
- yes: an accepted task costs 1.00x (from 1.00x to 1.00x, at 97.5%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

### \[SIMULATED\] five that bring something, in the tasks to develop with: reject

- yes: 15 blocks have runs that count
- not sure: accepted: 15 of 15 against 15 of 15 of the baseline. The difference is 0.0% (from -25.1% to 25.1%, at 97.5%), and it may be 5.0% worse. To show that takes about 96 runs of each arm, if both are equally good
- NO: \`tvc\_ms\` is 0.98x (from 0.94x to 1.00x, at 97.5%) as good, which improves it by -2.4% (from -6.9% to 0.4%, at 97.5%). More than 5.0% was asked
- yes: an accepted task costs 1.02x (from 1.02x to 1.02x, at 97.5%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

- there are 2 candidates, so each interval is at 97.50% for all of them together to be at 95%

### \[SIMULATED\] Arms, by tvc\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| no plugins | baseline | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 698 ms \[687 ms to 712 ms\] | 15 of 20 runs | 15 of 100 runs | 0 |
| an empty one | candidate | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 694 ms \[685 ms to 705 ms\] | 15 of 20 runs | 15 of 100 runs | 0 |
| five that bring something | candidate | 15 of 15 | 100% \[79.6% to 100%\] | 15 | 714 ms \[698 ms to 735 ms\] | 15 of 20 runs | 15 of 100 runs | 0 |

### \[SIMULATED\] How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| no plugins | 659 ms | 742 ms | 21 ms | 12.3 ms | 698 ms | \$0.1010 | 25,187 | \~5,158/h | 15 accepted |
| an empty one | 675 ms | 750 ms | 19.1 ms | 9.82 ms | 698 ms | \$0.1010 | 25,187 | \~5,157/h | 15 accepted |
| five that bring something | 688 ms | 807 ms | 34.7 ms | 17.3 ms | 727 ms | \$0.1026 | 25,587 | \~4,953/h | 15 accepted |

### \[SIMULATED\] an empty one against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 15 of 15 | 15 of 15 | 698 ms | 694 ms | 1.01x \[0.98x to 1.02x\] | 1.00x \[0.97x to 1.02x\] |
| all, geometric mean | 15 of 15 | 15 of 15 |  |  | 1.01x \[0.98x to 1.02x\] | 1.00x \[0.97x to 1.02x\] |

### \[SIMULATED\] five that bring something against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 15 of 15 | 15 of 15 | 698 ms | 714 ms | 0.98x \[0.94x to 1.00x\] | 0.96x \[0.93x to 0.99x\] |
| all, geometric mean | 15 of 15 | 15 of 15 |  |  | 0.98x \[0.94x to 1.00x\] | 0.96x \[0.93x to 0.99x\] |

### \[SIMULATED\] How the machine was

| arm | processors, median | memory, median of the most | swap, median of the most | memory pressure, the worst | heat, the worst | temperature, the most |
|---|---:|---:|---:|---|---|---:|
| no plugins | 47.9% | 1.1 GiB | 0 B | normal in all 15 | unknown | unknown |
| an empty one | 47.9% | 1.09 GiB | 0 B | normal in all 15 | unknown | unknown |
| five that bring something | 51.3% | 1.09 GiB | 0 B | normal in all 15 | unknown | unknown |

### \[SIMULATED\] Other metrics: medians of accepted runs

| metric | no plugins | an empty one | five that bring something |
|---|---:|---:|---:|
| agents | 0 | 0 | 0 |
| agents\_peak | 0 | 0 | 0 |
| cache\_read\_tokens | 0 | 0 | 0 |
| cache\_share | 0% | 0% | 0% |
| cache\_write\_tokens | 0 | 0 | 0 |
| cost\_usd | \$0.1010 | \$0.1010 | \$0.1026 |
| cpu\_ratio | 47.9% | 47.9% | 51.3% |
| first\_delivery\_ms | 528 ms | 532 ms | 541 ms |
| first\_request\_ms | 159 ms | 161 ms | 162 ms |
| input\_tokens | 25,169 | 25,169 | 25,569 |
| max\_rss\_bytes | 229 MiB | 229 MiB | 229 MiB |
| memory\_pressure\_ratio | 0% | 0% | 0% |
| memory\_pressure\_worst | normal | normal | normal |
| memory\_used\_bytes | 1.1 GiB | 1.09 GiB | 1.09 GiB |
| output\_tokens | 18 | 18 | 18 |
| phase\_generation\_ms | 8.33 ms | 8.49 ms | 8.09 ms |
| phase\_hooks\_ms | 0 ms | 0 ms | 4 ms |
| phase\_mcp\_ms | 0 ms | 0 ms | 0 ms |
| phase\_runtime\_ms | 329 ms | 324 ms | 344 ms |
| phase\_tools\_ms | 330 ms | 330 ms | 332 ms |
| phase\_waiting\_ms | 17 ms | 17 ms | 17 ms |
| requests | 2 | 2 | 2 |
| requests\_failed | 0 | 0 | 0 |
| retries | 0 | 0 | 0 |
| swap\_used\_bytes | 0 B | 0 B | 0 B |
| throttled | 0 | 0 | 0 |
| tps\_active | 914/s | 891/s | 884/s |
| tps\_task | 25.8/s | 25.9/s | 25.2/s |
| ttft\_ms\_p50 | 8.5 ms | 8.5 ms | 8.5 ms |
| validation\_ms | 5.08 ms | 5.23 ms | 5.21 ms |

### \[SIMULATED\] Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 3 | five that bring something | SIM-01 | accepted | 728 ms | r-20261224T233935-3fd078d1 |  |
| 0 | 4 | an empty one | SIM-01 | accepted | 684 ms | r-20261224T233936-e93825e1 |  |
| 0 | 5 | no plugins | SIM-01 | accepted | 693 ms | r-20261224T233937-073bdac6 |  |
| 1 | 6 | an empty one | SIM-01 | accepted | 718 ms | r-20261224T233938-87c102bb |  |
| 1 | 7 | five that bring something | SIM-01 | accepted | 698 ms | r-20261224T233938-a4d5a393 |  |
| 1 | 8 | no plugins | SIM-01 | accepted | 659 ms | r-20261224T233939-beb75e72 |  |
| 2 | 9 | five that bring something | SIM-01 | accepted | 688 ms | r-20261224T233940-dac56afa |  |
| 2 | 10 | an empty one | SIM-01 | accepted | 685 ms | r-20261224T233941-d69f4eab |  |
| 2 | 11 | no plugins | SIM-01 | accepted | 700 ms | r-20261224T233941-c7a7b701 |  |
| 3 | 12 | five that bring something | SIM-01 | accepted | 705 ms | r-20261224T233942-a71c8ab0 |  |
| 3 | 13 | an empty one | SIM-01 | accepted | 694 ms | r-20261224T233943-290d0c08 |  |
| 3 | 14 | no plugins | SIM-01 | accepted | 698 ms | r-20261224T233944-3fb26307 |  |
| 4 | 15 | five that bring something | SIM-01 | accepted | 712 ms | r-20261224T233945-daecb88d |  |
| 4 | 16 | an empty one | SIM-01 | accepted | 750 ms | r-20261224T233945-bd9f1a3f |  |
| 4 | 17 | no plugins | SIM-01 | accepted | 703 ms | r-20261224T233946-963b483a |  |
| 5 | 18 | five that bring something | SIM-01 | accepted | 735 ms | r-20261224T233947-e82263a9 |  |
| 5 | 19 | an empty one | SIM-01 | accepted | 705 ms | r-20261224T233948-0f99f97f |  |
| 5 | 20 | no plugins | SIM-01 | accepted | 687 ms | r-20261224T233949-b3db2898 |  |
| 6 | 21 | an empty one | SIM-01 | accepted | 693 ms | r-20261224T233949-a358b7da |  |
| 6 | 22 | five that bring something | SIM-01 | accepted | 787 ms | r-20261224T233950-6111760e |  |
| 6 | 23 | no plugins | SIM-01 | accepted | 692 ms | r-20261224T233951-2a6b4ebe |  |
| 7 | 24 | an empty one | SIM-01 | accepted | 697 ms | r-20261224T233952-74a2e105 |  |
| 7 | 25 | five that bring something | SIM-01 | accepted | 754 ms | r-20261224T233953-30f060bb |  |
| 7 | 26 | no plugins | SIM-01 | accepted | 742 ms | r-20261224T233953-84cc3ef3 |  |
| 8 | 27 | an empty one | SIM-01 | accepted | 705 ms | r-20261224T233954-e4b7846e |  |
| 8 | 28 | five that bring something | SIM-01 | accepted | 731 ms | r-20261224T233955-6d4426e9 |  |
| 8 | 29 | no plugins | SIM-01 | accepted | 712 ms | r-20261224T233956-d3b8c7ee |  |
| 9 | 30 | five that bring something | SIM-01 | accepted | 807 ms | r-20261224T233957-0ab31612 |  |
| 9 | 31 | an empty one | SIM-01 | accepted | 675 ms | r-20261224T233957-9527799f |  |
| 9 | 32 | no plugins | SIM-01 | accepted | 684 ms | r-20261224T233958-673e7ee4 |  |
| 10 | 33 | an empty one | SIM-01 | accepted | 681 ms | r-20261224T233959-7ae597f1 |  |
| 10 | 34 | no plugins | SIM-01 | accepted | 679 ms | r-20261224T234000-4c98f499 |  |
| 10 | 35 | five that bring something | SIM-01 | accepted | 713 ms | r-20261224T234001-ec423b4b |  |
| 11 | 36 | an empty one | SIM-01 | accepted | 691 ms | r-20261224T234001-bdba5acb |  |
| 11 | 37 | five that bring something | SIM-01 | accepted | 697 ms | r-20261224T234002-88b9e1a9 |  |
| 11 | 38 | no plugins | SIM-01 | accepted | 719 ms | r-20261224T234003-d3d95371 |  |
| 12 | 39 | no plugins | SIM-01 | accepted | 686 ms | r-20261224T234004-6082959d |  |
| 12 | 40 | five that bring something | SIM-01 | accepted | 738 ms | r-20261224T234004-44223521 |  |
| 12 | 41 | an empty one | SIM-01 | accepted | 686 ms | r-20261224T234005-7cffedbc |  |
| 13 | 42 | no plugins | SIM-01 | accepted | 715 ms | r-20261224T234006-15bb9529 |  |
| 13 | 43 | five that bring something | SIM-01 | accepted | 696 ms | r-20261224T234007-825fed2d |  |
| 13 | 44 | an empty one | SIM-01 | accepted | 696 ms | r-20261224T234008-cc31b211 |  |
| 14 | 45 | an empty one | SIM-01 | accepted | 713 ms | r-20261224T234008-639bb051 |  |
| 14 | 46 | no plugins | SIM-01 | accepted | 698 ms | r-20261224T234009-6102e2ab |  |
| 14 | 47 | five that bring something | SIM-01 | accepted | 714 ms | r-20261224T234010-09975c49 |  |

