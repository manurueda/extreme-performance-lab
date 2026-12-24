## EXP-P03: More and more terminals at once

Expected: A session writes little, so a computer should have room for tens of them before what one writes comes late.

### 10 at once: not enough to tell

- yes: 8 blocks have runs that count
- not sure: accepted: 8 of 8 against 8 of 8 of the baseline. The difference is 0.0% (from -45.3% to 45.3%, at 99.0%), and it may be 5.0% worse. To show that takes about 127 runs of each arm, if both are equally good
- yes: \`round\_trip\_ms\_p50\` is 1.34x (from 1.26x to 1.52x, at 99.0%) as good, which improves it by 25.5% (from 20.7% to 34.2%, at 99.0%). More than 5.0% was asked

### 100 at once: not enough to tell

- yes: 8 blocks have runs that count
- not sure: accepted: 8 of 8 against 8 of 8 of the baseline. The difference is 0.0% (from -45.3% to 45.3%, at 99.0%), and it may be 5.0% worse. To show that takes about 127 runs of each arm, if both are equally good
- yes: \`round\_trip\_ms\_p50\` is 1.25x (from 1.16x to 1.47x, at 99.0%) as good, which improves it by 20.2% (from 13.9% to 31.8%, at 99.0%). More than 5.0% was asked

### 500 at once: reject

- yes: 8 blocks have runs that count
- not sure: accepted: 8 of 8 against 8 of 8 of the baseline. The difference is 0.0% (from -45.3% to 45.3%, at 99.0%), and it may be 5.0% worse. To show that takes about 127 runs of each arm, if both are equally good
- NO: \`round\_trip\_ms\_p50\` is 0.70x (from 0.65x to 0.82x, at 99.0%) as good, which improves it by -42.4% (from -54.0% to -21.5%, at 99.0%). More than 5.0% was asked

### 1000 at once: reject

- yes: 8 blocks have runs that count
- not sure: accepted: 8 of 8 against 8 of 8 of the baseline. The difference is 0.0% (from -45.3% to 45.3%, at 99.0%), and it may be 5.0% worse. To show that takes about 127 runs of each arm, if both are equally good
- NO: \`round\_trip\_ms\_p50\` is 0.41x (from 0.39x to 0.44x, at 99.0%) as good, which improves it by -146.5% (from -158.5% to -125.1%, at 99.0%). More than 5.0% was asked

### 2000 at once: reject

- yes: 8 blocks have runs that count
- not sure: accepted: 8 of 8 against 8 of 8 of the baseline. The difference is 0.0% (from -45.3% to 45.3%, at 99.0%), and it may be 5.0% worse. To show that takes about 127 runs of each arm, if both are equally good
- NO: \`round\_trip\_ms\_p50\` is 0.15x (from 0.13x to 0.18x, at 99.0%) as good, which improves it by -584.2% (from -675.5% to -453.3%, at 99.0%). More than 5.0% was asked

- there are 5 candidates, so each interval is at 99.00% for all of them together to be at 95%

### Arms, by round\_trip\_ms\_p50

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| one | baseline | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 0.106 ms \[0.103 ms to 0.119 ms\] | 8 of 20 runs | 8 of 100 runs | 0 |
| 10 at once | candidate | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 0.079 ms \[0.077 ms to 0.084 ms\] | 8 of 20 runs | 8 of 100 runs | 0 |
| 100 at once | candidate | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 0.085 ms \[0.081 ms to 0.09 ms\] | 8 of 20 runs | 8 of 100 runs | 0 |
| 500 at once | candidate | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 0.151 ms \[0.147 ms to 0.16 ms\] | 8 of 20 runs | 8 of 100 runs | 0 |
| 1000 at once | candidate | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 0.262 ms \[0.256 ms to 0.283 ms\] | 8 of 20 runs | 8 of 100 runs | 0 |
| 2000 at once | candidate | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 0.728 ms \[0.691 ms to 0.804 ms\] | 8 of 20 runs | 8 of 100 runs | 0 |

### How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| one | 0.103 ms | 0.131 ms | 0.014 ms | 0.003 ms | unknown | unknown | unknown | \~12/h | 8 accepted |
| 10 at once | 0.076 ms | 0.087 ms | 0.004 ms | 0.002 ms | unknown | unknown | unknown | \~12/h | 8 accepted |
| 100 at once | 0.08 ms | 0.095 ms | 0.008 ms | 0.004 ms | unknown | unknown | unknown | \~12/h | 8 accepted |
| 500 at once | 0.143 ms | 0.161 ms | 0.006 ms | 0.004 ms | unknown | unknown | unknown | \~12/h | 8 accepted |
| 1000 at once | 0.248 ms | 0.289 ms | 0.025 ms | 0.01 ms | unknown | unknown | unknown | \~12/h | 8 accepted |
| 2000 at once | 0.685 ms | 0.831 ms | 0.062 ms | 0.034 ms | unknown | unknown | unknown | \~12/h | 8 accepted |

### 10 at once against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 8 of 8 | 8 of 8 | 0.106 ms | 0.079 ms | 1.34x \[1.26x to 1.52x\] |  |
| all, geometric mean | 8 of 8 | 8 of 8 |  |  | 1.34x \[1.26x to 1.52x\] |  |

### 100 at once against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 8 of 8 | 8 of 8 | 0.106 ms | 0.085 ms | 1.25x \[1.16x to 1.47x\] |  |
| all, geometric mean | 8 of 8 | 8 of 8 |  |  | 1.25x \[1.16x to 1.47x\] |  |

### 500 at once against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 8 of 8 | 8 of 8 | 0.106 ms | 0.151 ms | 0.70x \[0.65x to 0.82x\] |  |
| all, geometric mean | 8 of 8 | 8 of 8 |  |  | 0.70x \[0.65x to 0.82x\] |  |

### 1000 at once against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 8 of 8 | 8 of 8 | 0.106 ms | 0.262 ms | 0.41x \[0.39x to 0.44x\] |  |
| all, geometric mean | 8 of 8 | 8 of 8 |  |  | 0.41x \[0.39x to 0.44x\] |  |

### 2000 at once against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 8 of 8 | 8 of 8 | 0.106 ms | 0.728 ms | 0.15x \[0.13x to 0.18x\] |  |
| all, geometric mean | 8 of 8 | 8 of 8 |  |  | 0.15x \[0.13x to 0.18x\] |  |

### Other metrics: medians of accepted runs

| metric | one | 10 at once | 100 at once | 500 at once | 1000 at once | 2000 at once |
|---|---:|---:|---:|---:|---:|---:|
| cpu\_ratio | 0% | 0.2% | 1.4% | 13.1% | 32.1% | 64.3% |
| late\_ms\_p95 | 0.457 ms | 0.17 ms | 0.159 ms | 0.286 ms | 0.476 ms | 0.595 ms |
| memory\_used\_bytes | 1011 MiB | 1017 MiB | 1.05 GiB | 1.42 GiB | 1.9 GiB | 2.86 GiB |
| programs\_memory\_bytes | 4.16 MiB | 42.5 MiB | 426 MiB | 2.08 GiB | 4.16 GiB | 8.33 GiB |
| ready\_ms | 2.03 ms | 11.7 ms | 140 ms | 730 ms | 1.51 s | 3.08 s |
| start\_ms | 0.914 ms | 9.95 ms | 127 ms | 674 ms | 1.4 s | 2.85 s |
| swap\_used\_bytes | 0 B | 0 B | 0 B | 0 B | 0 B | 0 B |

### Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 0 | 500 at once | the command | accepted | 0.147 ms | r-20261224T210743-e185af1e |  |
| 0 | 1 | 2000 at once | the command | accepted | 0.74 ms | r-20261224T210803-5388c0e8 |  |
| 0 | 2 | 10 at once | the command | accepted | 0.079 ms | r-20261224T211025-f7de063c |  |
| 0 | 3 | 100 at once | the command | accepted | 0.09 ms | r-20261224T211031-f2242bfb |  |
| 0 | 4 | 1000 at once | the command | accepted | 0.289 ms | r-20261224T211039-60d47c38 |  |
| 0 | 5 | one | the command | accepted | 0.118 ms | r-20261224T211125-9d9e8dd3 |  |
| 1 | 6 | 500 at once | the command | accepted | 0.161 ms | r-20261224T211130-0538a4ef |  |
| 1 | 7 | 100 at once | the command | accepted | 0.082 ms | r-20261224T211150-a3a360b5 |  |
| 1 | 8 | one | the command | accepted | 0.104 ms | r-20261224T211158-b2af0fa4 |  |
| 1 | 9 | 1000 at once | the command | accepted | 0.248 ms | r-20261224T211203-1d0ce35e |  |
| 1 | 10 | 2000 at once | the command | accepted | 0.804 ms | r-20261224T211248-07723dc7 |  |
| 1 | 11 | 10 at once | the command | accepted | 0.077 ms | r-20261224T211507-f05d4911 |  |
| 2 | 12 | one | the command | accepted | 0.105 ms | r-20261224T211514-217589b2 |  |
| 2 | 13 | 2000 at once | the command | accepted | 0.695 ms | r-20261224T211519-65af4252 |  |
| 2 | 14 | 500 at once | the command | accepted | 0.155 ms | r-20261224T211739-3980c49d |  |
| 2 | 15 | 100 at once | the command | accepted | 0.081 ms | r-20261224T211757-8864e657 |  |
| 2 | 16 | 1000 at once | the command | accepted | 0.258 ms | r-20261224T211806-6de2b1f5 |  |
| 2 | 17 | 10 at once | the command | accepted | 0.084 ms | r-20261224T211850-950aa8f8 |  |
| 3 | 18 | 2000 at once | the command | accepted | 0.739 ms | r-20261224T211857-1f75ec17 |  |
| 3 | 19 | 10 at once | the command | accepted | 0.081 ms | r-20261224T212117-f4d3c8f0 |  |
| 3 | 20 | 100 at once | the command | accepted | 0.089 ms | r-20261224T212124-9cf27b05 |  |
| 3 | 21 | 1000 at once | the command | accepted | 0.256 ms | r-20261224T212132-871270c1 |  |
| 3 | 22 | 500 at once | the command | accepted | 0.143 ms | r-20261224T212217-dae91c47 |  |
| 3 | 23 | one | the command | accepted | 0.103 ms | r-20261224T212236-0c9e259a |  |
| 4 | 24 | 100 at once | the command | accepted | 0.081 ms | r-20261224T212241-750698dc |  |
| 4 | 25 | 2000 at once | the command | accepted | 0.691 ms | r-20261224T212249-da0987f0 |  |
| 4 | 26 | one | the command | accepted | 0.107 ms | r-20261224T212510-5f0864f0 |  |
| 4 | 27 | 1000 at once | the command | accepted | 0.257 ms | r-20261224T212516-e819915e |  |
| 4 | 28 | 500 at once | the command | accepted | 0.151 ms | r-20261224T212600-7de9f729 |  |
| 4 | 29 | 10 at once | the command | accepted | 0.079 ms | r-20261224T212619-309326ae |  |
| 5 | 30 | 100 at once | the command | accepted | 0.08 ms | r-20261224T212626-88f60e53 |  |
| 5 | 31 | 500 at once | the command | accepted | 0.16 ms | r-20261224T212634-b6984a71 |  |
| 5 | 32 | 10 at once | the command | accepted | 0.078 ms | r-20261224T212653-3eccfd2b |  |
| 5 | 33 | 2000 at once | the command | accepted | 0.831 ms | r-20261224T212700-6b3283d1 |  |
| 5 | 34 | 1000 at once | the command | accepted | 0.283 ms | r-20261224T212920-f8af8adb |  |
| 5 | 35 | one | the command | accepted | 0.119 ms | r-20261224T213005-2751597f |  |
| 6 | 36 | one | the command | accepted | 0.103 ms | r-20261224T213010-7a43a64b |  |
| 6 | 37 | 1000 at once | the command | accepted | 0.266 ms | r-20261224T213016-234fe1f8 |  |
| 6 | 38 | 500 at once | the command | accepted | 0.151 ms | r-20261224T213101-63334f75 |  |
| 6 | 39 | 100 at once | the command | accepted | 0.087 ms | r-20261224T213119-01b20afb |  |
| 6 | 40 | 2000 at once | the command | accepted | 0.716 ms | r-20261224T213127-4de1c587 |  |
| 6 | 41 | 10 at once | the command | accepted | 0.076 ms | r-20261224T213347-83df806b |  |
| 7 | 42 | 100 at once | the command | accepted | 0.095 ms | r-20261224T213354-335b8350 |  |
| 7 | 43 | 2000 at once | the command | accepted | 0.685 ms | r-20261224T213402-421bf9e5 |  |
| 7 | 44 | 500 at once | the command | accepted | 0.152 ms | r-20261224T213621-be272edc |  |
| 7 | 45 | 1000 at once | the command | accepted | 0.281 ms | r-20261224T213640-6eafb9f5 |  |
| 7 | 46 | one | the command | accepted | 0.131 ms | r-20261224T213725-ff943035 |  |
| 7 | 47 | 10 at once | the command | accepted | 0.087 ms | r-20261224T213730-7dd7539b |  |

