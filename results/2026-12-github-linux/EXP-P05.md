## EXP-P05: A copy of a repository, on a volume that can share blocks

Expected: A clone of files writes no data, so it should take less than a copy and hardly any room. A worktree writes the files again and has what Git needs. With only one folder it is less of everything.

### clone of files: not enough to tell

- yes: 10 blocks have runs that count
- not sure: accepted: 10 of 10 against 10 of 10 of the baseline. The difference is 0.0% (from -36.4% to 36.4%, at 98.3%), and it may be 5.0% worse. To show that takes about 109 runs of each arm, if both are equally good
- yes: \`wall\_ms\` is 1.22x (from 1.19x to 1.25x, at 98.3%) as good, which improves it by 18.1% (from 16.2% to 19.9%, at 98.3%). More than 5.0% was asked

### worktree: not enough to tell

- yes: 10 blocks have runs that count
- not sure: accepted: 10 of 10 against 10 of 10 of the baseline. The difference is 0.0% (from -36.4% to 36.4%, at 98.3%), and it may be 5.0% worse. To show that takes about 109 runs of each arm, if both are equally good
- not sure: \`wall\_ms\` is 1.05x (from 1.03x to 1.08x, at 98.3%) as good, which improves it by 5.1% (from 3.1% to 7.8%, at 98.3%). More than 5.0% was asked. If it is really that much better, about 15041 blocks show it, 4 times of 5. More blocks than were written down are another experiment

### worktree with one folder: not enough to tell

- yes: 10 blocks have runs that count
- not sure: accepted: 10 of 10 against 10 of 10 of the baseline. The difference is 0.0% (from -36.4% to 36.4%, at 98.3%), and it may be 5.0% worse. To show that takes about 109 runs of each arm, if both are equally good
- yes: \`wall\_ms\` is 1.65x (from 1.59x to 1.67x, at 98.3%) as good, which improves it by 39.2% (from 37.0% to 40.1%, at 98.3%). More than 5.0% was asked

- there are 3 candidates, so each interval is at 98.33% for all of them together to be at 95%

### Arms, by wall\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| copy | baseline | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 212 ms \[208 ms to 213 ms\] | 10 of 20 runs | 10 of 100 runs | 0 |
| clone of files | candidate | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 173 ms \[170 ms to 174 ms\] | 10 of 20 runs | 10 of 100 runs | 0 |
| worktree | candidate | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 201 ms \[197 ms to 201 ms\] | 10 of 20 runs | 10 of 100 runs | 0 |
| worktree with one folder | candidate | 10 of 10 | 100% \[72.2% to 100%\] | 10 | 129 ms \[127 ms to 132 ms\] | 10 of 20 runs | 10 of 100 runs | 0 |

### How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| copy | 206 ms | 216 ms | 4.15 ms | 2.57 ms | unknown | unknown | unknown | \~17,061/h | 10 accepted |
| clone of files | 168 ms | 176 ms | 3.26 ms | 1.06 ms | unknown | unknown | unknown | \~20,835/h | 10 accepted |
| worktree | 196 ms | 204 ms | 3.31 ms | 1.56 ms | unknown | unknown | unknown | \~18,022/h | 10 accepted |
| worktree with one folder | 127 ms | 135 ms | 3.34 ms | 1.71 ms | unknown | unknown | unknown | \~27,774/h | 10 accepted |

### clone of files against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 10 of 10 | 10 of 10 | 212 ms | 173 ms | 1.22x \[1.19x to 1.25x\] |  |
| all, geometric mean | 10 of 10 | 10 of 10 |  |  | 1.22x \[1.19x to 1.25x\] |  |

### worktree against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 10 of 10 | 10 of 10 | 212 ms | 201 ms | 1.05x \[1.03x to 1.08x\] |  |
| all, geometric mean | 10 of 10 | 10 of 10 |  |  | 1.05x \[1.03x to 1.08x\] |  |

### worktree with one folder against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 10 of 10 | 10 of 10 | 212 ms | 129 ms | 1.65x \[1.59x to 1.67x\] |  |
| all, geometric mean | 10 of 10 | 10 of 10 |  |  | 1.65x \[1.59x to 1.67x\] |  |

### Other metrics: medians of accepted runs

| metric | copy | clone of files | worktree | worktree with one folder |
|---|---:|---:|---:|---:|
| cpu\_ratio | 25.3% | 25.1% | 25.6% | 25.6% |
| files | 3,071 | 3,071 | 3,047 | 2,224 |
| memory\_used\_bytes | 1.04 GiB | 1.07 GiB | 1.04 GiB | 1.06 GiB |
| new\_bytes | 30.7 MiB | 8.11 MiB | 25.6 MiB | 13.1 MiB |
| remove\_ms | 118 ms | 110 ms | 131 ms | 102 ms |
| status\_ms | unknown | unknown | 98.7 ms | 65.7 ms |
| swap\_used\_bytes | 0 B | 0 B | 0 B | 0 B |

### Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 4 | worktree with one folder | the command | accepted | 127 ms | r-20261224T205118-60b57e3d |  |
| 0 | 5 | clone of files | the command | accepted | 173 ms | r-20261224T205120-adad9cc8 |  |
| 0 | 6 | worktree | the command | accepted | 201 ms | r-20261224T205122-69f60b5e |  |
| 0 | 7 | copy | the command | accepted | 213 ms | r-20261224T205125-dd970471 |  |
| 1 | 8 | worktree | the command | accepted | 201 ms | r-20261224T205127-374d2e8c |  |
| 1 | 9 | copy | the command | accepted | 210 ms | r-20261224T205130-d9c40ca2 |  |
| 1 | 10 | worktree with one folder | the command | accepted | 130 ms | r-20261224T205132-a869132a |  |
| 1 | 11 | clone of files | the command | accepted | 168 ms | r-20261224T205134-b67ec133 |  |
| 2 | 12 | worktree with one folder | the command | accepted | 129 ms | r-20261224T205137-2f2974ef |  |
| 2 | 13 | clone of files | the command | accepted | 173 ms | r-20261224T205139-b11422f8 |  |
| 2 | 14 | worktree | the command | accepted | 196 ms | r-20261224T205141-3466373c |  |
| 2 | 15 | copy | the command | accepted | 215 ms | r-20261224T205143-48caa4b9 |  |
| 3 | 16 | worktree with one folder | the command | accepted | 135 ms | r-20261224T205146-2067b19f |  |
| 3 | 17 | clone of files | the command | accepted | 174 ms | r-20261224T205148-f424f7be |  |
| 3 | 18 | worktree | the command | accepted | 201 ms | r-20261224T205150-510c36cc |  |
| 3 | 19 | copy | the command | accepted | 207 ms | r-20261224T205153-3d9144b2 |  |
| 4 | 20 | copy | the command | accepted | 212 ms | r-20261224T205155-fa4209f7 |  |
| 4 | 21 | worktree | the command | accepted | 198 ms | r-20261224T205158-be303099 |  |
| 4 | 22 | worktree with one folder | the command | accepted | 128 ms | r-20261224T205200-374e1050 |  |
| 4 | 23 | clone of files | the command | accepted | 174 ms | r-20261224T205202-b6950cb2 |  |
| 5 | 24 | clone of files | the command | accepted | 170 ms | r-20261224T205204-ce8ac500 |  |
| 5 | 25 | worktree with one folder | the command | accepted | 133 ms | r-20261224T205207-692ecbce |  |
| 5 | 26 | worktree | the command | accepted | 196 ms | r-20261224T205209-f62bd62e |  |
| 5 | 27 | copy | the command | accepted | 216 ms | r-20261224T205211-5ff159e9 |  |
| 6 | 28 | worktree | the command | accepted | 201 ms | r-20261224T205214-100ef917 |  |
| 6 | 29 | worktree with one folder | the command | accepted | 128 ms | r-20261224T205216-0f94c831 |  |
| 6 | 30 | copy | the command | accepted | 212 ms | r-20261224T205218-09afe626 |  |
| 6 | 31 | clone of files | the command | accepted | 176 ms | r-20261224T205220-7698d046 |  |
| 7 | 32 | clone of files | the command | accepted | 174 ms | r-20261224T205223-be9bd5cb |  |
| 7 | 33 | worktree | the command | accepted | 198 ms | r-20261224T205225-3f56e9d4 |  |
| 7 | 34 | worktree with one folder | the command | accepted | 131 ms | r-20261224T205227-4e3b056d |  |
| 7 | 35 | copy | the command | accepted | 212 ms | r-20261224T205230-a642fbfd |  |
| 8 | 36 | worktree | the command | accepted | 204 ms | r-20261224T205232-2105f5c5 |  |
| 8 | 37 | worktree with one folder | the command | accepted | 127 ms | r-20261224T205234-4c7c8564 |  |
| 8 | 38 | clone of files | the command | accepted | 170 ms | r-20261224T205236-bb3cf065 |  |
| 8 | 39 | copy | the command | accepted | 206 ms | r-20261224T205239-aa435e7a |  |
| 9 | 40 | worktree with one folder | the command | accepted | 128 ms | r-20261224T205241-a916a94d |  |
| 9 | 41 | copy | the command | accepted | 208 ms | r-20261224T205243-bf8f3d41 |  |
| 9 | 42 | worktree | the command | accepted | 201 ms | r-20261224T205246-8428395c |  |
| 9 | 43 | clone of files | the command | accepted | 173 ms | r-20261224T205248-6b986324 |  |

