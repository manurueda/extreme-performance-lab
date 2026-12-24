## \[SIMULATED\] EXP-P10: The start of Claude Code, cold and warm

> [!WARNING]
> SIMULATED: our own provider answered in the place of the model. This says nothing about the quality of the work or the speed of the model.

Expected: The first time after the computer starts, the program has to come from the disk. That should be most of a cold start, and a new folder of configuration should hardly be noticed.

### \[SIMULATED\] a new configuration: reject

- yes: 20 blocks have runs that count
- not sure: accepted: 20 of 20 against 20 of 20 of the baseline. The difference is 0.0% (from -22.3% to 22.3%, at 98.3%), and it may be 5.0% worse. To show that takes about 109 runs of each arm, if both are equally good
- NO: \`wall\_ms\` is 0.96x (from 0.89x to 1.02x, at 98.3%) as good, which improves it by -4.7% (from -12.0% to 1.6%, at 98.3%). More than 5.0% was asked
- yes: an accepted task costs 1.00x (from 1.00x to 1.00x, at 98.3%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

### \[SIMULATED\] not in memory: reject

- yes: 20 blocks have runs that count
- not sure: accepted: 20 of 20 against 20 of 20 of the baseline. The difference is 0.0% (from -22.3% to 22.3%, at 98.3%), and it may be 5.0% worse. To show that takes about 109 runs of each arm, if both are equally good
- NO: \`wall\_ms\` is 0.42x (from 0.35x to 0.45x, at 98.3%) as good, which improves it by -140.3% (from -183.6% to -123.9%, at 98.3%). More than 5.0% was asked
- yes: an accepted task costs 1.00x (from 1.00x to 1.00x, at 98.3%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

### \[SIMULATED\] only its version: not enough to tell

- yes: 20 blocks have runs that count
- not sure: accepted: 20 of 20 against 20 of 20 of the baseline. The difference is 0.0% (from -22.3% to 22.3%, at 98.3%), and it may be 5.0% worse. To show that takes about 109 runs of each arm, if both are equally good
- yes: \`wall\_ms\` is 37.63x (from 35.44x to 39.38x, at 98.3%) as good, which improves it by 97.3% (from 97.2% to 97.5%, at 98.3%). More than 5.0% was asked
- the provider was simulated: this says nothing about the quality of the work

- there are 3 candidates, so each interval is at 98.33% for all of them together to be at 95%

### \[SIMULATED\] Arms, by wall\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| again | baseline | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 443 ms \[424 ms to 456 ms\] | 487 ms | 20 of 100 runs | 0 |
| a new configuration | candidate | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 464 ms \[447 ms to 480 ms\] | 522 ms | 20 of 100 runs | 0 |
| not in memory | candidate | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 1.07 s \[1 s to 1.22 s\] | 1.52 s | 20 of 100 runs | 0 |
| only its version | candidate | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 11.8 ms \[11.4 ms to 12 ms\] | 12.5 ms | 20 of 100 runs | 0 |

### \[SIMULATED\] How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| again | 411 ms | 671 ms | 34.2 ms | 19.1 ms | unknown | \$0.0014 | unknown | \~7,969/h | 20 accepted |
| a new configuration | 420 ms | 527 ms | 44.4 ms | 22.7 ms | unknown | \$0.0014 | unknown | \~7,675/h | 20 accepted |
| not in memory | 952 ms | 1.73 s | 245 ms | 103 ms | unknown | \$0.0014 | unknown | \~3,124/h | 20 accepted |
| only its version | 11 ms | 13.1 ms | 0.682 ms | 0.367 ms | unknown | unknown | unknown | \~304,722/h | 20 accepted |

### \[SIMULATED\] a new configuration against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 20 of 20 | 20 of 20 | 443 ms | 464 ms | 0.96x \[0.89x to 1.02x\] |  |
| all, geometric mean | 20 of 20 | 20 of 20 |  |  | 0.96x \[0.89x to 1.02x\] |  |

### \[SIMULATED\] not in memory against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 20 of 20 | 20 of 20 | 443 ms | 1.07 s | 0.42x \[0.35x to 0.45x\] |  |
| all, geometric mean | 20 of 20 | 20 of 20 |  |  | 0.42x \[0.35x to 0.45x\] |  |

### \[SIMULATED\] only its version against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 20 of 20 | 20 of 20 | 443 ms | 11.8 ms | 37.63x \[35.44x to 39.38x\] |  |
| all, geometric mean | 20 of 20 | 20 of 20 |  |  | 37.63x \[35.44x to 39.38x\] |  |

### \[SIMULATED\] Other metrics: medians of accepted runs

| metric | again | a new configuration | not in memory | only its version |
|---|---:|---:|---:|---:|
| cost\_usd | \$0.0014 | \$0.0014 | \$0.0014 | unknown |
| cpu\_ratio | unknown | unknown | 5% (in 2 of 20) | unknown |
| max\_rss\_bytes | 146 MiB | 147 MiB | 143 MiB | 39.9 MiB |
| memory\_used\_bytes | unknown | unknown | 1.52 GiB (in 2 of 20) | unknown |
| page\_faults | 16,333 | 16,810 | 16,959 | 1,815 |
| swap\_used\_bytes | unknown | unknown | 0 B (in 2 of 20) | unknown |
| system\_ms | 86.3 ms | 96.1 ms | 155 ms | 7.99 ms |
| user\_ms | 188 ms | 193 ms | 206 ms | 3.87 ms |

### \[SIMULATED\] Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 8 | only its version | the command | accepted | 11.1 ms | r-20261224T195306-4ee5b21d |  |
| 0 | 9 | a new configuration | the command | accepted | 438 ms | r-20261224T195306-b301e911 |  |
| 0 | 10 | not in memory | the command | accepted | 952 ms | r-20261224T195307-d32736c7 |  |
| 0 | 11 | again | the command | accepted | 477 ms | r-20261224T195308-7e306ad1 |  |
| 1 | 12 | not in memory | the command | accepted | 1.07 s | r-20261224T195309-03d8f29e |  |
| 1 | 13 | again | the command | accepted | 423 ms | r-20261224T195310-ae74a61a |  |
| 1 | 14 | only its version | the command | accepted | 12.5 ms | r-20261224T195310-506636a2 |  |
| 1 | 15 | a new configuration | the command | accepted | 446 ms | r-20261224T195310-9ccc9da4 |  |
| 2 | 16 | only its version | the command | accepted | 11.2 ms | r-20261224T195311-bd73af5a |  |
| 2 | 17 | a new configuration | the command | accepted | 527 ms | r-20261224T195311-e4b70d08 |  |
| 2 | 18 | not in memory | the command | accepted | 1.06 s | r-20261224T195311-10abe197 |  |
| 2 | 19 | again | the command | accepted | 416 ms | r-20261224T195313-1c234a4d |  |
| 3 | 20 | only its version | the command | accepted | 11.4 ms | r-20261224T195313-562381e1 |  |
| 3 | 21 | a new configuration | the command | accepted | 465 ms | r-20261224T195313-74fd14c6 |  |
| 3 | 22 | not in memory | the command | accepted | 1.06 s | r-20261224T195314-5e0cf7eb |  |
| 3 | 23 | again | the command | accepted | 424 ms | r-20261224T195315-48a5918f |  |
| 4 | 24 | again | the command | accepted | 446 ms | r-20261224T195315-7de76fc1 |  |
| 4 | 25 | not in memory | the command | accepted | 1.31 s | r-20261224T195316-95bc472a |  |
| 4 | 26 | only its version | the command | accepted | 12.5 ms | r-20261224T195317-59242bde |  |
| 4 | 27 | a new configuration | the command | accepted | 507 ms | r-20261224T195317-780853ff |  |
| 5 | 28 | a new configuration | the command | accepted | 474 ms | r-20261224T195318-8d3005f3 |  |
| 5 | 29 | only its version | the command | accepted | 11 ms | r-20261224T195319-ff6901d0 |  |
| 5 | 30 | not in memory | the command | accepted | 1.39 s | r-20261224T195319-905bf885 |  |
| 5 | 31 | again | the command | accepted | 441 ms | r-20261224T195320-466338be |  |
| 6 | 32 | not in memory | the command | accepted | 1.51 s | r-20261224T195321-3c03ac2a |  |
| 6 | 33 | only its version | the command | accepted | 12 ms | r-20261224T195322-8b923498 |  |
| 6 | 34 | again | the command | accepted | 671 ms | r-20261224T195323-1d7bf4f8 |  |
| 6 | 35 | a new configuration | the command | accepted | 437 ms | r-20261224T195324-105c716b |  |
| 7 | 36 | a new configuration | the command | accepted | 463 ms | r-20261224T195324-0ca9fce7 |  |
| 7 | 37 | not in memory | the command | accepted | 1.73 s | r-20261224T195325-dbe5b591 |  |
| 7 | 38 | only its version | the command | accepted | 11.8 ms | r-20261224T195327-96e64402 |  |
| 7 | 39 | again | the command | accepted | 417 ms | r-20261224T195327-ca45d8fa |  |
| 8 | 40 | not in memory | the command | accepted | 1.22 s | r-20261224T195328-802d3377 |  |
| 8 | 41 | only its version | the command | accepted | 11.3 ms | r-20261224T195329-a5d1550d |  |
| 8 | 42 | a new configuration | the command | accepted | 498 ms | r-20261224T195329-6637ef4c |  |
| 8 | 43 | again | the command | accepted | 449 ms | r-20261224T195330-fe23a01e |  |
| 9 | 44 | only its version | the command | accepted | 12.1 ms | r-20261224T195330-44f7ea5f |  |
| 9 | 45 | again | the command | accepted | 456 ms | r-20261224T195331-c22a2131 |  |
| 9 | 46 | not in memory | the command | accepted | 1 s | r-20261224T195331-91bd4b80 |  |
| 9 | 47 | a new configuration | the command | accepted | 474 ms | r-20261224T195332-d8a6dd9e |  |
| 10 | 48 | not in memory | the command | accepted | 952 ms | r-20261224T195333-b14c9647 |  |
| 10 | 49 | again | the command | accepted | 425 ms | r-20261224T195334-1dc78cdd |  |
| 10 | 50 | a new configuration | the command | accepted | 452 ms | r-20261224T195334-d2c4e836 |  |
| 10 | 51 | only its version | the command | accepted | 11.7 ms | r-20261224T195335-98429573 |  |
| 11 | 52 | not in memory | the command | accepted | 999 ms | r-20261224T195335-ee5b94bb |  |
| 11 | 53 | a new configuration | the command | accepted | 440 ms | r-20261224T195336-a45a9336 |  |
| 11 | 54 | only its version | the command | accepted | 11.9 ms | r-20261224T195337-e270e392 |  |
| 11 | 55 | again | the command | accepted | 421 ms | r-20261224T195337-91f780f3 |  |
| 12 | 56 | again | the command | accepted | 435 ms | r-20261224T195337-a5a0fc69 |  |
| 12 | 57 | only its version | the command | accepted | 12 ms | r-20261224T195338-17532f92 |  |
| 12 | 58 | a new configuration | the command | accepted | 420 ms | r-20261224T195338-4c19c2f3 |  |
| 12 | 59 | not in memory | the command | accepted | 995 ms | r-20261224T195338-9917d75b |  |
| 13 | 60 | again | the command | accepted | 462 ms | r-20261224T195339-83a7b718 |  |
| 13 | 61 | a new configuration | the command | accepted | 471 ms | r-20261224T195340-27760a7d |  |
| 13 | 62 | only its version | the command | accepted | 11.6 ms | r-20261224T195340-29e34bd8 |  |
| 13 | 63 | not in memory | the command | accepted | 1.06 s | r-20261224T195340-df659a1a |  |
| 14 | 64 | not in memory | the command | accepted | 963 ms | r-20261224T195341-016e1fbf |  |
| 14 | 65 | again | the command | accepted | 425 ms | r-20261224T195343-3dc2f358 |  |
| 14 | 66 | a new configuration | the command | accepted | 449 ms | r-20261224T195343-efa95923 |  |
| 14 | 67 | only its version | the command | accepted | 11.3 ms | r-20261224T195344-0de620ed |  |
| 15 | 68 | again | the command | accepted | 455 ms | r-20261224T195344-ef13668a |  |
| 15 | 69 | a new configuration | the command | accepted | 454 ms | r-20261224T195344-8401ec5a |  |
| 15 | 70 | only its version | the command | accepted | 13.1 ms | r-20261224T195345-ed7566a3 |  |
| 15 | 71 | not in memory | the command | accepted | 1.08 s | r-20261224T195345-e0b40d75 |  |
| 16 | 72 | only its version | the command | accepted | 11.7 ms | r-20261224T195346-fdf87fd2 |  |
| 16 | 73 | again | the command | accepted | 464 ms | r-20261224T195346-8adb74d2 |  |
| 16 | 74 | not in memory | the command | accepted | 1.22 s | r-20261224T195347-6f69d0db |  |
| 16 | 75 | a new configuration | the command | accepted | 437 ms | r-20261224T195348-e3ff5723 |  |
| 17 | 76 | again | the command | accepted | 450 ms | r-20261224T195349-b43954ab |  |
| 17 | 77 | not in memory | the command | accepted | 1.17 s | r-20261224T195349-29850934 |  |
| 17 | 78 | only its version | the command | accepted | 11.5 ms | r-20261224T195351-8ba3a476 |  |
| 17 | 79 | a new configuration | the command | accepted | 486 ms | r-20261224T195351-dd3a129f |  |
| 18 | 80 | not in memory | the command | accepted | 1.31 s | r-20261224T195351-4cce633a |  |
| 18 | 81 | a new configuration | the command | accepted | 520 ms | r-20261224T195353-01ac0947 |  |
| 18 | 82 | only its version | the command | accepted | 12 ms | r-20261224T195353-6dfbf477 |  |
| 18 | 83 | again | the command | accepted | 467 ms | r-20261224T195353-00709ec0 |  |
| 19 | 84 | again | the command | accepted | 411 ms | r-20261224T195354-c3dc6db7 |  |
| 19 | 85 | only its version | the command | accepted | 12.5 ms | r-20261224T195354-ca80df96 |  |
| 19 | 86 | not in memory | the command | accepted | 1 s | r-20261224T195354-7086700a |  |
| 19 | 87 | a new configuration | the command | accepted | 522 ms | r-20261224T195356-c067bf69 |  |

