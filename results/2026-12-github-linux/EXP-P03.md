## EXP-P03: More and more terminals at once

Expected: A session writes little, so a computer should have room for tens of them before what one writes comes late.

### 10 at once: not enough to tell

- yes: 8 blocks have runs that count
- not sure: accepted: 8 of 8 against 8 of 8 of the baseline. The difference is 0.0% (from -45.3% to 45.3%, at 99.0%), and it may be 5.0% worse. To show that takes about 127 runs of each arm, if both are equally good
- yes: \`round\_trip\_ms\_p50\` is 1.56x (from 1.24x to 1.80x, at 99.0%) as good, which improves it by 35.8% (from 19.3% to 44.4%, at 99.0%). More than 5.0% was asked

### 100 at once: not enough to tell

- yes: 8 blocks have runs that count
- not sure: accepted: 8 of 8 against 8 of 8 of the baseline. The difference is 0.0% (from -45.3% to 45.3%, at 99.0%), and it may be 5.0% worse. To show that takes about 127 runs of each arm, if both are equally good
- yes: \`round\_trip\_ms\_p50\` is 1.90x (from 1.51x to 2.21x, at 99.0%) as good, which improves it by 47.5% (from 33.7% to 54.7%, at 99.0%). More than 5.0% was asked

### 500 at once: not enough to tell

- yes: 8 blocks have runs that count
- not sure: accepted: 8 of 8 against 8 of 8 of the baseline. The difference is 0.0% (from -45.3% to 45.3%, at 99.0%), and it may be 5.0% worse. To show that takes about 127 runs of each arm, if both are equally good
- not sure: \`round\_trip\_ms\_p50\` is 1.05x (from 0.82x to 1.18x, at 99.0%) as good, which improves it by 4.7% (from -21.3% to 15.0%, at 99.0%). More than 5.0% was asked. What was seen is no better than what was asked, so no number of blocks can be said

### 1000 at once: reject

- yes: 8 blocks have runs that count
- not sure: accepted: 8 of 8 against 8 of 8 of the baseline. The difference is 0.0% (from -45.3% to 45.3%, at 99.0%), and it may be 5.0% worse. To show that takes about 127 runs of each arm, if both are equally good
- NO: \`round\_trip\_ms\_p50\` is 0.57x (from 0.45x to 0.62x, at 99.0%) as good, which improves it by -74.6% (from -123.6% to -61.2%, at 99.0%). More than 5.0% was asked

### 2000 at once: reject

- yes: 8 blocks have runs that count
- not sure: accepted: 8 of 8 against 8 of 8 of the baseline. The difference is 0.0% (from -45.3% to 45.3%, at 99.0%), and it may be 5.0% worse. To show that takes about 127 runs of each arm, if both are equally good
- NO: \`round\_trip\_ms\_p50\` is 0.21x (from 0.17x to 0.23x, at 99.0%) as good, which improves it by -373.5% (from -482.0% to -333.4%, at 99.0%). More than 5.0% was asked

- there are 5 candidates, so each interval is at 99.00% for all of them together to be at 95%

### Arms, by round\_trip\_ms\_p50

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| one | baseline | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 0.117 ms \[0.097 ms to 0.126 ms\] | 8 of 20 runs | 8 of 100 runs | 0 |
| 10 at once | candidate | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 0.075 ms \[0.071 ms to 0.085 ms\] | 8 of 20 runs | 8 of 100 runs | 0 |
| 100 at once | candidate | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 0.061 ms \[0.06 ms to 0.066 ms\] | 8 of 20 runs | 8 of 100 runs | 0 |
| 500 at once | candidate | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 0.112 ms \[0.11 ms to 0.123 ms\] | 8 of 20 runs | 8 of 100 runs | 0 |
| 1000 at once | candidate | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 0.204 ms \[0.196 ms to 0.217 ms\] | 8 of 20 runs | 8 of 100 runs | 0 |
| 2000 at once | candidate | 8 of 8 | 100% \[67.6% to 100%\] | 8 | 0.554 ms \[0.541 ms to 0.578 ms\] | 8 of 20 runs | 8 of 100 runs | 0 |

### How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| one | 0.09 ms | 0.133 ms | 0.016 ms | 0.008 ms | unknown | unknown | unknown | \~12/h | 8 accepted |
| 10 at once | 0.07 ms | 0.087 ms | 0.004 ms | 0.003 ms | unknown | unknown | unknown | \~12/h | 8 accepted |
| 100 at once | 0.057 ms | 0.067 ms | 0.004 ms | 0.001 ms | unknown | unknown | unknown | \~12/h | 8 accepted |
| 500 at once | 0.109 ms | 0.127 ms | 0.009 ms | 0.002 ms | unknown | unknown | unknown | \~12/h | 8 accepted |
| 1000 at once | 0.187 ms | 0.218 ms | 0.013 ms | 0.007 ms | unknown | unknown | unknown | \~12/h | 8 accepted |
| 2000 at once | 0.535 ms | 0.622 ms | 0.036 ms | 0.016 ms | unknown | unknown | unknown | \~12/h | 8 accepted |

### 10 at once against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 8 of 8 | 8 of 8 | 0.117 ms | 0.075 ms | 1.56x \[1.24x to 1.80x\] |  |
| all, geometric mean | 8 of 8 | 8 of 8 |  |  | 1.56x \[1.24x to 1.80x\] |  |

### 100 at once against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 8 of 8 | 8 of 8 | 0.117 ms | 0.061 ms | 1.90x \[1.51x to 2.21x\] |  |
| all, geometric mean | 8 of 8 | 8 of 8 |  |  | 1.90x \[1.51x to 2.21x\] |  |

### 500 at once against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 8 of 8 | 8 of 8 | 0.117 ms | 0.112 ms | 1.05x \[0.82x to 1.18x\] |  |
| all, geometric mean | 8 of 8 | 8 of 8 |  |  | 1.05x \[0.82x to 1.18x\] |  |

### 1000 at once against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 8 of 8 | 8 of 8 | 0.117 ms | 0.204 ms | 0.57x \[0.45x to 0.62x\] |  |
| all, geometric mean | 8 of 8 | 8 of 8 |  |  | 0.57x \[0.45x to 0.62x\] |  |

### 2000 at once against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 8 of 8 | 8 of 8 | 0.117 ms | 0.554 ms | 0.21x \[0.17x to 0.23x\] |  |
| all, geometric mean | 8 of 8 | 8 of 8 |  |  | 0.21x \[0.17x to 0.23x\] |  |

### Other metrics: medians of accepted runs

| metric | one | 10 at once | 100 at once | 500 at once | 1000 at once | 2000 at once |
|---|---:|---:|---:|---:|---:|---:|
| cpu\_ratio | 0% | 0.1% | 1.1% | 12% | 32.6% | 65.7% |
| late\_ms\_p95 | 0.45 ms | 0.172 ms | 0.151 ms | 0.23 ms | 0.416 ms | 0.591 ms |
| memory\_used\_bytes | 1.01 GiB | 1.01 GiB | 1.06 GiB | 1.47 GiB | 1.99 GiB | 3.1 GiB |
| programs\_memory\_bytes | 4.13 MiB | 42.5 MiB | 425 MiB | 2.08 GiB | 4.15 GiB | 8.3 GiB |
| ready\_ms | 1.78 ms | 9.99 ms | 152 ms | 1.55 s | 5.47 s | 20.2 s |
| start\_ms | 0.884 ms | 9.8 ms | 151 ms | 1.55 s | 5.47 s | 20.2 s |
| swap\_used\_bytes | 0 B | 0 B | 0 B | 0 B | 0 B | 0 B |

### Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 0 | 500 at once | the command | accepted | 0.11 ms | r-20261224T201234-51ae1986 |  |
| 0 | 1 | 2000 at once | the command | accepted | 0.565 ms | r-20261224T201254-310ae544 |  |
| 0 | 2 | 10 at once | the command | accepted | 0.074 ms | r-20261224T201530-8300fb12 |  |
| 0 | 3 | 100 at once | the command | accepted | 0.063 ms | r-20261224T201537-ecde1b81 |  |
| 0 | 4 | 1000 at once | the command | accepted | 0.208 ms | r-20261224T201545-5cad9537 |  |
| 0 | 5 | one | the command | accepted | 0.126 ms | r-20261224T201634-2ad5bcf1 |  |
| 1 | 6 | 500 at once | the command | accepted | 0.109 ms | r-20261224T201640-67e312fe |  |
| 1 | 7 | 100 at once | the command | accepted | 0.062 ms | r-20261224T201659-2824d6d7 |  |
| 1 | 8 | one | the command | accepted | 0.09 ms | r-20261224T201707-38aacadc |  |
| 1 | 9 | 1000 at once | the command | accepted | 0.209 ms | r-20261224T201713-ff4d5c06 |  |
| 1 | 10 | 2000 at once | the command | accepted | 0.544 ms | r-20261224T201801-cf9f510f |  |
| 1 | 11 | 10 at once | the command | accepted | 0.075 ms | r-20261224T202039-028e8a85 |  |
| 2 | 12 | one | the command | accepted | 0.118 ms | r-20261224T202046-d6731aeb |  |
| 2 | 13 | 2000 at once | the command | accepted | 0.577 ms | r-20261224T202051-459d6fd1 |  |
| 2 | 14 | 500 at once | the command | accepted | 0.127 ms | r-20261224T202332-6aa02639 |  |
| 2 | 15 | 100 at once | the command | accepted | 0.061 ms | r-20261224T202351-87f87227 |  |
| 2 | 16 | 1000 at once | the command | accepted | 0.187 ms | r-20261224T202400-5687488c |  |
| 2 | 17 | 10 at once | the command | accepted | 0.071 ms | r-20261224T202447-c9b5949e |  |
| 3 | 18 | 2000 at once | the command | accepted | 0.542 ms | r-20261224T202453-cf92b520 |  |
| 3 | 19 | 10 at once | the command | accepted | 0.075 ms | r-20261224T202729-b387ac95 |  |
| 3 | 20 | 100 at once | the command | accepted | 0.06 ms | r-20261224T202736-2ea9f162 |  |
| 3 | 21 | 1000 at once | the command | accepted | 0.199 ms | r-20261224T202744-ddd76f49 |  |
| 3 | 22 | 500 at once | the command | accepted | 0.118 ms | r-20261224T202832-ab8cf37b |  |
| 3 | 23 | one | the command | accepted | 0.097 ms | r-20261224T202851-318986cf |  |
| 4 | 24 | 100 at once | the command | accepted | 0.06 ms | r-20261224T202857-4d86e02c |  |
| 4 | 25 | 2000 at once | the command | accepted | 0.535 ms | r-20261224T202905-88958635 |  |
| 4 | 26 | one | the command | accepted | 0.124 ms | r-20261224T203136-de4d7b81 |  |
| 4 | 27 | 1000 at once | the command | accepted | 0.2 ms | r-20261224T203142-e13b2226 |  |
| 4 | 28 | 500 at once | the command | accepted | 0.11 ms | r-20261224T203233-7bc66a19 |  |
| 4 | 29 | 10 at once | the command | accepted | 0.087 ms | r-20261224T203253-b029c0c7 |  |
| 5 | 30 | 100 at once | the command | accepted | 0.067 ms | r-20261224T203300-b92a527a |  |
| 5 | 31 | 500 at once | the command | accepted | 0.123 ms | r-20261224T203308-93a6b51a |  |
| 5 | 32 | 10 at once | the command | accepted | 0.085 ms | r-20261224T203329-246b9edc |  |
| 5 | 33 | 2000 at once | the command | accepted | 0.622 ms | r-20261224T203335-4b5a6377 |  |
| 5 | 34 | 1000 at once | the command | accepted | 0.196 ms | r-20261224T203622-ad6e6af0 |  |
| 5 | 35 | one | the command | accepted | 0.116 ms | r-20261224T203715-b1617ecc |  |
| 6 | 36 | one | the command | accepted | 0.133 ms | r-20261224T203721-7e0957b0 |  |
| 6 | 37 | 1000 at once | the command | accepted | 0.217 ms | r-20261224T203726-5ae46e8b |  |
| 6 | 38 | 500 at once | the command | accepted | 0.11 ms | r-20261224T203817-8f66f800 |  |
| 6 | 39 | 100 at once | the command | accepted | 0.057 ms | r-20261224T203837-1aecc616 |  |
| 6 | 40 | 2000 at once | the command | accepted | 0.578 ms | r-20261224T203845-56fcf6e5 |  |
| 6 | 41 | 10 at once | the command | accepted | 0.07 ms | r-20261224T204124-9cc75f25 |  |
| 7 | 42 | 100 at once | the command | accepted | 0.066 ms | r-20261224T204130-1d47c5ae |  |
| 7 | 43 | 2000 at once | the command | accepted | 0.541 ms | r-20261224T204138-2a702713 |  |
| 7 | 44 | 500 at once | the command | accepted | 0.113 ms | r-20261224T204405-7ab411a0 |  |
| 7 | 45 | 1000 at once | the command | accepted | 0.218 ms | r-20261224T204424-e2237eca |  |
| 7 | 46 | one | the command | accepted | 0.113 ms | r-20261224T204511-a8e0e489 |  |
| 7 | 47 | 10 at once | the command | accepted | 0.075 ms | r-20261224T204516-71d8441b |  |

