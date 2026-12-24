## EXP-P18: A server of MCP as it is, the same one well configured, and one written again in Rust

Expected: Most of what a session waits for is the start of Python, and the questions take little. Sharing the server that there is takes most of that away without writing anything, so the one in Rust gains little more.

### the original, shared through the proxy: not enough to tell

- yes: 20 blocks have runs that count
- not sure: accepted: 20 of 20 against 20 of 20 of the baseline. The difference is 0.0% (from -20.1% to 20.1%, at 97.5%), and it may be 5.0% worse. To show that takes about 96 runs of each arm, if both are equally good
- yes: \`round\_ms\` is 4.68x (from 4.60x to 4.73x, at 97.5%) as good, which improves it by 78.6% (from 78.3% to 78.9%, at 97.5%). More than 5.0% was asked

### written again in Rust, for each session: not enough to tell

- yes: 20 blocks have runs that count
- not sure: accepted: 20 of 20 against 20 of 20 of the baseline. The difference is 0.0% (from -20.1% to 20.1%, at 97.5%), and it may be 5.0% worse. To show that takes about 96 runs of each arm, if both are equally good
- yes: \`round\_ms\` is 6.69x (from 6.56x to 6.81x, at 97.5%) as good, which improves it by 85.0% (from 84.8% to 85.3%, at 97.5%). More than 5.0% was asked

- there are 2 candidates, so each interval is at 97.50% for all of them together to be at 95%

### Arms, by round\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| the original, for each session | baseline | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 28.1 ms \[28 ms to 28.5 ms\] | 28.8 ms | 20 of 100 runs | 0 |
| the original, shared through the proxy | candidate | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 6 ms \[5.94 ms to 6.12 ms\] | 6.27 ms | 20 of 100 runs | 0 |
| written again in Rust, for each session | candidate | 20 of 20 | 100% \[83.9% to 100%\] | 20 | 4.2 ms \[4.15 ms to 4.29 ms\] | 4.46 ms | 20 of 100 runs | 0 |

### How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| the original, for each session | 27.9 ms | 29.3 ms | 0.518 ms | 0.184 ms | unknown | unknown | unknown | \~12/h | 20 accepted |
| the original, shared through the proxy | 5.89 ms | 6.33 ms | 0.199 ms | 0.099 ms | unknown | unknown | unknown | \~12/h | 20 accepted |
| written again in Rust, for each session | 4.1 ms | 4.48 ms | 0.158 ms | 0.077 ms | unknown | unknown | unknown | \~12/h | 20 accepted |

### the original, shared through the proxy against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 20 of 20 | 20 of 20 | 28.1 ms | 6 ms | 4.68x \[4.60x to 4.73x\] |  |
| all, geometric mean | 20 of 20 | 20 of 20 |  |  | 4.68x \[4.60x to 4.73x\] |  |

### written again in Rust, for each session against the baseline, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| the command | 20 of 20 | 20 of 20 | 28.1 ms | 4.2 ms | 6.69x \[6.56x to 6.81x\] |  |
| all, geometric mean | 20 of 20 | 20 of 20 |  |  | 6.69x \[6.56x to 6.81x\] |  |

### How the machine was

| arm | processors, median | memory, median of the most | swap, median of the most | memory pressure, the worst | heat, the worst | temperature, the most |
|---|---:|---:|---:|---|---|---:|
| the original, for each session | 48% | 1.38 GiB | 0 B | unknown | unknown | unknown |
| the original, shared through the proxy | unknown | unknown | unknown | unknown | unknown | unknown |
| written again in Rust, for each session | unknown | unknown | unknown | unknown | unknown | unknown |

### Other metrics: medians of accepted runs

| metric | the original, for each session | the original, shared through the proxy | written again in Rust, for each session |
|---|---:|---:|---:|
| call\_ms | 0.42 ms | 0.583 ms | 0.266 ms |
| cpu\_ratio | 48% (in 1 of 20) | unknown | unknown |
| memory\_used\_bytes | 1.38 GiB (in 1 of 20) | unknown | unknown |
| ready\_ms | 25.7 ms | 2.42 ms | 2.41 ms |
| swap\_used\_bytes | 0 B (in 1 of 20) | unknown | unknown |

### Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 0 | written again in Rust, for each session | the command | accepted | 4.23 ms | r-20261224T224747-dc6181d9 |  |
| 0 | 1 | the original, shared through the proxy | the command | accepted | 6.33 ms | r-20261224T224747-2766d9df |  |
| 0 | 2 | the original, for each session | the command | accepted | 28.6 ms | r-20261224T224747-66abf24b |  |
| 1 | 3 | the original, shared through the proxy | the command | accepted | 6.1 ms | r-20261224T224749-9acc18af |  |
| 1 | 4 | written again in Rust, for each session | the command | accepted | 4.26 ms | r-20261224T224749-04c00c9d |  |
| 1 | 5 | the original, for each session | the command | accepted | 28.7 ms | r-20261224T224750-b01f050a |  |
| 2 | 6 | written again in Rust, for each session | the command | accepted | 4.33 ms | r-20261224T224751-dfb30046 |  |
| 2 | 7 | the original, shared through the proxy | the command | accepted | 6.17 ms | r-20261224T224751-2e5f6ee8 |  |
| 2 | 8 | the original, for each session | the command | accepted | 28.5 ms | r-20261224T224752-58aef583 |  |
| 3 | 9 | written again in Rust, for each session | the command | accepted | 4.28 ms | r-20261224T224753-3543a59b |  |
| 3 | 10 | the original, shared through the proxy | the command | accepted | 6.12 ms | r-20261224T224753-6414eba8 |  |
| 3 | 11 | the original, for each session | the command | accepted | 28.6 ms | r-20261224T224754-ddd857fc |  |
| 4 | 12 | written again in Rust, for each session | the command | accepted | 4.46 ms | r-20261224T224755-ab51b797 |  |
| 4 | 13 | the original, shared through the proxy | the command | accepted | 6.21 ms | r-20261224T224756-201a077d |  |
| 4 | 14 | the original, for each session | the command | accepted | 28.5 ms | r-20261224T224756-e321b8c9 |  |
| 5 | 15 | written again in Rust, for each session | the command | accepted | 4.38 ms | r-20261224T224757-31e8217f |  |
| 5 | 16 | the original, shared through the proxy | the command | accepted | 6.16 ms | r-20261224T224758-7bd9d59c |  |
| 5 | 17 | the original, for each session | the command | accepted | 28.4 ms | r-20261224T224758-39da2707 |  |
| 6 | 18 | the original, shared through the proxy | the command | accepted | 6.11 ms | r-20261224T224800-94c54830 |  |
| 6 | 19 | written again in Rust, for each session | the command | accepted | 4.3 ms | r-20261224T224800-1f8b6a95 |  |
| 6 | 20 | the original, for each session | the command | accepted | 28.6 ms | r-20261224T224800-8a5c2381 |  |
| 7 | 21 | the original, shared through the proxy | the command | accepted | 6.27 ms | r-20261224T224802-d36e88ae |  |
| 7 | 22 | written again in Rust, for each session | the command | accepted | 4.29 ms | r-20261224T224802-7903d973 |  |
| 7 | 23 | the original, for each session | the command | accepted | 27.9 ms | r-20261224T224802-11614267 |  |
| 8 | 24 | the original, shared through the proxy | the command | accepted | 5.9 ms | r-20261224T224804-a5bb91a7 |  |
| 8 | 25 | written again in Rust, for each session | the command | accepted | 4.12 ms | r-20261224T224804-1da868ef |  |
| 8 | 26 | the original, for each session | the command | accepted | 28 ms | r-20261224T224804-b8dc05b6 |  |
| 9 | 27 | written again in Rust, for each session | the command | accepted | 4.18 ms | r-20261224T224806-cce57384 |  |
| 9 | 28 | the original, shared through the proxy | the command | accepted | 6 ms | r-20261224T224806-6933b109 |  |
| 9 | 29 | the original, for each session | the command | accepted | 28.1 ms | r-20261224T224806-7704937d |  |
| 10 | 30 | the original, shared through the proxy | the command | accepted | 5.95 ms | r-20261224T224808-0ae8de6c |  |
| 10 | 31 | the original, for each session | the command | accepted | 28 ms | r-20261224T224808-28d651bb |  |
| 10 | 32 | written again in Rust, for each session | the command | accepted | 4.17 ms | r-20261224T224809-49382ec9 |  |
| 11 | 33 | the original, shared through the proxy | the command | accepted | 5.98 ms | r-20261224T224810-fefc3c28 |  |
| 11 | 34 | written again in Rust, for each session | the command | accepted | 4.1 ms | r-20261224T224810-5c5480c3 |  |
| 11 | 35 | the original, for each session | the command | accepted | 28.2 ms | r-20261224T224810-cce78d74 |  |
| 12 | 36 | the original, for each session | the command | accepted | 28.1 ms | r-20261224T224812-aefae2c5 |  |
| 12 | 37 | written again in Rust, for each session | the command | accepted | 4.22 ms | r-20261224T224813-2ba7c005 |  |
| 12 | 38 | the original, shared through the proxy | the command | accepted | 5.9 ms | r-20261224T224813-3bc3ac4b |  |
| 13 | 39 | the original, for each session | the command | accepted | 28.1 ms | r-20261224T224814-fbc48137 |  |
| 13 | 40 | written again in Rust, for each session | the command | accepted | 4.15 ms | r-20261224T224815-eb30f312 |  |
| 13 | 41 | the original, shared through the proxy | the command | accepted | 6.01 ms | r-20261224T224815-98ee2096 |  |
| 14 | 42 | the original, shared through the proxy | the command | accepted | 5.89 ms | r-20261224T224816-8d8b25db |  |
| 14 | 43 | the original, for each session | the command | accepted | 28 ms | r-20261224T224816-488c9bf7 |  |
| 14 | 44 | written again in Rust, for each session | the command | accepted | 4.1 ms | r-20261224T224817-2b9f685a |  |
| 15 | 45 | the original, for each session | the command | accepted | 28.1 ms | r-20261224T224818-eb264cd3 |  |
| 15 | 46 | written again in Rust, for each session | the command | accepted | 4.13 ms | r-20261224T224819-660c351e |  |
| 15 | 47 | the original, shared through the proxy | the command | accepted | 5.89 ms | r-20261224T224819-4fa4cb38 |  |
| 16 | 48 | the original, for each session | the command | accepted | 27.9 ms | r-20261224T224820-465672cc |  |
| 16 | 49 | written again in Rust, for each session | the command | accepted | 4.15 ms | r-20261224T224821-036793ea |  |
| 16 | 50 | the original, shared through the proxy | the command | accepted | 5.95 ms | r-20261224T224821-5e66d5e7 |  |
| 17 | 51 | the original, for each session | the command | accepted | 27.9 ms | r-20261224T224822-6f740038 |  |
| 17 | 52 | written again in Rust, for each session | the command | accepted | 4.14 ms | r-20261224T224823-879a70f2 |  |
| 17 | 53 | the original, shared through the proxy | the command | accepted | 5.94 ms | r-20261224T224823-fda84691 |  |
| 18 | 54 | the original, shared through the proxy | the command | accepted | 6.05 ms | r-20261224T224824-3bc7d154 |  |
| 18 | 55 | written again in Rust, for each session | the command | accepted | 4.11 ms | r-20261224T224824-5b579e93 |  |
| 18 | 56 | the original, for each session | the command | accepted | 29.3 ms | r-20261224T224824-a12929bd |  |
| 19 | 57 | written again in Rust, for each session | the command | accepted | 4.48 ms | r-20261224T224826-edb9d103 |  |
| 19 | 58 | the original, shared through the proxy | the command | accepted | 5.92 ms | r-20261224T224826-8e5cd77c |  |
| 19 | 59 | the original, for each session | the command | accepted | 28.1 ms | r-20261224T224826-fa359e43 |  |

