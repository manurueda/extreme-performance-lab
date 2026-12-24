## \[SIMULATED\] EXP-P15: Ten files written, with a hook that Claude waits for, or not

> [!WARNING]
> SIMULATED: our own provider answered in the place of the model. This says nothing about the quality of the work or the speed of the model.

Expected: A hook of one second after each file is ten seconds more if somebody waits for it, and nothing if nobody does. A hook that does nothing still has to start a shell.

### \[SIMULATED\] a hook that does nothing, in the tasks to develop with: reject

- yes: 10 blocks have runs that count
- not sure: accepted: 10 of 10 against 10 of 10 of the baseline. The difference is 0.0% (from -36.4% to 36.4%, at 98.3%), and it may be 5.0% worse. To show that takes about 109 runs of each arm, if both are equally good
- NO: \`tvc\_ms\` is 0.88x (from 0.79x to 1.01x, at 98.3%) as good, which improves it by -13.1% (from -26.3% to 0.7%, at 98.3%). More than 5.0% was asked
- yes: an accepted task costs 1.00x (from 1.00x to 1.00x, at 98.3%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

### \[SIMULATED\] a second, and it waits, in the tasks to develop with: reject

- yes: 10 blocks have runs that count
- not sure: accepted: 10 of 10 against 10 of 10 of the baseline. The difference is 0.0% (from -36.4% to 36.4%, at 98.3%), and it may be 5.0% worse. To show that takes about 109 runs of each arm, if both are equally good
- NO: \`tvc\_ms\` is 0.08x (from 0.08x to 0.08x, at 98.3%) as good, which improves it by -1175.0% (from -1221.7% to -1111.5%, at 98.3%). More than 5.0% was asked
- yes: an accepted task costs 1.00x (from 1.00x to 1.00x, at 98.3%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

### \[SIMULATED\] a second, and it does not, in the tasks to develop with: reject

- yes: 10 blocks have runs that count
- not sure: accepted: 10 of 10 against 10 of 10 of the baseline. The difference is 0.0% (from -36.4% to 36.4%, at 98.3%), and it may be 5.0% worse. To show that takes about 109 runs of each arm, if both are equally good
- NO: \`tvc\_ms\` is 0.73x (from 0.63x to 0.85x, at 98.3%) as good, which improves it by -36.3% (from -59.1% to -17.5%, at 98.3%). More than 5.0% was asked
- yes: an accepted task costs 1.00x (from 1.00x to 1.00x, at 98.3%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

- there are 3 candidates, so each interval is at 98.33% for all of them together to be at 95%

### \[SIMULATED\] Arms, by tvc\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| no hook | baseline | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 859 ms \[831 ms to 898 ms\] | 10 of 20 runs | 10 of 100 runs | 0 |
| a hook that does nothing | candidate | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 971 ms \[881 ms to 1.05 s\] | 10 of 20 runs | 10 of 100 runs | 0 |
| a second, and it waits | candidate | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 10.9 s \[10.9 s to 11 s\] | 10 of 20 runs | 10 of 100 runs | 0 |
| a second, and it does not | candidate | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 1.17 s \[1.03 s to 1.33 s\] | 10 of 20 runs | 10 of 100 runs | 0 |

### \[SIMULATED\] How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| no hook | 812 ms | 1.25 s | 58 ms | 27.7 ms | 895 ms | \$0.0700 | 63,862 | \~4,021/h | 10 accepted |
| a hook that does nothing | 852 ms | 1.08 s | 148 ms | 79.1 ms | 968 ms | \$0.0700 | 63,862 | \~3,721/h | 10 accepted |
| a second, and it waits | 10.9 s | 11.2 s | 89.2 ms | 29.1 ms | 11 s | \$0.0700 | 63,862 | \~328/h | 10 accepted |
| a second, and it does not | 999 ms | 1.53 s | 278 ms | 143 ms | 1.2 s | \$0.0700 | 63,862 | \~3,006/h | 10 accepted |

### \[SIMULATED\] a hook that does nothing against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 10 of 10 | 10 of 10 | 859 ms | 971 ms | 0.88x \[0.79x to 1.01x\] | 0.93x \[0.84x to 1.07x\] |
| all, geometric mean | 10 of 10 | 10 of 10 |  |  | 0.88x \[0.79x to 1.01x\] | 0.93x \[0.84x to 1.07x\] |

### \[SIMULATED\] a second, and it waits against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 10 of 10 | 10 of 10 | 859 ms | 10.9 s | 0.08x \[0.08x to 0.08x\] | 0.08x \[0.08x to 0.10x\] |
| all, geometric mean | 10 of 10 | 10 of 10 |  |  | 0.08x \[0.08x to 0.08x\] | 0.08x \[0.08x to 0.10x\] |

### \[SIMULATED\] a second, and it does not against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 10 of 10 | 10 of 10 | 859 ms | 1.17 s | 0.73x \[0.63x to 0.85x\] | 0.75x \[0.66x to 0.86x\] |
| all, geometric mean | 10 of 10 | 10 of 10 |  |  | 0.73x \[0.63x to 0.85x\] | 0.75x \[0.66x to 0.86x\] |

### \[SIMULATED\] Other metrics: medians of accepted runs

| metric | no hook | a hook that does nothing | a second, and it waits | a second, and it does not |
|---|---:|---:|---:|---:|
| agents | 0 | 0 | 0 | 0 |
| agents\_peak | 0 | 0 | 0 | 0 |
| cache\_read\_tokens | 60,000 | 60,000 | 60,000 | 60,000 |
| cache\_share | 98% | 98% | 98% | 98% |
| cache\_write\_tokens | 0 | 0 | 0 | 0 |
| cost\_usd | \$0.0700 | \$0.0700 | \$0.0700 | \$0.0700 |
| cpu\_ratio | 42.8% | 56.9% | 9.3% | 35.1% |
| first\_delivery\_ms | 659 ms | 707 ms | 10.8 s | 731 ms |
| input\_tokens | 1,200 | 1,200 | 1,200 | 1,200 |
| max\_rss\_bytes | 187 MiB | 189 MiB | 171 MiB | 257 MiB |
| memory\_used\_bytes | 990 MiB | 997 MiB | 998 MiB | 1019 MiB |
| output\_tokens | 2,662 | 2,662 | 2,662 | 2,662 |
| phase\_generation\_ms | 51.4 ms | 50.1 ms | 48.7 ms | 49.8 ms |
| phase\_hooks\_ms | 0 ms | 24 ms | 10.1 s | 21.5 ms |
| phase\_mcp\_ms | 0 ms | 0 ms | 0 ms | 0 ms |
| phase\_runtime\_ms | 378 ms | 412 ms | 384 ms | 548 ms |
| phase\_tools\_ms | 303 ms | 303 ms | 321 ms | 324 ms |
| phase\_waiting\_ms | 88 ms | 89 ms | 93.5 ms | 93 ms |
| requests | 12 | 12 | 12 | 12 |
| requests\_failed | 0 | 0 | 0 | 0 |
| retries | 0 | 0 | 0 | 0 |
| swap\_used\_bytes | 0 B | 0 B | 0 B | 0 B |
| throttled | 0 | 0 | 0 | 0 |
| tps\_active | 45,863/s | 47,524/s | 48,381/s | 47,065/s |
| tps\_task | 3,101/s | 2,744/s | 243/s | 2,287/s |
| ttft\_ms\_p50 | 7.5 ms | 7 ms | 8 ms | 8 ms |
| validation\_ms | 4.65 ms | 4.66 ms | 4.67 ms | 4.68 ms |

### \[SIMULATED\] Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 4 | a second, and it does not | SIM-01 | accepted | 1.08 s | r-20261224T200346-9a993b30 |  |
| 0 | 5 | a hook that does nothing | SIM-01 | accepted | 903 ms | r-20261224T200347-e2939d65 |  |
| 0 | 6 | a second, and it waits | SIM-01 | accepted | 10.9 s | r-20261224T200348-7acf41a6 |  |
| 0 | 7 | no hook | SIM-01 | accepted | 907 ms | r-20261224T200359-6f7d85e3 |  |
| 1 | 8 | a second, and it waits | SIM-01 | accepted | 11.1 s | r-20261224T200400-eff2cfc3 |  |
| 1 | 9 | no hook | SIM-01 | accepted | 1.25 s | r-20261224T200411-de947159 |  |
| 1 | 10 | a second, and it does not | SIM-01 | accepted | 1.25 s | r-20261224T200413-1335cce8 |  |
| 1 | 11 | a hook that does nothing | SIM-01 | accepted | 1 s | r-20261224T200414-a5dba376 |  |
| 2 | 12 | a second, and it does not | SIM-01 | accepted | 1.03 s | r-20261224T200415-865e81ea |  |
| 2 | 13 | a hook that does nothing | SIM-01 | accepted | 881 ms | r-20261224T200417-47e39135 |  |
| 2 | 14 | a second, and it waits | SIM-01 | accepted | 10.9 s | r-20261224T200418-baceb903 |  |
| 2 | 15 | no hook | SIM-01 | accepted | 898 ms | r-20261224T200429-fc5e5aae |  |
| 3 | 16 | a second, and it does not | SIM-01 | accepted | 1.09 s | r-20261224T200430-a37d9062 |  |
| 3 | 17 | a hook that does nothing | SIM-01 | accepted | 940 ms | r-20261224T200431-9ea3597f |  |
| 3 | 18 | a second, and it waits | SIM-01 | accepted | 10.9 s | r-20261224T200432-1dbabb25 |  |
| 3 | 19 | no hook | SIM-01 | accepted | 840 ms | r-20261224T200443-7d046dd2 |  |
| 4 | 20 | no hook | SIM-01 | accepted | 830 ms | r-20261224T200444-1056b9b6 |  |
| 4 | 21 | a second, and it waits | SIM-01 | accepted | 11 s | r-20261224T200445-435d5886 |  |
| 4 | 22 | a second, and it does not | SIM-01 | accepted | 1.35 s | r-20261224T200456-ccce28b3 |  |
| 4 | 23 | a hook that does nothing | SIM-01 | accepted | 1.08 s | r-20261224T200457-2a75c987 |  |
| 5 | 24 | a hook that does nothing | SIM-01 | accepted | 869 ms | r-20261224T200458-3ccf66df |  |
| 5 | 25 | a second, and it does not | SIM-01 | accepted | 1.53 s | r-20261224T200459-59354c48 |  |
| 5 | 26 | a second, and it waits | SIM-01 | accepted | 11.2 s | r-20261224T200501-a5e279b7 |  |
| 5 | 27 | no hook | SIM-01 | accepted | 868 ms | r-20261224T200512-25ea339c |  |
| 6 | 28 | a second, and it waits | SIM-01 | accepted | 11 s | r-20261224T200513-8f774b12 |  |
| 6 | 29 | a second, and it does not | SIM-01 | accepted | 999 ms | r-20261224T200525-287ee531 |  |
| 6 | 30 | no hook | SIM-01 | accepted | 812 ms | r-20261224T200526-f63e319e |  |
| 6 | 31 | a hook that does nothing | SIM-01 | accepted | 852 ms | r-20261224T200527-79d85b3d |  |
| 7 | 32 | a hook that does nothing | SIM-01 | accepted | 1.08 s | r-20261224T200528-e8938d5a |  |
| 7 | 33 | a second, and it waits | SIM-01 | accepted | 11 s | r-20261224T200529-422b7ec8 |  |
| 7 | 34 | a second, and it does not | SIM-01 | accepted | 1.33 s | r-20261224T200540-5de65aa3 |  |
| 7 | 35 | no hook | SIM-01 | accepted | 871 ms | r-20261224T200542-d6a312d2 |  |
| 8 | 36 | a second, and it waits | SIM-01 | accepted | 10.9 s | r-20261224T200542-c76cb34e |  |
| 8 | 37 | a second, and it does not | SIM-01 | accepted | 1.02 s | r-20261224T200554-52b16d13 |  |
| 8 | 38 | a hook that does nothing | SIM-01 | accepted | 1.03 s | r-20261224T200555-62ed3ca8 |  |
| 8 | 39 | no hook | SIM-01 | accepted | 850 ms | r-20261224T200556-adf1313d |  |
| 9 | 40 | a second, and it does not | SIM-01 | accepted | 1.29 s | r-20261224T200557-befb0b40 |  |
| 9 | 41 | no hook | SIM-01 | accepted | 831 ms | r-20261224T200558-4e584d11 |  |
| 9 | 42 | a second, and it waits | SIM-01 | accepted | 10.9 s | r-20261224T200559-ad2320d9 |  |
| 9 | 43 | a hook that does nothing | SIM-01 | accepted | 1.04 s | r-20261224T200610-bb9bce91 |  |

