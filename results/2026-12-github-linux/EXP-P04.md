## EXP-P04: Being sure that something is written, and doing several things at once on the disk

Expected: To wait until the disk says that it has it should take many times longer than to write. With eight threads each one should wait longer, and all of them together should get more done.

### write and be sure: reject

- yes: 10 blocks have runs that count
- not sure: accepted: 10 of 10 against 10 of 10 of the baseline. The difference is 0.0% (from -39.9% to 39.9%, at 99.0%), and it may be 5.0% worse. To show that takes about 127 runs of each arm, if both are equally good
- NO: \`latency\_ms\_p50\` is 0.99x (from 0.98x to 1.01x, at 99.0%) as good, which improves it by -1.0% (from -2.0% to 1.0%, at 99.0%). More than 5.0% was asked

### write, eight at once: reject

- yes: 10 blocks have runs that count
- not sure: accepted: 10 of 10 against 10 of 10 of the baseline. The difference is 0.0% (from -39.9% to 39.9%, at 99.0%), and it may be 5.0% worse. To show that takes about 127 runs of each arm, if both are equally good
- NO: \`latency\_ms\_p50\` is 0.88x (from 0.83x to 0.90x, at 99.0%) as good, which improves it by -14.0% (from -21.0% to -11.4%, at 99.0%). More than 5.0% was asked

### write and be sure, eight at once: reject

- yes: 10 blocks have runs that count
- not sure: accepted: 10 of 10 against 10 of 10 of the baseline. The difference is 0.0% (from -39.9% to 39.9%, at 99.0%), and it may be 5.0% worse. To show that takes about 127 runs of each arm, if both are equally good
- NO: \`latency\_ms\_p50\` is 0.82x (from 0.78x to 0.87x, at 99.0%) as good, which improves it by -22.5% (from -28.4% to -14.9%, at 99.0%). More than 5.0% was asked

### read: reject

- yes: 10 blocks have runs that count
- not sure: accepted: 10 of 10 against 10 of 10 of the baseline. The difference is 0.0% (from -39.9% to 39.9%, at 99.0%), and it may be 5.0% worse. To show that takes about 127 runs of each arm, if both are equally good
- NO: \`latency\_ms\_p50\` is 0.45x (from 0.45x to 0.46x, at 99.0%) as good, which improves it by -120.0% (from -123.5% to -115.2%, at 99.0%). More than 5.0% was asked

### read, eight at once: reject

- yes: 10 blocks have runs that count
- not sure: accepted: 10 of 10 against 10 of 10 of the baseline. The difference is 0.0% (from -39.9% to 39.9%, at 99.0%), and it may be 5.0% worse. To show that takes about 127 runs of each arm, if both are equally good
- NO: \`latency\_ms\_p50\` is 0.45x (from 0.45x to 0.46x, at 99.0%) as good, which improves it by -119.9% (from -123.3% to -117.6%, at 99.0%). More than 5.0% was asked

- there are 5 candidates, so each interval is at 99.00% for all of them together to be at 95%

### Arms, by latency\_ms\_p50

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| write | baseline | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 0.057 ms \[0.057 ms to 0.058 ms\] | 10 of 20 runs | 10 of 100 runs | 0 |
| write and be sure | candidate | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 0.058 ms \[0.057 ms to 0.058 ms\] | 10 of 20 runs | 10 of 100 runs | 0 |
| write, eight at once | candidate | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 0.065 ms \[0.064 ms to 0.068 ms\] | 10 of 20 runs | 10 of 100 runs | 0 |
| write and be sure, eight at once | candidate | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 0.07 ms \[0.067 ms to 0.073 ms\] | 10 of 20 runs | 10 of 100 runs | 0 |
| read | candidate | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 0.126 ms \[0.124 ms to 0.127 ms\] | 10 of 20 runs | 10 of 100 runs | 0 |
| read, eight at once | candidate | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 0.126 ms \[0.126 ms to 0.127 ms\] | 10 of 20 runs | 10 of 100 runs | 0 |

### How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| write | 0.056 ms | 0.058 ms | 0.001 ms | 0 ms | unknown | unknown | unknown | \~12/h | 10 accepted |
| write and be sure | 0.057 ms | 0.059 ms | 0.001 ms | 0 ms | unknown | unknown | unknown | \~12/h | 10 accepted |
| write, eight at once | 0.064 ms | 0.07 ms | 0.003 ms | 0.001 ms | unknown | unknown | unknown | \~12/h | 10 accepted |
| write and be sure, eight at once | 0.066 ms | 0.075 ms | 0.004 ms | 0.002 ms | unknown | unknown | unknown | \~12/h | 10 accepted |
| read | 0.123 ms | 0.128 ms | 0.002 ms | 0.001 ms | unknown | unknown | unknown | \~12/h | 10 accepted |
| read, eight at once | 0.124 ms | 0.128 ms | 0.001 ms | 0.001 ms | unknown | unknown | unknown | \~12/h | 10 accepted |

### write and be sure against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 10 of 10 | 10 of 10 | 0.057 ms | 0.058 ms | 0.99x \[0.98x to 1.01x\] |  |
| all, geometric mean | 10 of 10 | 10 of 10 |  |  | 0.99x \[0.98x to 1.01x\] |  |

### write, eight at once against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 10 of 10 | 10 of 10 | 0.057 ms | 0.065 ms | 0.88x \[0.83x to 0.90x\] |  |
| all, geometric mean | 10 of 10 | 10 of 10 |  |  | 0.88x \[0.83x to 0.90x\] |  |

### write and be sure, eight at once against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 10 of 10 | 10 of 10 | 0.057 ms | 0.07 ms | 0.82x \[0.78x to 0.87x\] |  |
| all, geometric mean | 10 of 10 | 10 of 10 |  |  | 0.82x \[0.78x to 0.87x\] |  |

### read against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 10 of 10 | 10 of 10 | 0.057 ms | 0.126 ms | 0.45x \[0.45x to 0.46x\] |  |
| all, geometric mean | 10 of 10 | 10 of 10 |  |  | 0.45x \[0.45x to 0.46x\] |  |

### read, eight at once against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 10 of 10 | 10 of 10 | 0.057 ms | 0.126 ms | 0.45x \[0.45x to 0.46x\] |  |
| all, geometric mean | 10 of 10 | 10 of 10 |  |  | 0.45x \[0.45x to 0.46x\] |  |

### Other metrics: medians of accepted runs

| metric | write | write and be sure | write, eight at once | write and be sure, eight at once | read | read, eight at once |
|---|---:|---:|---:|---:|---:|---:|
| bytes\_per\_s | 59,875,466/s | 48,717,040/s | 100,178,528/s | 88,864,821/s | 28,795,957/s | 126,956,148/s |
| cpu\_ratio | 3.3% | 2.5% | 2.3% | 2.6% | 3.2% | 2.8% |
| latency\_ms\_p95 | 0.082 ms | 0.145 ms | 1.58 ms | 1.53 ms | 0.157 ms | 0.177 ms |
| latency\_ms\_p99 | 0.11 ms | 0.194 ms | 1.63 ms | 1.66 ms | 0.353 ms | 0.382 ms |
| memory\_used\_bytes | 1.01 GiB | 1.02 GiB | 1.02 GiB | 1.02 GiB | 1.02 GiB | 1.02 GiB |
| operations\_per\_s | 14,618/s | 11,894/s | 24,458/s | 21,696/s | 7,030/s | 30,995/s |
| swap\_used\_bytes | 0 B | 0 B | 0 B | 0 B | 0 B | 0 B |

### Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 0 | write and be sure, eight at once | the command | accepted | 0.066 ms | r-20261224T204523-83e7e00d |  |
| 0 | 1 | read, eight at once | the command | accepted | 0.127 ms | r-20261224T204529-59fe6bef |  |
| 0 | 2 | write and be sure | the command | accepted | 0.058 ms | r-20261224T204536-0068eab9 |  |
| 0 | 3 | write, eight at once | the command | accepted | 0.065 ms | r-20261224T204542-15f79501 |  |
| 0 | 4 | read | the command | accepted | 0.128 ms | r-20261224T204548-d201f93d |  |
| 0 | 5 | write | the command | accepted | 0.056 ms | r-20261224T204553-adee445e |  |
| 1 | 6 | write and be sure, eight at once | the command | accepted | 0.068 ms | r-20261224T204559-8a627cb3 |  |
| 1 | 7 | write, eight at once | the command | accepted | 0.066 ms | r-20261224T204605-31dbf2fa |  |
| 1 | 8 | write | the command | accepted | 0.057 ms | r-20261224T204610-6c2f7df3 |  |
| 1 | 9 | read | the command | accepted | 0.128 ms | r-20261224T204616-b6995c91 |  |
| 1 | 10 | read, eight at once | the command | accepted | 0.127 ms | r-20261224T204622-8ac5cff7 |  |
| 1 | 11 | write and be sure | the command | accepted | 0.058 ms | r-20261224T204629-9d55e241 |  |
| 2 | 12 | write | the command | accepted | 0.058 ms | r-20261224T204635-eeae961e |  |
| 2 | 13 | read, eight at once | the command | accepted | 0.126 ms | r-20261224T204641-89234f8d |  |
| 2 | 14 | write and be sure, eight at once | the command | accepted | 0.07 ms | r-20261224T204646-0ded3eea |  |
| 2 | 15 | write, eight at once | the command | accepted | 0.07 ms | r-20261224T204652-3a1e563f |  |
| 2 | 16 | read | the command | accepted | 0.127 ms | r-20261224T204658-156d6065 |  |
| 2 | 17 | write and be sure | the command | accepted | 0.059 ms | r-20261224T204703-0602e438 |  |
| 3 | 18 | read, eight at once | the command | accepted | 0.124 ms | r-20261224T204709-a29ba101 |  |
| 3 | 19 | write and be sure | the command | accepted | 0.057 ms | r-20261224T204714-03480d43 |  |
| 3 | 20 | write, eight at once | the command | accepted | 0.064 ms | r-20261224T204720-176c8dd9 |  |
| 3 | 21 | read | the command | accepted | 0.123 ms | r-20261224T204725-03877818 |  |
| 3 | 22 | write and be sure, eight at once | the command | accepted | 0.066 ms | r-20261224T204731-cfa804e1 |  |
| 3 | 23 | write | the command | accepted | 0.058 ms | r-20261224T204736-fe9f13e8 |  |
| 4 | 24 | write, eight at once | the command | accepted | 0.064 ms | r-20261224T204742-80a57685 |  |
| 4 | 25 | read, eight at once | the command | accepted | 0.128 ms | r-20261224T204748-08838d16 |  |
| 4 | 26 | write | the command | accepted | 0.057 ms | r-20261224T204753-58399b4f |  |
| 4 | 27 | read | the command | accepted | 0.125 ms | r-20261224T204759-c6254fef |  |
| 4 | 28 | write and be sure, eight at once | the command | accepted | 0.071 ms | r-20261224T204805-7911b8ac |  |
| 4 | 29 | write and be sure | the command | accepted | 0.058 ms | r-20261224T204810-56148eb6 |  |
| 5 | 30 | write, eight at once | the command | accepted | 0.064 ms | r-20261224T204816-af1822a4 |  |
| 5 | 31 | write and be sure, eight at once | the command | accepted | 0.074 ms | r-20261224T204821-b25de9fb |  |
| 5 | 32 | write and be sure | the command | accepted | 0.058 ms | r-20261224T204827-f58b2e13 |  |
| 5 | 33 | read, eight at once | the command | accepted | 0.127 ms | r-20261224T204833-fcfc8b43 |  |
| 5 | 34 | read | the command | accepted | 0.124 ms | r-20261224T204838-6cdd9dc0 |  |
| 5 | 35 | write | the command | accepted | 0.057 ms | r-20261224T204844-411391a1 |  |
| 6 | 36 | write | the command | accepted | 0.058 ms | r-20261224T204849-a0d97bec |  |
| 6 | 37 | read | the command | accepted | 0.126 ms | r-20261224T204855-9ec3d256 |  |
| 6 | 38 | write and be sure, eight at once | the command | accepted | 0.075 ms | r-20261224T204902-cdb42d96 |  |
| 6 | 39 | write, eight at once | the command | accepted | 0.067 ms | r-20261224T204909-8669ed78 |  |
| 6 | 40 | read, eight at once | the command | accepted | 0.125 ms | r-20261224T204914-3fabd3d8 |  |
| 6 | 41 | write and be sure | the command | accepted | 0.058 ms | r-20261224T204920-646113cd |  |
| 7 | 42 | write, eight at once | the command | accepted | 0.07 ms | r-20261224T204925-29efecf2 |  |
| 7 | 43 | read, eight at once | the command | accepted | 0.126 ms | r-20261224T204931-fe85095b |  |
| 7 | 44 | write and be sure, eight at once | the command | accepted | 0.068 ms | r-20261224T204936-61ba101d |  |
| 7 | 45 | read | the command | accepted | 0.127 ms | r-20261224T204942-c83366e8 |  |
| 7 | 46 | write | the command | accepted | 0.058 ms | r-20261224T204948-05f5372e |  |
| 7 | 47 | write and be sure | the command | accepted | 0.058 ms | r-20261224T204953-ebb5480d |  |
| 8 | 48 | write, eight at once | the command | accepted | 0.067 ms | r-20261224T204959-8060a9ca |  |
| 8 | 49 | write and be sure, eight at once | the command | accepted | 0.073 ms | r-20261224T205005-7528d93a |  |
| 8 | 50 | read | the command | accepted | 0.127 ms | r-20261224T205011-e3ba93f1 |  |
| 8 | 51 | write | the command | accepted | 0.057 ms | r-20261224T205017-fa54fbca |  |
| 8 | 52 | read, eight at once | the command | accepted | 0.126 ms | r-20261224T205022-cdb067b9 |  |
| 8 | 53 | write and be sure | the command | accepted | 0.057 ms | r-20261224T205028-e1ea9b26 |  |
| 9 | 54 | write, eight at once | the command | accepted | 0.065 ms | r-20261224T205033-667f5bcc |  |
| 9 | 55 | write and be sure, eight at once | the command | accepted | 0.072 ms | r-20261224T205039-343d4ef8 |  |
| 9 | 56 | read, eight at once | the command | accepted | 0.126 ms | r-20261224T205045-500ed84b |  |
| 9 | 57 | write | the command | accepted | 0.058 ms | r-20261224T205051-68db41e2 |  |
| 9 | 58 | read | the command | accepted | 0.124 ms | r-20261224T205057-5b7ccce5 |  |
| 9 | 59 | write and be sure | the command | accepted | 0.057 ms | r-20261224T205102-b65d8528 |  |

