## \[SIMULATED\] EXP-P14: Several sessions at once, each with a server of MCP, or with one that they share

> [!WARNING]
> SIMULATED: our own provider answered in the place of the model. This says nothing about the quality of the work or the speed of the model.

Expected: Each session starts a Node for its server. With several at once they take processors and memory from each other, and a server that is there already should be worth more.

### \[SIMULATED\] a server for each, in the tasks to develop with: reject

- yes: 8 blocks have runs that count
- yes: accepted: 104 of 104 against 104 of 104 of the baseline. The difference is 0.0% (from -4.6% to 4.6%, at 97.5%), and it may be 5.0% worse
- NO: \`tvc\_ms\` is 0.81x (from 0.80x to 0.83x, at 97.5%) as good, which improves it by -23.1% (from -25.3% to -20.9%, at 97.5%). More than 5.0% was asked
- yes: an accepted task costs 1.00x (from 1.00x to 1.00x, at 97.5%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

### \[SIMULATED\] a shared server, in the tasks to develop with: reject

- yes: 8 blocks have runs that count
- yes: accepted: 104 of 104 against 104 of 104 of the baseline. The difference is 0.0% (from -4.6% to 4.6%, at 97.5%), and it may be 5.0% worse
- NO: \`tvc\_ms\` is 0.89x (from 0.88x to 0.90x, at 97.5%) as good, which improves it by -12.6% (from -14.2% to -10.9%, at 97.5%). More than 5.0% was asked
- yes: an accepted task costs 1.00x (from 1.00x to 1.00x, at 97.5%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

- there are 2 candidates, so each interval is at 97.50% for all of them together to be at 95%

### \[SIMULATED\] Arms, by tvc\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| no server | baseline | 104 of 104 | 100% \[96.4% to 100%\] | 8 | 5.45 s \[5.42 s to 5.51 s\] | 5.84 s | 5.88 s | 0 |
| a server for each | candidate | 104 of 104 | 100% \[96.4% to 100%\] | 8 | 7.19 s \[7.1 s to 7.32 s\] | 7.79 s | 8.01 s | 0 |
| a shared server | candidate | 104 of 104 | 100% \[96.4% to 100%\] | 8 | 6.14 s \[6.06 s to 6.2 s\] | 6.49 s | 6.54 s | 0 |

### \[SIMULATED\] How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| no server | 1.53 s | 5.98 s | 3.08 s | 288 ms | 3.25 s | \$0.0364 | 112,478 | \~4,795/h | 104 accepted |
| a server for each | 1.72 s | 8.07 s | 4.27 s | 462 ms | 4.14 s | \$0.0364 | 112,478 | \~3,771/h | 104 accepted |
| a shared server | 1.76 s | 6.63 s | 3.37 s | 263 ms | 3.66 s | \$0.0364 | 112,478 | \~4,267/h | 104 accepted |

### \[SIMULATED\] a server for each against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 8 of 8 | 8 of 8 | 1.57 s | 1.78 s | 0.88x \[0.86x to 0.93x\] | 0.88x \[0.84x to 0.93x\] |
| SIM-01, 4 at once | 32 of 32 | 32 of 32 | 2.55 s | 3.17 s | 0.80x \[0.78x to 0.84x\] | 0.81x \[0.79x to 0.83x\] |
| SIM-01, 8 at once | 64 of 64 | 64 of 64 | 5.61 s | 7.41 s | 0.76x \[0.74x to 0.78x\] | 0.75x \[0.74x to 0.77x\] |
| all, geometric mean | 104 of 104 | 104 of 104 |  |  | 0.81x \[0.80x to 0.83x\] | 0.81x \[0.80x to 0.83x\] |

### \[SIMULATED\] a shared server against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 8 of 8 | 8 of 8 | 1.57 s | 1.78 s | 0.88x \[0.85x to 0.91x\] | 0.87x \[0.83x to 0.91x\] |
| SIM-01, 4 at once | 32 of 32 | 32 of 32 | 2.55 s | 2.88 s | 0.88x \[0.87x to 0.92x\] | 0.89x \[0.87x to 0.91x\] |
| SIM-01, 8 at once | 64 of 64 | 64 of 64 | 5.61 s | 6.23 s | 0.90x \[0.89x to 0.91x\] | 0.89x \[0.89x to 0.91x\] |
| all, geometric mean | 104 of 104 | 104 of 104 |  |  | 0.89x \[0.88x to 0.90x\] | 0.89x \[0.87x to 0.90x\] |

### \[SIMULATED\] By how many ran at once

| arm | at once | accepted | accepted/hour | median | throttled | backoff\_ms | cpu\_ratio | memory\_used\_bytes | swap\_used\_bytes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| no server | 1 | 8 of 8 | \~2,269/h | 1.57 s | 0 | 0 ms | 45.6% | 1.11 GiB | 0 B |
| no server | 4 | 32 of 32 | \~5,589/h | 2.55 s | 0 | 0 ms | 88.3% | 1.15 GiB | 0 B |
| no server | 8 | 64 of 64 | \~5,146/h | 5.61 s | 0 | 0 ms | 98.4% | 1.3 GiB | 0 B |
| a server for each | 1 | 8 of 8 | \~1,995/h | 1.78 s | 0 | 0 ms | 37.6% | 1.08 GiB | 0 B |
| a server for each | 4 | 32 of 32 | \~4,517/h | 3.17 s | 0 | 0 ms | 81.5% | 1.32 GiB | 0 B |
| a server for each | 8 | 64 of 64 | \~3,882/h | 7.41 s | 0 | 0 ms | 96.7% | 1.69 GiB | 0 B |
| a shared server | 1 | 8 of 8 | \~1,976/h | 1.78 s | 0 | 0 ms | 36.9% | 1.1 GiB | 0 B |
| a shared server | 4 | 32 of 32 | \~4,983/h | 2.88 s | 0 | 0 ms | 88.7% | 1.21 GiB | 0 B |
| a shared server | 8 | 64 of 64 | \~4,604/h | 6.23 s | 0 | 0 ms | 93.9% | 1.39 GiB | 0 B |

### \[SIMULATED\] Other metrics: medians of accepted runs

| metric | no server | a server for each | a shared server |
|---|---:|---:|---:|
| agents | 0 | 0 | 0 |
| agents\_peak | 0 | 0 | 0 |
| cache\_read\_tokens | 110,000 | 110,000 | 110,000 |
| cache\_share | 98% | 98% | 98% |
| cache\_write\_tokens | 0 | 0 | 0 |
| cost\_usd | \$0.0364 | \$0.0364 | \$0.0364 |
| cpu\_ratio | 96.3% | 94.4% | 92.2% |
| first\_delivery\_ms | 5.24 s | 6.91 s | 5.86 s |
| input\_tokens | 2,200 | 2,200 | 2,200 |
| max\_rss\_bytes | 175 MiB | 270 MiB | 190 MiB |
| memory\_used\_bytes | 1.29 GiB | 1.67 GiB | 1.37 GiB |
| output\_tokens | 278 | 278 | 278 |
| phase\_generation\_ms | 119 ms | 93 ms | 93.7 ms |
| phase\_hooks\_ms | 0 ms | 0 ms | 0 ms |
| phase\_mcp\_ms | 0 ms | 1.55 s | 821 ms |
| phase\_runtime\_ms | 1.01 s | 568 ms | 539 ms |
| phase\_tools\_ms | 3.81 s | 4.3 s | 4.01 s |
| phase\_waiting\_ms | 240 ms | 200 ms | 198 ms |
| requests | 22 | 22 | 22 |
| requests\_failed | 0 | 0 | 0 |
| retries | 0 | 0 | 0 |
| swap\_used\_bytes | 0 B | 0 B | 0 B |
| throttled | 0 | 0 | 0 |
| tps\_active | 761/s | 641/s | 677/s |
| tps\_task | 51/s | 38.7/s | 45.3/s |
| ttft\_ms\_p50 | 9.5 ms | 10 ms | 10 ms |
| ttft\_ms\_p95 | 17.4 ms | 17.9 ms | 17 ms |
| validation\_ms | 5.55 ms | 5.88 ms | 5.7 ms |

### \[SIMULATED\] Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 3 | a server for each | SIM-01, 8 at once | accepted | 7.58 s | r-20261224T195843-b41b672d |  |
| 0 | 3 | a server for each | SIM-01, 8 at once | accepted | 7.47 s | r-20261224T195843-a1316efd |  |
| 0 | 3 | a server for each | SIM-01, 8 at once | accepted | 7.42 s | r-20261224T195843-33586d85 |  |
| 0 | 3 | a server for each | SIM-01, 8 at once | accepted | 7.28 s | r-20261224T195843-1845351c |  |
| 0 | 3 | a server for each | SIM-01, 8 at once | accepted | 7.54 s | r-20261224T195843-2565ea0c |  |
| 0 | 3 | a server for each | SIM-01, 8 at once | accepted | 7.52 s | r-20261224T195843-7b7086da |  |
| 0 | 3 | a server for each | SIM-01, 8 at once | accepted | 7.13 s | r-20261224T195843-9f890374 |  |
| 0 | 3 | a server for each | SIM-01, 8 at once | accepted | 7.65 s | r-20261224T195843-a983f06c |  |
| 0 | 4 | a shared server | SIM-01, 4 at once | accepted | 2.79 s | r-20261224T195851-8643edda |  |
| 0 | 4 | a shared server | SIM-01, 4 at once | accepted | 2.73 s | r-20261224T195851-5e68fdf5 |  |
| 0 | 4 | a shared server | SIM-01, 4 at once | accepted | 2.74 s | r-20261224T195851-53f7bfb1 |  |
| 0 | 4 | a shared server | SIM-01, 4 at once | accepted | 2.88 s | r-20261224T195851-e72adef0 |  |
| 0 | 5 | a shared server | SIM-01 | accepted | 1.76 s | r-20261224T195854-595dc861 |  |
| 0 | 6 | a server for each | SIM-01 | accepted | 1.73 s | r-20261224T195856-d1f139f0 |  |
| 0 | 7 | a shared server | SIM-01, 8 at once | accepted | 6.21 s | r-20261224T195858-1b3a6e20 |  |
| 0 | 7 | a shared server | SIM-01, 8 at once | accepted | 6.24 s | r-20261224T195858-6b8b2169 |  |
| 0 | 7 | a shared server | SIM-01, 8 at once | accepted | 6.19 s | r-20261224T195858-70efc3ad |  |
| 0 | 7 | a shared server | SIM-01, 8 at once | accepted | 6.22 s | r-20261224T195858-a9e6115e |  |
| 0 | 7 | a shared server | SIM-01, 8 at once | accepted | 6.1 s | r-20261224T195858-6265d559 |  |
| 0 | 7 | a shared server | SIM-01, 8 at once | accepted | 6.14 s | r-20261224T195858-50b9576d |  |
| 0 | 7 | a shared server | SIM-01, 8 at once | accepted | 6.06 s | r-20261224T195858-0d882c2e |  |
| 0 | 7 | a shared server | SIM-01, 8 at once | accepted | 5.9 s | r-20261224T195858-6a1f900f |  |
| 0 | 8 | no server | SIM-01, 4 at once | accepted | 2.49 s | r-20261224T195904-dcac8e64 |  |
| 0 | 8 | no server | SIM-01, 4 at once | accepted | 2.54 s | r-20261224T195904-54878346 |  |
| 0 | 8 | no server | SIM-01, 4 at once | accepted | 2.63 s | r-20261224T195904-a9f25286 |  |
| 0 | 8 | no server | SIM-01, 4 at once | accepted | 2.5 s | r-20261224T195904-b627f7e8 |  |
| 0 | 9 | a server for each | SIM-01, 4 at once | accepted | 3.06 s | r-20261224T195907-da9faa2d |  |
| 0 | 9 | a server for each | SIM-01, 4 at once | accepted | 3.17 s | r-20261224T195907-165c92bc |  |
| 0 | 9 | a server for each | SIM-01, 4 at once | accepted | 3.14 s | r-20261224T195907-a9c5e40e |  |
| 0 | 9 | a server for each | SIM-01, 4 at once | accepted | 3.16 s | r-20261224T195907-cb8f6ada |  |
| 0 | 10 | no server | SIM-01, 8 at once | accepted | 5.63 s | r-20261224T195910-86bcea8d |  |
| 0 | 10 | no server | SIM-01, 8 at once | accepted | 5.35 s | r-20261224T195910-c9e23881 |  |
| 0 | 10 | no server | SIM-01, 8 at once | accepted | 5.46 s | r-20261224T195910-d95a3500 |  |
| 0 | 10 | no server | SIM-01, 8 at once | accepted | 5.42 s | r-20261224T195910-1360ffa2 |  |
| 0 | 10 | no server | SIM-01, 8 at once | accepted | 5.46 s | r-20261224T195910-411bbad3 |  |
| 0 | 10 | no server | SIM-01, 8 at once | accepted | 5.63 s | r-20261224T195910-35897591 |  |
| 0 | 10 | no server | SIM-01, 8 at once | accepted | 5.61 s | r-20261224T195910-eb057a16 |  |
| 0 | 10 | no server | SIM-01, 8 at once | accepted | 5.33 s | r-20261224T195910-f33aab16 |  |
| 0 | 11 | no server | SIM-01 | accepted | 1.53 s | r-20261224T195916-7d4afadb |  |
| 1 | 12 | a server for each | SIM-01, 8 at once | accepted | 7.35 s | r-20261224T195918-12858401 |  |
| 1 | 12 | a server for each | SIM-01, 8 at once | accepted | 7.57 s | r-20261224T195918-99625bdb |  |
| 1 | 12 | a server for each | SIM-01, 8 at once | accepted | 7.29 s | r-20261224T195918-844cec6b |  |
| 1 | 12 | a server for each | SIM-01, 8 at once | accepted | 7.07 s | r-20261224T195918-77a36938 |  |
| 1 | 12 | a server for each | SIM-01, 8 at once | accepted | 7.56 s | r-20261224T195918-1324200b |  |
| 1 | 12 | a server for each | SIM-01, 8 at once | accepted | 7.06 s | r-20261224T195918-953ba2e2 |  |
| 1 | 12 | a server for each | SIM-01, 8 at once | accepted | 7.18 s | r-20261224T195918-5dad63c8 |  |
| 1 | 12 | a server for each | SIM-01, 8 at once | accepted | 7.43 s | r-20261224T195918-e3df1e0a |  |
| 1 | 13 | a server for each | SIM-01 | accepted | 1.82 s | r-20261224T195925-2eddca9f |  |
| 1 | 14 | a server for each | SIM-01, 4 at once | accepted | 3.14 s | r-20261224T195927-985fbd8c |  |
| 1 | 14 | a server for each | SIM-01, 4 at once | accepted | 3.25 s | r-20261224T195927-6a7b8c1b |  |
| 1 | 14 | a server for each | SIM-01, 4 at once | accepted | 3.16 s | r-20261224T195927-5add22da |  |
| 1 | 14 | a server for each | SIM-01, 4 at once | accepted | 3.13 s | r-20261224T195927-a58dbd0d |  |
| 1 | 15 | a shared server | SIM-01, 4 at once | accepted | 2.85 s | r-20261224T195931-3339b23f |  |
| 1 | 15 | a shared server | SIM-01, 4 at once | accepted | 2.88 s | r-20261224T195931-f7f5453b |  |
| 1 | 15 | a shared server | SIM-01, 4 at once | accepted | 2.85 s | r-20261224T195931-37157324 |  |
| 1 | 15 | a shared server | SIM-01, 4 at once | accepted | 2.81 s | r-20261224T195931-209fb13f |  |
| 1 | 16 | no server | SIM-01, 8 at once | accepted | 5.67 s | r-20261224T195934-cfd4c91e |  |
| 1 | 16 | no server | SIM-01, 8 at once | accepted | 5.43 s | r-20261224T195934-87a59ba9 |  |
| 1 | 16 | no server | SIM-01, 8 at once | accepted | 5.51 s | r-20261224T195934-c6e0aa10 |  |
| 1 | 16 | no server | SIM-01, 8 at once | accepted | 5.69 s | r-20261224T195934-2d564713 |  |
| 1 | 16 | no server | SIM-01, 8 at once | accepted | 5.29 s | r-20261224T195934-a40499f2 |  |
| 1 | 16 | no server | SIM-01, 8 at once | accepted | 5.61 s | r-20261224T195934-2557d7ab |  |
| 1 | 16 | no server | SIM-01, 8 at once | accepted | 5.71 s | r-20261224T195934-cc04b43b |  |
| 1 | 16 | no server | SIM-01, 8 at once | accepted | 5.45 s | r-20261224T195934-cb254401 |  |
| 1 | 17 | no server | SIM-01 | accepted | 1.61 s | r-20261224T195940-04e00de1 |  |
| 1 | 18 | a shared server | SIM-01, 8 at once | accepted | 6.14 s | r-20261224T195941-64d9be7e |  |
| 1 | 18 | a shared server | SIM-01, 8 at once | accepted | 6.2 s | r-20261224T195941-3e39fa74 |  |
| 1 | 18 | a shared server | SIM-01, 8 at once | accepted | 6.38 s | r-20261224T195941-31d8848a |  |
| 1 | 18 | a shared server | SIM-01, 8 at once | accepted | 6.2 s | r-20261224T195941-7e1260de |  |
| 1 | 18 | a shared server | SIM-01, 8 at once | accepted | 6.39 s | r-20261224T195941-2425752e |  |
| 1 | 18 | a shared server | SIM-01, 8 at once | accepted | 6.46 s | r-20261224T195941-95790dfe |  |
| 1 | 18 | a shared server | SIM-01, 8 at once | accepted | 6.24 s | r-20261224T195941-546429ac |  |
| 1 | 18 | a shared server | SIM-01, 8 at once | accepted | 6.37 s | r-20261224T195941-61d14b3c |  |
| 1 | 19 | no server | SIM-01, 4 at once | accepted | 2.55 s | r-20261224T195948-dfa98305 |  |
| 1 | 19 | no server | SIM-01, 4 at once | accepted | 2.74 s | r-20261224T195948-ca66e0e3 |  |
| 1 | 19 | no server | SIM-01, 4 at once | accepted | 2.57 s | r-20261224T195948-b8e99cc5 |  |
| 1 | 19 | no server | SIM-01, 4 at once | accepted | 2.7 s | r-20261224T195948-c9bd7bbd |  |
| 1 | 20 | a shared server | SIM-01 | accepted | 2.09 s | r-20261224T195951-3ed7fc75 |  |
| 2 | 21 | a shared server | SIM-01 | accepted | 1.76 s | r-20261224T195953-920b1bce |  |
| 2 | 22 | a shared server | SIM-01, 8 at once | accepted | 6.26 s | r-20261224T195955-c3cb016b |  |
| 2 | 22 | a shared server | SIM-01, 8 at once | accepted | 6.21 s | r-20261224T195955-0bd3eadd |  |
| 2 | 22 | a shared server | SIM-01, 8 at once | accepted | 6.19 s | r-20261224T195955-9a271977 |  |
| 2 | 22 | a shared server | SIM-01, 8 at once | accepted | 6.29 s | r-20261224T195955-42998f77 |  |
| 2 | 22 | a shared server | SIM-01, 8 at once | accepted | 6.09 s | r-20261224T195955-fc914e32 |  |
| 2 | 22 | a shared server | SIM-01, 8 at once | accepted | 6.22 s | r-20261224T195955-efedb6c7 |  |
| 2 | 22 | a shared server | SIM-01, 8 at once | accepted | 6.03 s | r-20261224T195955-36bda463 |  |
| 2 | 22 | a shared server | SIM-01, 8 at once | accepted | 6.23 s | r-20261224T195955-525e8d03 |  |
| 2 | 23 | a server for each | SIM-01, 8 at once | accepted | 7.96 s | r-20261224T200001-0a282544 |  |
| 2 | 23 | a server for each | SIM-01, 8 at once | accepted | 7.97 s | r-20261224T200001-aaad6a25 |  |
| 2 | 23 | a server for each | SIM-01, 8 at once | accepted | 8.01 s | r-20261224T200001-5f24430b |  |
| 2 | 23 | a server for each | SIM-01, 8 at once | accepted | 7.73 s | r-20261224T200001-7ffdfd3a |  |
| 2 | 23 | a server for each | SIM-01, 8 at once | accepted | 7.5 s | r-20261224T200001-c6d041b5 |  |
| 2 | 23 | a server for each | SIM-01, 8 at once | accepted | 8.07 s | r-20261224T200001-3acb287d |  |
| 2 | 23 | a server for each | SIM-01, 8 at once | accepted | 7.77 s | r-20261224T200001-2df9c062 |  |
| 2 | 23 | a server for each | SIM-01, 8 at once | accepted | 7.99 s | r-20261224T200001-3771ec45 |  |
| 2 | 24 | no server | SIM-01 | accepted | 1.6 s | r-20261224T200010-d8bd1a2f |  |
| 2 | 25 | no server | SIM-01, 4 at once | accepted | 2.48 s | r-20261224T200011-7f0af394 |  |
| 2 | 25 | no server | SIM-01, 4 at once | accepted | 2.71 s | r-20261224T200011-18245455 |  |
| 2 | 25 | no server | SIM-01, 4 at once | accepted | 2.54 s | r-20261224T200011-06d72100 |  |
| 2 | 25 | no server | SIM-01, 4 at once | accepted | 2.67 s | r-20261224T200011-4e317c54 |  |
| 2 | 26 | a shared server | SIM-01, 4 at once | accepted | 3.1 s | r-20261224T200014-10f3c9d3 |  |
| 2 | 26 | a shared server | SIM-01, 4 at once | accepted | 3.05 s | r-20261224T200014-896e6803 |  |
| 2 | 26 | a shared server | SIM-01, 4 at once | accepted | 3.13 s | r-20261224T200014-ff250c16 |  |
| 2 | 26 | a shared server | SIM-01, 4 at once | accepted | 2.9 s | r-20261224T200014-64f109f3 |  |
| 2 | 27 | a server for each | SIM-01, 4 at once | accepted | 3.25 s | r-20261224T200018-10e7fa17 |  |
| 2 | 27 | a server for each | SIM-01, 4 at once | accepted | 3.28 s | r-20261224T200018-601162da |  |
| 2 | 27 | a server for each | SIM-01, 4 at once | accepted | 3.19 s | r-20261224T200018-64a5a25a |  |
| 2 | 27 | a server for each | SIM-01, 4 at once | accepted | 3.28 s | r-20261224T200018-158ec7ce |  |
| 2 | 28 | no server | SIM-01, 8 at once | accepted | 5.52 s | r-20261224T200021-084b6692 |  |
| 2 | 28 | no server | SIM-01, 8 at once | accepted | 5.84 s | r-20261224T200021-1cac9653 |  |
| 2 | 28 | no server | SIM-01, 8 at once | accepted | 5.64 s | r-20261224T200021-3989ec88 |  |
| 2 | 28 | no server | SIM-01, 8 at once | accepted | 5.66 s | r-20261224T200021-7b4e1850 |  |
| 2 | 28 | no server | SIM-01, 8 at once | accepted | 5.55 s | r-20261224T200021-318415e5 |  |
| 2 | 28 | no server | SIM-01, 8 at once | accepted | 5.84 s | r-20261224T200021-723fa302 |  |
| 2 | 28 | no server | SIM-01, 8 at once | accepted | 5.49 s | r-20261224T200021-3c89123d |  |
| 2 | 28 | no server | SIM-01, 8 at once | accepted | 5.78 s | r-20261224T200021-2a301a39 |  |
| 2 | 29 | a server for each | SIM-01 | accepted | 1.84 s | r-20261224T200027-2870142a |  |
| 3 | 30 | a server for each | SIM-01 | accepted | 2.02 s | r-20261224T200029-5b8edaac |  |
| 3 | 31 | a shared server | SIM-01, 8 at once | accepted | 6.54 s | r-20261224T200031-9d7b958a |  |
| 3 | 31 | a shared server | SIM-01, 8 at once | accepted | 6.49 s | r-20261224T200031-854389cd |  |
| 3 | 31 | a shared server | SIM-01, 8 at once | accepted | 6.63 s | r-20261224T200031-04c92c57 |  |
| 3 | 31 | a shared server | SIM-01, 8 at once | accepted | 6.41 s | r-20261224T200031-63de891f |  |
| 3 | 31 | a shared server | SIM-01, 8 at once | accepted | 6.37 s | r-20261224T200031-4ff80f7f |  |
| 3 | 31 | a shared server | SIM-01, 8 at once | accepted | 6.46 s | r-20261224T200031-3a0789a1 |  |
| 3 | 31 | a shared server | SIM-01, 8 at once | accepted | 6.48 s | r-20261224T200031-78de0128 |  |
| 3 | 31 | a shared server | SIM-01, 8 at once | accepted | 6.21 s | r-20261224T200031-a8f07e26 |  |
| 3 | 32 | a shared server | SIM-01 | accepted | 1.82 s | r-20261224T200038-476fcd31 |  |
| 3 | 33 | no server | SIM-01, 4 at once | accepted | 2.56 s | r-20261224T200040-92074964 |  |
| 3 | 33 | no server | SIM-01, 4 at once | accepted | 2.51 s | r-20261224T200040-13c71120 |  |
| 3 | 33 | no server | SIM-01, 4 at once | accepted | 2.47 s | r-20261224T200040-2fdb094d |  |
| 3 | 33 | no server | SIM-01, 4 at once | accepted | 2.5 s | r-20261224T200040-05e2f714 |  |
| 3 | 34 | a server for each | SIM-01, 4 at once | accepted | 3.21 s | r-20261224T200043-0055bfcc |  |
| 3 | 34 | a server for each | SIM-01, 4 at once | accepted | 3.32 s | r-20261224T200043-ba09d3e2 |  |
| 3 | 34 | a server for each | SIM-01, 4 at once | accepted | 3.17 s | r-20261224T200043-26b62941 |  |
| 3 | 34 | a server for each | SIM-01, 4 at once | accepted | 3.33 s | r-20261224T200043-effc0842 |  |
| 3 | 35 | no server | SIM-01, 8 at once | accepted | 5.79 s | r-20261224T200046-c895b44d |  |
| 3 | 35 | no server | SIM-01, 8 at once | accepted | 5.84 s | r-20261224T200046-44d98a43 |  |
| 3 | 35 | no server | SIM-01, 8 at once | accepted | 5.75 s | r-20261224T200046-4c5c328b |  |
| 3 | 35 | no server | SIM-01, 8 at once | accepted | 5.98 s | r-20261224T200046-784477bd |  |
| 3 | 35 | no server | SIM-01, 8 at once | accepted | 5.7 s | r-20261224T200046-e31a45c6 |  |
| 3 | 35 | no server | SIM-01, 8 at once | accepted | 5.51 s | r-20261224T200046-286c3bde |  |
| 3 | 35 | no server | SIM-01, 8 at once | accepted | 5.85 s | r-20261224T200046-c63a4bb2 |  |
| 3 | 35 | no server | SIM-01, 8 at once | accepted | 5.73 s | r-20261224T200046-3c945912 |  |
| 3 | 36 | a server for each | SIM-01, 8 at once | accepted | 7.42 s | r-20261224T200052-5b03b520 |  |
| 3 | 36 | a server for each | SIM-01, 8 at once | accepted | 7.54 s | r-20261224T200052-8c2cb183 |  |
| 3 | 36 | a server for each | SIM-01, 8 at once | accepted | 7.19 s | r-20261224T200052-611a1c40 |  |
| 3 | 36 | a server for each | SIM-01, 8 at once | accepted | 7.22 s | r-20261224T200052-f03efd13 |  |
| 3 | 36 | a server for each | SIM-01, 8 at once | accepted | 7.29 s | r-20261224T200052-93a5543d |  |
| 3 | 36 | a server for each | SIM-01, 8 at once | accepted | 7.01 s | r-20261224T200052-2c8f8bf1 |  |
| 3 | 36 | a server for each | SIM-01, 8 at once | accepted | 7.44 s | r-20261224T200052-f2391e06 |  |
| 3 | 36 | a server for each | SIM-01, 8 at once | accepted | 7.41 s | r-20261224T200052-8d0d8201 |  |
| 3 | 37 | a shared server | SIM-01, 4 at once | accepted | 2.85 s | r-20261224T200100-12dba89b |  |
| 3 | 37 | a shared server | SIM-01, 4 at once | accepted | 2.96 s | r-20261224T200100-57294929 |  |
| 3 | 37 | a shared server | SIM-01, 4 at once | accepted | 3.01 s | r-20261224T200100-6c43147d |  |
| 3 | 37 | a shared server | SIM-01, 4 at once | accepted | 2.88 s | r-20261224T200100-96d68307 |  |
| 3 | 38 | no server | SIM-01 | accepted | 1.59 s | r-20261224T200103-d1fb40bc |  |
| 4 | 39 | a shared server | SIM-01, 8 at once | accepted | 6.22 s | r-20261224T200105-541f5c3d |  |
| 4 | 39 | a shared server | SIM-01, 8 at once | accepted | 6.25 s | r-20261224T200105-3b99c38b |  |
| 4 | 39 | a shared server | SIM-01, 8 at once | accepted | 6.52 s | r-20261224T200105-f8002528 |  |
| 4 | 39 | a shared server | SIM-01, 8 at once | accepted | 6.38 s | r-20261224T200105-9d49e953 |  |
| 4 | 39 | a shared server | SIM-01, 8 at once | accepted | 6.24 s | r-20261224T200105-77585773 |  |
| 4 | 39 | a shared server | SIM-01, 8 at once | accepted | 6.37 s | r-20261224T200105-126495d6 |  |
| 4 | 39 | a shared server | SIM-01, 8 at once | accepted | 6.14 s | r-20261224T200105-212e1bb5 |  |
| 4 | 39 | a shared server | SIM-01, 8 at once | accepted | 6.26 s | r-20261224T200105-cba39bc3 |  |
| 4 | 40 | a server for each | SIM-01, 8 at once | accepted | 6.72 s | r-20261224T200112-3b00c9a4 |  |
| 4 | 40 | a server for each | SIM-01, 8 at once | accepted | 7.1 s | r-20261224T200112-dc56c9dd |  |
| 4 | 40 | a server for each | SIM-01, 8 at once | accepted | 7.27 s | r-20261224T200112-c447ab8b |  |
| 4 | 40 | a server for each | SIM-01, 8 at once | accepted | 7.32 s | r-20261224T200112-038694e3 |  |
| 4 | 40 | a server for each | SIM-01, 8 at once | accepted | 7.2 s | r-20261224T200112-e145911a |  |
| 4 | 40 | a server for each | SIM-01, 8 at once | accepted | 6.99 s | r-20261224T200112-cc950e7a |  |
| 4 | 40 | a server for each | SIM-01, 8 at once | accepted | 7.31 s | r-20261224T200112-55e50a11 |  |
| 4 | 40 | a server for each | SIM-01, 8 at once | accepted | 7.26 s | r-20261224T200112-6d69aa42 |  |
| 4 | 41 | no server | SIM-01 | accepted | 1.53 s | r-20261224T200119-e519d96f |  |
| 4 | 42 | a server for each | SIM-01, 4 at once | accepted | 3.17 s | r-20261224T200121-db172712 |  |
| 4 | 42 | a server for each | SIM-01, 4 at once | accepted | 3.12 s | r-20261224T200121-2ce4e624 |  |
| 4 | 42 | a server for each | SIM-01, 4 at once | accepted | 3.07 s | r-20261224T200121-4b45732c |  |
| 4 | 42 | a server for each | SIM-01, 4 at once | accepted | 3.1 s | r-20261224T200121-3bc893eb |  |
| 4 | 43 | no server | SIM-01, 4 at once | accepted | 2.52 s | r-20261224T200124-161d46b2 |  |
| 4 | 43 | no server | SIM-01, 4 at once | accepted | 2.67 s | r-20261224T200124-8b7b02ce |  |
| 4 | 43 | no server | SIM-01, 4 at once | accepted | 2.46 s | r-20261224T200124-ae49f8c4 |  |
| 4 | 43 | no server | SIM-01, 4 at once | accepted | 2.49 s | r-20261224T200124-3549c014 |  |
| 4 | 44 | a server for each | SIM-01 | accepted | 1.77 s | r-20261224T200127-929128e9 |  |
| 4 | 45 | no server | SIM-01, 8 at once | accepted | 5.67 s | r-20261224T200129-2d66b24e |  |
| 4 | 45 | no server | SIM-01, 8 at once | accepted | 5.48 s | r-20261224T200129-b6db5715 |  |
| 4 | 45 | no server | SIM-01, 8 at once | accepted | 5.44 s | r-20261224T200129-50701d59 |  |
| 4 | 45 | no server | SIM-01, 8 at once | accepted | 5.72 s | r-20261224T200129-8e4c640c |  |
| 4 | 45 | no server | SIM-01, 8 at once | accepted | 5.49 s | r-20261224T200129-1b08d2c2 |  |
| 4 | 45 | no server | SIM-01, 8 at once | accepted | 5.59 s | r-20261224T200129-80ae3342 |  |
| 4 | 45 | no server | SIM-01, 8 at once | accepted | 5.56 s | r-20261224T200129-cc2b84d6 |  |
| 4 | 45 | no server | SIM-01, 8 at once | accepted | 5.39 s | r-20261224T200129-08ff87f0 |  |
| 4 | 46 | a shared server | SIM-01, 4 at once | accepted | 2.71 s | r-20261224T200135-ae8a0db3 |  |
| 4 | 46 | a shared server | SIM-01, 4 at once | accepted | 2.88 s | r-20261224T200135-9c03a369 |  |
| 4 | 46 | a shared server | SIM-01, 4 at once | accepted | 2.78 s | r-20261224T200135-637478a0 |  |
| 4 | 46 | a shared server | SIM-01, 4 at once | accepted | 2.8 s | r-20261224T200135-01eb12e6 |  |
| 4 | 47 | a shared server | SIM-01 | accepted | 1.76 s | r-20261224T200138-27a83768 |  |
| 5 | 48 | a server for each | SIM-01, 4 at once | accepted | 3.13 s | r-20261224T200140-d9919684 |  |
| 5 | 48 | a server for each | SIM-01, 4 at once | accepted | 3.14 s | r-20261224T200140-897a4385 |  |
| 5 | 48 | a server for each | SIM-01, 4 at once | accepted | 3.07 s | r-20261224T200140-f4675673 |  |
| 5 | 48 | a server for each | SIM-01, 4 at once | accepted | 3.11 s | r-20261224T200140-f63f2c97 |  |
| 5 | 49 | no server | SIM-01, 8 at once | accepted | 5.66 s | r-20261224T200143-373e91c3 |  |
| 5 | 49 | no server | SIM-01, 8 at once | accepted | 5.42 s | r-20261224T200143-a58a8781 |  |
| 5 | 49 | no server | SIM-01, 8 at once | accepted | 5.62 s | r-20261224T200143-a7ffc023 |  |
| 5 | 49 | no server | SIM-01, 8 at once | accepted | 5.61 s | r-20261224T200143-588b8bc4 |  |
| 5 | 49 | no server | SIM-01, 8 at once | accepted | 5.49 s | r-20261224T200143-796d1912 |  |
| 5 | 49 | no server | SIM-01, 8 at once | accepted | 5.57 s | r-20261224T200143-23f46b89 |  |
| 5 | 49 | no server | SIM-01, 8 at once | accepted | 5.27 s | r-20261224T200143-b9c36f0b |  |
| 5 | 49 | no server | SIM-01, 8 at once | accepted | 5.43 s | r-20261224T200143-61f112ea |  |
| 5 | 50 | no server | SIM-01, 4 at once | accepted | 2.51 s | r-20261224T200149-06815d93 |  |
| 5 | 50 | no server | SIM-01, 4 at once | accepted | 2.54 s | r-20261224T200149-d729b7fd |  |
| 5 | 50 | no server | SIM-01, 4 at once | accepted | 2.52 s | r-20261224T200149-eca4c5b4 |  |
| 5 | 50 | no server | SIM-01, 4 at once | accepted | 2.48 s | r-20261224T200149-e840309d |  |
| 5 | 51 | a shared server | SIM-01, 4 at once | accepted | 2.84 s | r-20261224T200152-decd556e |  |
| 5 | 51 | a shared server | SIM-01, 4 at once | accepted | 2.84 s | r-20261224T200152-8ae6b789 |  |
| 5 | 51 | a shared server | SIM-01, 4 at once | accepted | 2.92 s | r-20261224T200152-2dc50661 |  |
| 5 | 51 | a shared server | SIM-01, 4 at once | accepted | 2.82 s | r-20261224T200152-e6439b2e |  |
| 5 | 52 | a shared server | SIM-01, 8 at once | accepted | 6.25 s | r-20261224T200155-2123f957 |  |
| 5 | 52 | a shared server | SIM-01, 8 at once | accepted | 6.22 s | r-20261224T200155-7279430c |  |
| 5 | 52 | a shared server | SIM-01, 8 at once | accepted | 6.12 s | r-20261224T200155-041ddab1 |  |
| 5 | 52 | a shared server | SIM-01, 8 at once | accepted | 6.23 s | r-20261224T200155-53cdeac3 |  |
| 5 | 52 | a shared server | SIM-01, 8 at once | accepted | 6.53 s | r-20261224T200155-40024747 |  |
| 5 | 52 | a shared server | SIM-01, 8 at once | accepted | 6.05 s | r-20261224T200155-d3fff597 |  |
| 5 | 52 | a shared server | SIM-01, 8 at once | accepted | 6.14 s | r-20261224T200155-02d7d7bd |  |
| 5 | 52 | a shared server | SIM-01, 8 at once | accepted | 6.03 s | r-20261224T200155-d5688cd6 |  |
| 5 | 53 | a shared server | SIM-01 | accepted | 1.78 s | r-20261224T200201-92ec107b |  |
| 5 | 54 | a server for each | SIM-01 | accepted | 1.72 s | r-20261224T200203-9444e1ff |  |
| 5 | 55 | a server for each | SIM-01, 8 at once | accepted | 7.58 s | r-20261224T200205-1b177a2d |  |
| 5 | 55 | a server for each | SIM-01, 8 at once | accepted | 7.63 s | r-20261224T200205-89b3af3c |  |
| 5 | 55 | a server for each | SIM-01, 8 at once | accepted | 7.41 s | r-20261224T200205-011cec03 |  |
| 5 | 55 | a server for each | SIM-01, 8 at once | accepted | 7.17 s | r-20261224T200205-e29e6481 |  |
| 5 | 55 | a server for each | SIM-01, 8 at once | accepted | 7.65 s | r-20261224T200205-13f589ea |  |
| 5 | 55 | a server for each | SIM-01, 8 at once | accepted | 7.41 s | r-20261224T200205-9584bdfb |  |
| 5 | 55 | a server for each | SIM-01, 8 at once | accepted | 7.37 s | r-20261224T200205-1da40468 |  |
| 5 | 55 | a server for each | SIM-01, 8 at once | accepted | 7.17 s | r-20261224T200205-cbe35927 |  |
| 5 | 56 | no server | SIM-01 | accepted | 1.73 s | r-20261224T200213-4d05c223 |  |
| 6 | 57 | a shared server | SIM-01, 8 at once | accepted | 6.25 s | r-20261224T200215-8637d1d4 |  |
| 6 | 57 | a shared server | SIM-01, 8 at once | accepted | 6.02 s | r-20261224T200215-ddc685d3 |  |
| 6 | 57 | a shared server | SIM-01, 8 at once | accepted | 6.07 s | r-20261224T200215-9bb94ab9 |  |
| 6 | 57 | a shared server | SIM-01, 8 at once | accepted | 6.22 s | r-20261224T200215-4a41a5c8 |  |
| 6 | 57 | a shared server | SIM-01, 8 at once | accepted | 6.14 s | r-20261224T200215-17a9dd04 |  |
| 6 | 57 | a shared server | SIM-01, 8 at once | accepted | 6.15 s | r-20261224T200215-ebb90488 |  |
| 6 | 57 | a shared server | SIM-01, 8 at once | accepted | 6.31 s | r-20261224T200215-37ef6d15 |  |
| 6 | 57 | a shared server | SIM-01, 8 at once | accepted | 5.92 s | r-20261224T200215-af22867c |  |
| 6 | 58 | a server for each | SIM-01, 8 at once | accepted | 7.65 s | r-20261224T200222-b42c42dc |  |
| 6 | 58 | a server for each | SIM-01, 8 at once | accepted | 7.79 s | r-20261224T200222-b650effe |  |
| 6 | 58 | a server for each | SIM-01, 8 at once | accepted | 7.49 s | r-20261224T200222-ed65d544 |  |
| 6 | 58 | a server for each | SIM-01, 8 at once | accepted | 7.49 s | r-20261224T200222-3b25aa7b |  |
| 6 | 58 | a server for each | SIM-01, 8 at once | accepted | 7.75 s | r-20261224T200222-2b9dcdae |  |
| 6 | 58 | a server for each | SIM-01, 8 at once | accepted | 7.41 s | r-20261224T200222-ab8b52fb |  |
| 6 | 58 | a server for each | SIM-01, 8 at once | accepted | 7.53 s | r-20261224T200222-063b104d |  |
| 6 | 58 | a server for each | SIM-01, 8 at once | accepted | 7.42 s | r-20261224T200222-4a6824d5 |  |
| 6 | 59 | no server | SIM-01, 8 at once | accepted | 5.42 s | r-20261224T200230-afd94099 |  |
| 6 | 59 | no server | SIM-01, 8 at once | accepted | 5.62 s | r-20261224T200230-f5ac1fc6 |  |
| 6 | 59 | no server | SIM-01, 8 at once | accepted | 5.79 s | r-20261224T200230-2da0a759 |  |
| 6 | 59 | no server | SIM-01, 8 at once | accepted | 5.45 s | r-20261224T200230-65cd5bc7 |  |
| 6 | 59 | no server | SIM-01, 8 at once | accepted | 5.48 s | r-20261224T200230-b7e5568f |  |
| 6 | 59 | no server | SIM-01, 8 at once | accepted | 5.54 s | r-20261224T200230-bc24024a |  |
| 6 | 59 | no server | SIM-01, 8 at once | accepted | 5.82 s | r-20261224T200230-89b296b5 |  |
| 6 | 59 | no server | SIM-01, 8 at once | accepted | 5.51 s | r-20261224T200230-cc67cff2 |  |
| 6 | 60 | no server | SIM-01 | accepted | 1.54 s | r-20261224T200237-3c6c85ea |  |
| 6 | 61 | a server for each | SIM-01, 4 at once | accepted | 3.18 s | r-20261224T200238-22822393 |  |
| 6 | 61 | a server for each | SIM-01, 4 at once | accepted | 3.16 s | r-20261224T200238-28cd5e5c |  |
| 6 | 61 | a server for each | SIM-01, 4 at once | accepted | 3.13 s | r-20261224T200238-00f5baaa |  |
| 6 | 61 | a server for each | SIM-01, 4 at once | accepted | 3.17 s | r-20261224T200238-1d444f99 |  |
| 6 | 62 | a shared server | SIM-01, 4 at once | accepted | 2.87 s | r-20261224T200242-5995839d |  |
| 6 | 62 | a shared server | SIM-01, 4 at once | accepted | 3.11 s | r-20261224T200242-6c4132c4 |  |
| 6 | 62 | a shared server | SIM-01, 4 at once | accepted | 2.89 s | r-20261224T200242-a5cd643b |  |
| 6 | 62 | a shared server | SIM-01, 4 at once | accepted | 2.86 s | r-20261224T200242-d5bcae26 |  |
| 6 | 63 | no server | SIM-01, 4 at once | accepted | 2.65 s | r-20261224T200245-c5c182be |  |
| 6 | 63 | no server | SIM-01, 4 at once | accepted | 2.86 s | r-20261224T200245-d9d06201 |  |
| 6 | 63 | no server | SIM-01, 4 at once | accepted | 2.68 s | r-20261224T200245-57c1a7d4 |  |
| 6 | 63 | no server | SIM-01, 4 at once | accepted | 2.71 s | r-20261224T200245-e4ce36d5 |  |
| 6 | 64 | a server for each | SIM-01 | accepted | 1.75 s | r-20261224T200248-dcd202f0 |  |
| 6 | 65 | a shared server | SIM-01 | accepted | 1.81 s | r-20261224T200250-29c23165 |  |
| 7 | 66 | a server for each | SIM-01, 8 at once | accepted | 7.5 s | r-20261224T200252-3a940b33 |  |
| 7 | 66 | a server for each | SIM-01, 8 at once | accepted | 7.3 s | r-20261224T200252-34b32140 |  |
| 7 | 66 | a server for each | SIM-01, 8 at once | accepted | 7.26 s | r-20261224T200252-473ec268 |  |
| 7 | 66 | a server for each | SIM-01, 8 at once | accepted | 7.21 s | r-20261224T200252-01878bde |  |
| 7 | 66 | a server for each | SIM-01, 8 at once | accepted | 7.15 s | r-20261224T200252-70bcc6db |  |
| 7 | 66 | a server for each | SIM-01, 8 at once | accepted | 7.28 s | r-20261224T200252-790a374f |  |
| 7 | 66 | a server for each | SIM-01, 8 at once | accepted | 7.08 s | r-20261224T200252-990ecd84 |  |
| 7 | 66 | a server for each | SIM-01, 8 at once | accepted | 7.31 s | r-20261224T200252-b0caa4b5 |  |
| 7 | 67 | a server for each | SIM-01, 4 at once | accepted | 3.22 s | r-20261224T200300-1818c02a |  |
| 7 | 67 | a server for each | SIM-01, 4 at once | accepted | 3.36 s | r-20261224T200300-a2413d52 |  |
| 7 | 67 | a server for each | SIM-01, 4 at once | accepted | 3.21 s | r-20261224T200300-9e156db7 |  |
| 7 | 67 | a server for each | SIM-01, 4 at once | accepted | 3.44 s | r-20261224T200300-18569b0c |  |
| 7 | 68 | no server | SIM-01, 4 at once | accepted | 2.55 s | r-20261224T200303-19d8c86e |  |
| 7 | 68 | no server | SIM-01, 4 at once | accepted | 2.61 s | r-20261224T200303-9e0573c5 |  |
| 7 | 68 | no server | SIM-01, 4 at once | accepted | 2.5 s | r-20261224T200303-4132591d |  |
| 7 | 68 | no server | SIM-01, 4 at once | accepted | 2.55 s | r-20261224T200303-67cb4a90 |  |
| 7 | 69 | a shared server | SIM-01, 4 at once | accepted | 3.01 s | r-20261224T200306-57b1a1e4 |  |
| 7 | 69 | a shared server | SIM-01, 4 at once | accepted | 2.93 s | r-20261224T200306-d245fce8 |  |
| 7 | 69 | a shared server | SIM-01, 4 at once | accepted | 2.89 s | r-20261224T200306-ab4cf84e |  |
| 7 | 69 | a shared server | SIM-01, 4 at once | accepted | 2.91 s | r-20261224T200306-919d751d |  |
| 7 | 70 | a shared server | SIM-01 | accepted | 1.79 s | r-20261224T200309-16644e82 |  |
| 7 | 71 | no server | SIM-01, 8 at once | accepted | 5.58 s | r-20261224T200311-2a74707e |  |
| 7 | 71 | no server | SIM-01, 8 at once | accepted | 5.73 s | r-20261224T200311-d3a3c296 |  |
| 7 | 71 | no server | SIM-01, 8 at once | accepted | 5.88 s | r-20261224T200311-850b5c71 |  |
| 7 | 71 | no server | SIM-01, 8 at once | accepted | 5.75 s | r-20261224T200311-d706cf7f |  |
| 7 | 71 | no server | SIM-01, 8 at once | accepted | 5.61 s | r-20261224T200311-90592795 |  |
| 7 | 71 | no server | SIM-01, 8 at once | accepted | 5.71 s | r-20261224T200311-220d0dd9 |  |
| 7 | 71 | no server | SIM-01, 8 at once | accepted | 5.5 s | r-20261224T200311-dd668ac5 |  |
| 7 | 71 | no server | SIM-01, 8 at once | accepted | 5.65 s | r-20261224T200311-863e612f |  |
| 7 | 72 | a shared server | SIM-01, 8 at once | accepted | 6.29 s | r-20261224T200317-a268983e |  |
| 7 | 72 | a shared server | SIM-01, 8 at once | accepted | 6.48 s | r-20261224T200317-917ca206 |  |
| 7 | 72 | a shared server | SIM-01, 8 at once | accepted | 6.41 s | r-20261224T200317-a64e13d0 |  |
| 7 | 72 | a shared server | SIM-01, 8 at once | accepted | 6.36 s | r-20261224T200317-2b867ad7 |  |
| 7 | 72 | a shared server | SIM-01, 8 at once | accepted | 6.17 s | r-20261224T200317-d6a8c0ce |  |
| 7 | 72 | a shared server | SIM-01, 8 at once | accepted | 6.37 s | r-20261224T200317-96972c9b |  |
| 7 | 72 | a shared server | SIM-01, 8 at once | accepted | 6.16 s | r-20261224T200317-6af16e5a |  |
| 7 | 72 | a shared server | SIM-01, 8 at once | accepted | 6.52 s | r-20261224T200317-93ac05a5 |  |
| 7 | 73 | no server | SIM-01 | accepted | 1.54 s | r-20261224T200324-fa352b10 |  |
| 7 | 74 | a server for each | SIM-01 | accepted | 1.79 s | r-20261224T200325-e28f6104 |  |

