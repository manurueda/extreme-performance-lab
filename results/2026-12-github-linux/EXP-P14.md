## \[SIMULATED\] EXP-P14: Several sessions at once, each with a server of MCP, or with one that they share

> [!WARNING]
> SIMULATED: our own provider answered in the place of the model. This says nothing about the quality of the work or the speed of the model.

Expected: Each session starts a Node for its server. With several at once they take processors and memory from each other, and a server that is there already should be worth more.

### \[SIMULATED\] a server for each, in the tasks to develop with: reject

- yes: 8 blocks have runs that count
- yes: accepted: 504 of 504 against 504 of 504 of the baseline. The difference is 0.0% (from -1.0% to 1.0%, at 97.5%), and it may be 5.0% worse
- NO: \`tvc\_ms\` is 0.79x (from 0.78x to 0.80x, at 97.5%) as good, which improves it by -26.5% (from -28.4% to -24.4%, at 97.5%). More than 5.0% was asked
- yes: an accepted task costs 1.00x (from 1.00x to 1.00x, at 97.5%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

### \[SIMULATED\] a shared server, in the tasks to develop with: reject

- yes: 8 blocks have runs that count
- yes: accepted: 504 of 504 against 504 of 504 of the baseline. The difference is 0.0% (from -1.0% to 1.0%, at 97.5%), and it may be 5.0% worse
- NO: \`tvc\_ms\` is 0.96x (from 0.95x to 0.97x, at 97.5%) as good, which improves it by -4.5% (from -5.6% to -2.9%, at 97.5%). More than 5.0% was asked
- yes: an accepted task costs 1.00x (from 1.00x to 1.00x, at 97.5%) as much, and it may cost 1.10x
- the provider was simulated: this says nothing about the quality of the work

- there are 2 candidates, so each interval is at 97.50% for all of them together to be at 95%

### \[SIMULATED\] Arms, by tvc\_ms

| arm | role | accepted | success | repetitions | median | p95 | p99 | left out |
|---|---|---:|---|---:|---|---:|---:|---:|
| no server | baseline | 504 of 504 | 100% \[99.2% to 100%\] | 8 | 24.7 s \[24.5 s to 25.1 s\] | 27.1 s | 27.6 s | 0 |
| a server for each | candidate | 504 of 504 | 100% \[99.2% to 100%\] | 8 | 36.2 s \[35.4 s to 36.7 s\] | 39.5 s | 39.7 s | 0 |
| a shared server | candidate | 504 of 504 | 100% \[99.2% to 100%\] | 8 | 27.8 s \[26.8 s to 28.2 s\] | 30.7 s | 31.2 s | 0 |

### \[SIMULATED\] How spread they are, and what they cost

| arm | min | max | IQR | MAD | mean, failures inside | cost/accepted | tokens/accepted | accepted/hour | outcomes |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---|
| no server | 1.2 s | 27.7 s | 17.6 s | 2.93 s | 7.15 s | \$0.0364 | 112,478 | \~5,284/h | 504 accepted |
| a server for each | 1.33 s | 39.8 s | 27.1 s | 3.57 s | 9.93 s | \$0.0364 | 112,478 | \~3,808/h | 504 accepted |
| a shared server | 1.19 s | 31.3 s | 20.8 s | 3.45 s | 7.83 s | \$0.0364 | 112,478 | \~4,829/h | 504 accepted |

### \[SIMULATED\] a server for each against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 8 of 8 | 8 of 8 | 1.23 s | 1.39 s | 0.89x \[0.87x to 0.94x\] | 0.90x \[0.88x to 0.93x\] |
| SIM-01, 2 at once | 16 of 16 | 16 of 16 | 1.28 s | 1.51 s | 0.85x \[0.80x to 0.88x\] | 0.84x \[0.80x to 0.87x\] |
| SIM-01, 4 at once | 32 of 32 | 32 of 32 | 1.78 s | 2.18 s | 0.81x \[0.78x to 0.83x\] | 0.80x \[0.78x to 0.82x\] |
| SIM-01, 8 at once | 64 of 64 | 64 of 64 | 3.63 s | 4.72 s | 0.77x \[0.74x to 0.81x\] | 0.77x \[0.75x to 0.79x\] |
| SIM-01, 16 at once | 128 of 128 | 128 of 128 | 8.83 s | 11.8 s | 0.75x \[0.71x to 0.79x\] | 0.75x \[0.72x to 0.79x\] |
| SIM-01, 32 at once | 256 of 256 | 256 of 256 | 26.1 s | 37.8 s | 0.69x \[0.66x to 0.71x\] | 0.69x \[0.67x to 0.70x\] |
| all, geometric mean | 504 of 504 | 504 of 504 |  |  | 0.79x \[0.78x to 0.80x\] | 0.79x \[0.78x to 0.80x\] |

### \[SIMULATED\] a shared server against the baseline, in the tasks to develop with, task by task

| task | accepted, baseline | accepted, candidate | median, baseline | median, candidate | times better | with the failures inside |
|---|---:|---:|---:|---:|---|---|
| SIM-01 | 8 of 8 | 8 of 8 | 1.23 s | 1.24 s | 1.00x \[0.96x to 1.05x\] | 1.00x \[0.95x to 1.04x\] |
| SIM-01, 2 at once | 16 of 16 | 16 of 16 | 1.28 s | 1.31 s | 0.98x \[0.93x to 1.01x\] | 0.97x \[0.92x to 0.99x\] |
| SIM-01, 4 at once | 32 of 32 | 32 of 32 | 1.78 s | 1.83 s | 0.97x \[0.94x to 1.00x\] | 0.97x \[0.94x to 1.00x\] |
| SIM-01, 8 at once | 64 of 64 | 64 of 64 | 3.63 s | 3.74 s | 0.97x \[0.94x to 1.01x\] | 0.97x \[0.94x to 0.99x\] |
| SIM-01, 16 at once | 128 of 128 | 128 of 128 | 8.83 s | 9.3 s | 0.95x \[0.92x to 0.98x\] | 0.95x \[0.93x to 0.99x\] |
| SIM-01, 32 at once | 256 of 256 | 256 of 256 | 26.1 s | 29.6 s | 0.88x \[0.86x to 0.91x\] | 0.88x \[0.86x to 0.91x\] |
| all, geometric mean | 504 of 504 | 504 of 504 |  |  | 0.96x \[0.95x to 0.97x\] | 0.96x \[0.95x to 0.97x\] |

### \[SIMULATED\] How the machine was

| arm | processors, median | memory, median of the most | swap, median of the most | memory pressure, the worst | heat, the worst | temperature, the most |
|---|---:|---:|---:|---|---|---:|
| no server | 99.9% | 2.27 GiB | 0 B | normal in all 504 | unknown | unknown |
| a server for each | 99.9% | 3.76 GiB | 0 B | normal in all 504 | unknown | unknown |
| a shared server | 99.9% | 2.33 GiB | 0 B | normal in all 504 | unknown | unknown |

### \[SIMULATED\] By how many ran at once

| arm | at once | accepted | accepted/hour | median | throttled | backoff\_ms | cpu\_ratio | memory\_used\_bytes | swap\_used\_bytes | memory\_pressure\_worst | thermal\_worst |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| no server | 1 | 8 of 8 | \~2,890/h | 1.23 s | 0 | 0 ms | 31.8% | 1.31 GiB | 0 B | normal | unknown |
| no server | 2 | 16 of 16 | \~5,593/h | 1.28 s | 0 | 0 ms | 65.2% | 1.26 GiB | 0 B | normal | unknown |
| no server | 4 | 32 of 32 | \~8,078/h | 1.78 s | 0 | 0 ms | 91.5% | 1.4 GiB | 0 B | normal | unknown |
| no server | 8 | 64 of 64 | \~7,890/h | 3.63 s | 0 | 0 ms | 99% | 1.48 GiB | 0 B | normal | unknown |
| no server | 16 | 128 of 128 | \~6,514/h | 8.83 s | 0 | 0 ms | 99.9% | 1.76 GiB | 0 B | normal | unknown |
| no server | 32 | 256 of 256 | \~4,412/h | 26.1 s | 0 | 0 ms | 100% | 2.32 GiB | 0 B | normal | unknown |
| a server for each | 1 | 8 of 8 | \~2,605/h | 1.39 s | 0 | 0 ms | 35% | 1.32 GiB | 0 B | normal | unknown |
| a server for each | 2 | 16 of 16 | \~4,720/h | 1.51 s | 0 | 0 ms | 67.8% | 1.37 GiB | 0 B | normal | unknown |
| a server for each | 4 | 32 of 32 | \~6,483/h | 2.18 s | 0 | 0 ms | 87.1% | 1.5 GiB | 0 B | normal | unknown |
| a server for each | 8 | 64 of 64 | \~6,100/h | 4.72 s | 0 | 0 ms | 99.4% | 1.82 GiB | 0 B | normal | unknown |
| a server for each | 16 | 128 of 128 | \~4,893/h | 11.8 s | 0 | 0 ms | 99.9% | 2.51 GiB | 0 B | normal | unknown |
| a server for each | 32 | 256 of 256 | \~3,036/h | 37.8 s | 0 | 0 ms | 100% | 3.8 GiB | 0 B | normal | unknown |
| a shared server | 1 | 8 of 8 | \~2,891/h | 1.24 s | 0 | 0 ms | 40.8% | 1.31 GiB | 0 B | normal | unknown |
| a shared server | 2 | 16 of 16 | \~5,424/h | 1.31 s | 0 | 0 ms | 65.6% | 1.33 GiB | 0 B | normal | unknown |
| a shared server | 4 | 32 of 32 | \~7,868/h | 1.83 s | 0 | 0 ms | 92.4% | 1.33 GiB | 0 B | normal | unknown |
| a shared server | 8 | 64 of 64 | \~7,649/h | 3.74 s | 0 | 0 ms | 99.2% | 1.49 GiB | 0 B | normal | unknown |
| a shared server | 16 | 128 of 128 | \~6,208/h | 9.3 s | 0 | 0 ms | 99.9% | 1.82 GiB | 0 B | normal | unknown |
| a shared server | 32 | 256 of 256 | \~3,903/h | 29.6 s | 0 | 0 ms | 100% | 2.38 GiB | 0 B | normal | unknown |

### \[SIMULATED\] Other metrics: medians of accepted runs

| metric | no server | a server for each | a shared server |
|---|---:|---:|---:|
| agents | 0 | 0 | 0 |
| agents\_peak | 0 | 0 | 0 |
| cache\_read\_tokens | 110,000 | 110,000 | 110,000 |
| cache\_share | 98% | 98% | 98% |
| cache\_write\_tokens | 0 | 0 | 0 |
| cost\_usd | \$0.0364 | \$0.0364 | \$0.0364 |
| cpu\_ratio | 99.9% | 99.9% | 99.9% |
| first\_delivery\_ms | 24 s | 35.1 s | 27 s |
| input\_tokens | 2,200 | 2,200 | 2,200 |
| max\_rss\_bytes | 228 MiB | 327 MiB | 243 MiB |
| memory\_pressure\_ratio | 0% | 0% | 0% |
| memory\_pressure\_worst | normal | normal | normal |
| memory\_used\_bytes | 2.27 GiB | 3.76 GiB | 2.33 GiB |
| output\_tokens | 278 | 278 | 278 |
| phase\_generation\_ms | 572 ms | 59.2 ms | 53.7 ms |
| phase\_hooks\_ms | 0 ms | 0 ms | 0 ms |
| phase\_mcp\_ms | 0 ms | 10.8 s | 5.35 s |
| phase\_runtime\_ms | 4.24 s | 1.16 s | 1.23 s |
| phase\_tools\_ms | 16.9 s | 20.4 s | 18.6 s |
| phase\_waiting\_ms | 790 ms | 137 ms | 152 ms |
| requests | 22 | 22 | 22 |
| requests\_failed | 0 | 0 | 0 |
| retries | 0 | 0 | 0 |
| swap\_used\_bytes | 0 B | 0 B | 0 B |
| throttled | 0 | 0 | 0 |
| tps\_active | 142/s | 102/s | 118/s |
| tps\_task | 11.3/s | 7.69/s | 10/s |
| ttft\_ms\_p50 | 30 ms | 37.5 ms | 32.5 ms |
| ttft\_ms\_p95 | 55.3 ms | 69.5 ms | 61.9 ms |
| validation\_ms | 38 ms | 41.1 ms | 41.9 ms |

### \[SIMULATED\] Every run

| block | order | arm | task | outcome | value | run | what happened |
|---:|---:|---|---|---|---:|---|---|
| 0 | 3 | a server for each | SIM-01, 8 at once | accepted | 4.99 s | r-20261224T224623-b0645324 |  |
| 0 | 3 | a server for each | SIM-01, 8 at once | accepted | 4.86 s | r-20261224T224623-c5784aff |  |
| 0 | 3 | a server for each | SIM-01, 8 at once | accepted | 4.78 s | r-20261224T224623-eccd5e55 |  |
| 0 | 3 | a server for each | SIM-01, 8 at once | accepted | 5.07 s | r-20261224T224623-5b58de17 |  |
| 0 | 3 | a server for each | SIM-01, 8 at once | accepted | 4.77 s | r-20261224T224623-0defc0b3 |  |
| 0 | 3 | a server for each | SIM-01, 8 at once | accepted | 5.04 s | r-20261224T224623-69ccca42 |  |
| 0 | 3 | a server for each | SIM-01, 8 at once | accepted | 4.87 s | r-20261224T224623-35868d04 |  |
| 0 | 3 | a server for each | SIM-01, 8 at once | accepted | 5 s | r-20261224T224623-8606d1a4 |  |
| 0 | 4 | a server for each | SIM-01, 2 at once | accepted | 1.46 s | r-20261224T224628-e9e55dbd |  |
| 0 | 4 | a server for each | SIM-01, 2 at once | accepted | 1.52 s | r-20261224T224628-35e6746f |  |
| 0 | 5 | a server for each | SIM-01, 16 at once | accepted | 10.9 s | r-20261224T224630-076d43dc |  |
| 0 | 5 | a server for each | SIM-01, 16 at once | accepted | 11 s | r-20261224T224630-861320ee |  |
| 0 | 5 | a server for each | SIM-01, 16 at once | accepted | 10.8 s | r-20261224T224630-f9294f83 |  |
| 0 | 5 | a server for each | SIM-01, 16 at once | accepted | 10.4 s | r-20261224T224630-b017bfa1 |  |
| 0 | 5 | a server for each | SIM-01, 16 at once | accepted | 11 s | r-20261224T224630-ff29b607 |  |
| 0 | 5 | a server for each | SIM-01, 16 at once | accepted | 10.6 s | r-20261224T224630-c0ed33df |  |
| 0 | 5 | a server for each | SIM-01, 16 at once | accepted | 10.8 s | r-20261224T224630-22ba8665 |  |
| 0 | 5 | a server for each | SIM-01, 16 at once | accepted | 10.6 s | r-20261224T224630-de62c2de |  |
| 0 | 5 | a server for each | SIM-01, 16 at once | accepted | 10.9 s | r-20261224T224630-97cb765f |  |
| 0 | 5 | a server for each | SIM-01, 16 at once | accepted | 11.1 s | r-20261224T224630-4601ba04 |  |
| 0 | 5 | a server for each | SIM-01, 16 at once | accepted | 10.9 s | r-20261224T224630-9fb6d559 |  |
| 0 | 5 | a server for each | SIM-01, 16 at once | accepted | 10.9 s | r-20261224T224630-b29ccdfa |  |
| 0 | 5 | a server for each | SIM-01, 16 at once | accepted | 10.5 s | r-20261224T224630-feefda5f |  |
| 0 | 5 | a server for each | SIM-01, 16 at once | accepted | 11 s | r-20261224T224630-cb0e5a14 |  |
| 0 | 5 | a server for each | SIM-01, 16 at once | accepted | 10.9 s | r-20261224T224630-8ca99af5 |  |
| 0 | 5 | a server for each | SIM-01, 16 at once | accepted | 10.9 s | r-20261224T224630-aa299716 |  |
| 0 | 6 | no server | SIM-01 | accepted | 1.23 s | r-20261224T224641-cd9254a7 |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.5 s | r-20261224T224643-54ef3b5d |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.7 s | r-20261224T224643-1ceea3c6 |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.8 s | r-20261224T224643-c28a0340 |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.7 s | r-20261224T224643-a5189af5 |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.6 s | r-20261224T224643-18f5c917 |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.8 s | r-20261224T224643-ce3b9acd |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.7 s | r-20261224T224643-67ccc035 |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.8 s | r-20261224T224643-ed79dd01 |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.6 s | r-20261224T224643-bb379b58 |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.4 s | r-20261224T224643-5eaa2f4c |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 26.8 s | r-20261224T224643-b98e1286 |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.8 s | r-20261224T224643-284598a5 |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.2 s | r-20261224T224643-2fd7744d |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 28.6 s | r-20261224T224643-b75d59c3 |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.9 s | r-20261224T224643-d4d98a75 |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.3 s | r-20261224T224643-2d880c81 |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29 s | r-20261224T224643-600e3317 |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.5 s | r-20261224T224643-6105e929 |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.6 s | r-20261224T224643-9a5c3acf |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.6 s | r-20261224T224643-c09bdbb1 |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.7 s | r-20261224T224643-f5db646f |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.7 s | r-20261224T224643-9ef947da |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 28.5 s | r-20261224T224643-92190b9f |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.4 s | r-20261224T224643-5e89deef |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.5 s | r-20261224T224643-7fb038c9 |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.7 s | r-20261224T224643-ea27f5bf |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.6 s | r-20261224T224643-f71f101f |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.4 s | r-20261224T224643-32986154 |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.4 s | r-20261224T224643-99152306 |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.6 s | r-20261224T224643-ba1a316f |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.5 s | r-20261224T224643-3a9b78b0 |  |
| 0 | 7 | a shared server | SIM-01, 32 at once | accepted | 29.5 s | r-20261224T224643-6a440b05 |  |
| 0 | 8 | no server | SIM-01, 16 at once | accepted | 8.67 s | r-20261224T224713-b9134aec |  |
| 0 | 8 | no server | SIM-01, 16 at once | accepted | 8.7 s | r-20261224T224713-3daa9b4c |  |
| 0 | 8 | no server | SIM-01, 16 at once | accepted | 8.57 s | r-20261224T224713-48bf84ff |  |
| 0 | 8 | no server | SIM-01, 16 at once | accepted | 9.22 s | r-20261224T224713-a5d1f314 |  |
| 0 | 8 | no server | SIM-01, 16 at once | accepted | 8.8 s | r-20261224T224713-05604c89 |  |
| 0 | 8 | no server | SIM-01, 16 at once | accepted | 8.45 s | r-20261224T224713-5ecdfecc |  |
| 0 | 8 | no server | SIM-01, 16 at once | accepted | 9.13 s | r-20261224T224713-100f21db |  |
| 0 | 8 | no server | SIM-01, 16 at once | accepted | 8.9 s | r-20261224T224713-b216fe77 |  |
| 0 | 8 | no server | SIM-01, 16 at once | accepted | 8.79 s | r-20261224T224713-c6f27f75 |  |
| 0 | 8 | no server | SIM-01, 16 at once | accepted | 9.04 s | r-20261224T224713-e1e5c490 |  |
| 0 | 8 | no server | SIM-01, 16 at once | accepted | 8.56 s | r-20261224T224713-21a67242 |  |
| 0 | 8 | no server | SIM-01, 16 at once | accepted | 8.87 s | r-20261224T224713-c16e9e89 |  |
| 0 | 8 | no server | SIM-01, 16 at once | accepted | 8.78 s | r-20261224T224713-01696eab |  |
| 0 | 8 | no server | SIM-01, 16 at once | accepted | 9.09 s | r-20261224T224713-3887e626 |  |
| 0 | 8 | no server | SIM-01, 16 at once | accepted | 9.12 s | r-20261224T224713-e7c516d4 |  |
| 0 | 8 | no server | SIM-01, 16 at once | accepted | 8.71 s | r-20261224T224713-58395391 |  |
| 0 | 9 | no server | SIM-01, 4 at once | accepted | 1.79 s | r-20261224T224723-2555fb67 |  |
| 0 | 9 | no server | SIM-01, 4 at once | accepted | 1.79 s | r-20261224T224723-09fd4be9 |  |
| 0 | 9 | no server | SIM-01, 4 at once | accepted | 1.74 s | r-20261224T224723-744dd4e0 |  |
| 0 | 9 | no server | SIM-01, 4 at once | accepted | 1.78 s | r-20261224T224723-507c57a5 |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 36.9 s | r-20261224T224725-0fb9b0c5 |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 36.3 s | r-20261224T224725-1d9b28cf |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 36.3 s | r-20261224T224725-f6465a32 |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 36.8 s | r-20261224T224725-76d6cf81 |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 37 s | r-20261224T224725-1626bdc2 |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 37.2 s | r-20261224T224725-328ad30f |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 36.4 s | r-20261224T224725-c46799a6 |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 37.1 s | r-20261224T224725-654246a7 |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 37.2 s | r-20261224T224725-ca813dda |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 37.1 s | r-20261224T224725-7aa88d40 |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 37.1 s | r-20261224T224725-6cc174f5 |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 37.2 s | r-20261224T224725-a8f92b1c |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 36.8 s | r-20261224T224725-f1113b8e |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 37.1 s | r-20261224T224725-47c44a5b |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 36.8 s | r-20261224T224725-acf3aadc |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 36.2 s | r-20261224T224725-f349457a |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 37.1 s | r-20261224T224725-2f007d25 |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 36.6 s | r-20261224T224725-44d13247 |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 36.4 s | r-20261224T224725-c4715119 |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 36.8 s | r-20261224T224725-c2074b7b |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 36.7 s | r-20261224T224725-1e199e19 |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 36.9 s | r-20261224T224725-c38513c1 |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 36.8 s | r-20261224T224725-bcb0d2ac |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 36.7 s | r-20261224T224725-ee5f1719 |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 36.9 s | r-20261224T224725-501447d6 |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 36.8 s | r-20261224T224725-2f34a4d6 |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 36.5 s | r-20261224T224725-55a4cc0f |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 36.9 s | r-20261224T224725-9081d3be |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 36.9 s | r-20261224T224725-c8e3e2b1 |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 36.9 s | r-20261224T224725-a7ee017d |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 36.9 s | r-20261224T224725-919fd3cf |  |
| 0 | 10 | a server for each | SIM-01, 32 at once | accepted | 36.7 s | r-20261224T224725-ba345350 |  |
| 0 | 11 | a server for each | SIM-01, 4 at once | accepted | 2.15 s | r-20261224T224803-c8c5143f |  |
| 0 | 11 | a server for each | SIM-01, 4 at once | accepted | 2.26 s | r-20261224T224803-227cf678 |  |
| 0 | 11 | a server for each | SIM-01, 4 at once | accepted | 2.17 s | r-20261224T224803-d33034a3 |  |
| 0 | 11 | a server for each | SIM-01, 4 at once | accepted | 2.15 s | r-20261224T224803-1c0e3c28 |  |
| 0 | 12 | no server | SIM-01, 2 at once | accepted | 1.27 s | r-20261224T224805-3eeceedd |  |
| 0 | 12 | no server | SIM-01, 2 at once | accepted | 1.25 s | r-20261224T224805-9c29d8e9 |  |
| 0 | 13 | no server | SIM-01, 8 at once | accepted | 3.86 s | r-20261224T224806-74155d1f |  |
| 0 | 13 | no server | SIM-01, 8 at once | accepted | 3.77 s | r-20261224T224806-7088d9d9 |  |
| 0 | 13 | no server | SIM-01, 8 at once | accepted | 3.77 s | r-20261224T224806-cfb8dabc |  |
| 0 | 13 | no server | SIM-01, 8 at once | accepted | 3.75 s | r-20261224T224806-8fd99087 |  |
| 0 | 13 | no server | SIM-01, 8 at once | accepted | 3.61 s | r-20261224T224806-50f1aa31 |  |
| 0 | 13 | no server | SIM-01, 8 at once | accepted | 3.78 s | r-20261224T224806-041c01b3 |  |
| 0 | 13 | no server | SIM-01, 8 at once | accepted | 3.7 s | r-20261224T224806-ce920026 |  |
| 0 | 13 | no server | SIM-01, 8 at once | accepted | 3.65 s | r-20261224T224806-14c4b1b0 |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T224810-a0b78d5b |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.7 s | r-20261224T224810-baf0f5d4 |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.9 s | r-20261224T224810-5d0057f2 |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 24.9 s | r-20261224T224810-48b48406 |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25 s | r-20261224T224810-08503698 |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.7 s | r-20261224T224810-1c9d7d05 |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.3 s | r-20261224T224810-71101fb0 |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T224810-dde71f28 |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.7 s | r-20261224T224810-67e7786d |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.7 s | r-20261224T224810-8eb37dc9 |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.7 s | r-20261224T224810-b2067be9 |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T224810-7478b71e |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.7 s | r-20261224T224810-bb1f3d67 |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.4 s | r-20261224T224810-cefd4263 |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.6 s | r-20261224T224810-61edefd6 |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.6 s | r-20261224T224810-6075b268 |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.6 s | r-20261224T224810-7c2ab197 |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.7 s | r-20261224T224810-70a9e32b |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25 s | r-20261224T224810-fafd3adb |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.7 s | r-20261224T224810-3bf80ca6 |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.7 s | r-20261224T224810-b442ccac |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.6 s | r-20261224T224810-fd349474 |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T224810-249f664d |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.7 s | r-20261224T224810-69db1faf |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.6 s | r-20261224T224810-9763e1cb |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.6 s | r-20261224T224810-379a9894 |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.5 s | r-20261224T224810-c3ff666b |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.6 s | r-20261224T224810-0243fd49 |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.3 s | r-20261224T224810-c20513f1 |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.4 s | r-20261224T224810-7493e4ec |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.5 s | r-20261224T224810-8ab5679c |  |
| 0 | 14 | no server | SIM-01, 32 at once | accepted | 25.5 s | r-20261224T224810-731ad9be |  |
| 0 | 15 | a shared server | SIM-01, 2 at once | accepted | 1.43 s | r-20261224T224837-b0b48033 |  |
| 0 | 15 | a shared server | SIM-01, 2 at once | accepted | 1.41 s | r-20261224T224837-fda91688 |  |
| 0 | 16 | a shared server | SIM-01 | accepted | 1.22 s | r-20261224T224839-e6bcfcd5 |  |
| 0 | 17 | a shared server | SIM-01, 4 at once | accepted | 1.84 s | r-20261224T224840-f5132f66 |  |
| 0 | 17 | a shared server | SIM-01, 4 at once | accepted | 1.79 s | r-20261224T224840-6f34e21b |  |
| 0 | 17 | a shared server | SIM-01, 4 at once | accepted | 1.84 s | r-20261224T224840-d3dc0677 |  |
| 0 | 17 | a shared server | SIM-01, 4 at once | accepted | 1.8 s | r-20261224T224840-a07c6a67 |  |
| 0 | 18 | a shared server | SIM-01, 8 at once | accepted | 3.76 s | r-20261224T224842-e50eeb1c |  |
| 0 | 18 | a shared server | SIM-01, 8 at once | accepted | 3.72 s | r-20261224T224842-123d36cf |  |
| 0 | 18 | a shared server | SIM-01, 8 at once | accepted | 3.8 s | r-20261224T224842-03789acd |  |
| 0 | 18 | a shared server | SIM-01, 8 at once | accepted | 3.64 s | r-20261224T224842-f476a824 |  |
| 0 | 18 | a shared server | SIM-01, 8 at once | accepted | 3.64 s | r-20261224T224842-13c764c7 |  |
| 0 | 18 | a shared server | SIM-01, 8 at once | accepted | 3.67 s | r-20261224T224842-12e28214 |  |
| 0 | 18 | a shared server | SIM-01, 8 at once | accepted | 3.67 s | r-20261224T224842-beaacbfc |  |
| 0 | 18 | a shared server | SIM-01, 8 at once | accepted | 3.64 s | r-20261224T224842-6d0f4426 |  |
| 0 | 19 | a shared server | SIM-01, 16 at once | accepted | 9.51 s | r-20261224T224846-b68bec22 |  |
| 0 | 19 | a shared server | SIM-01, 16 at once | accepted | 9.63 s | r-20261224T224846-a05b46ab |  |
| 0 | 19 | a shared server | SIM-01, 16 at once | accepted | 9.34 s | r-20261224T224846-ce666f87 |  |
| 0 | 19 | a shared server | SIM-01, 16 at once | accepted | 9.47 s | r-20261224T224846-3b08f006 |  |
| 0 | 19 | a shared server | SIM-01, 16 at once | accepted | 8.83 s | r-20261224T224846-a10f9ef2 |  |
| 0 | 19 | a shared server | SIM-01, 16 at once | accepted | 9.48 s | r-20261224T224846-d85829fa |  |
| 0 | 19 | a shared server | SIM-01, 16 at once | accepted | 8.97 s | r-20261224T224846-6ccb08fb |  |
| 0 | 19 | a shared server | SIM-01, 16 at once | accepted | 9.55 s | r-20261224T224846-7299da12 |  |
| 0 | 19 | a shared server | SIM-01, 16 at once | accepted | 9.13 s | r-20261224T224846-3bcea541 |  |
| 0 | 19 | a shared server | SIM-01, 16 at once | accepted | 9.48 s | r-20261224T224846-97206309 |  |
| 0 | 19 | a shared server | SIM-01, 16 at once | accepted | 9.51 s | r-20261224T224846-f3084797 |  |
| 0 | 19 | a shared server | SIM-01, 16 at once | accepted | 9.34 s | r-20261224T224846-012b3df8 |  |
| 0 | 19 | a shared server | SIM-01, 16 at once | accepted | 8.84 s | r-20261224T224846-8cebef98 |  |
| 0 | 19 | a shared server | SIM-01, 16 at once | accepted | 9.55 s | r-20261224T224846-c182970c |  |
| 0 | 19 | a shared server | SIM-01, 16 at once | accepted | 9.48 s | r-20261224T224846-7688494d |  |
| 0 | 19 | a shared server | SIM-01, 16 at once | accepted | 9.52 s | r-20261224T224846-1e826324 |  |
| 0 | 20 | a server for each | SIM-01 | accepted | 1.33 s | r-20261224T224856-876b0253 |  |
| 1 | 21 | no server | SIM-01, 2 at once | accepted | 1.27 s | r-20261224T224857-2f377a99 |  |
| 1 | 21 | no server | SIM-01, 2 at once | accepted | 1.27 s | r-20261224T224857-e0e7e0a7 |  |
| 1 | 22 | a server for each | SIM-01, 4 at once | accepted | 2.14 s | r-20261224T224858-d270e0bb |  |
| 1 | 22 | a server for each | SIM-01, 4 at once | accepted | 2.07 s | r-20261224T224858-f8584e2c |  |
| 1 | 22 | a server for each | SIM-01, 4 at once | accepted | 2.1 s | r-20261224T224858-ecbcda85 |  |
| 1 | 22 | a server for each | SIM-01, 4 at once | accepted | 2.14 s | r-20261224T224858-7ed6bc33 |  |
| 1 | 23 | a server for each | SIM-01 | accepted | 1.39 s | r-20261224T224901-4729c917 |  |
| 1 | 24 | a server for each | SIM-01, 2 at once | accepted | 1.44 s | r-20261224T224902-33f813eb |  |
| 1 | 24 | a server for each | SIM-01, 2 at once | accepted | 1.45 s | r-20261224T224902-e212c548 |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.1 s | r-20261224T224904-07278783 |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 24.5 s | r-20261224T224904-c902e577 |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T224904-7b5c5e0d |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.5 s | r-20261224T224904-9bd57ed1 |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.5 s | r-20261224T224904-744dc07c |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.7 s | r-20261224T224904-8340ffe9 |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T224904-3e006f05 |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T224904-e1e6fd1b |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.9 s | r-20261224T224904-bc6a1a14 |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T224904-2420c85b |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.9 s | r-20261224T224904-e724aac7 |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.6 s | r-20261224T224904-96811591 |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T224904-868e7b60 |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.9 s | r-20261224T224904-aa1aca03 |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T224904-0960ba06 |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.6 s | r-20261224T224904-9ced765f |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T224904-cfd6317b |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T224904-ab9651dd |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.5 s | r-20261224T224904-c5f59979 |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 24.7 s | r-20261224T224904-a22f1a70 |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.7 s | r-20261224T224904-d5989234 |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T224904-9398e72b |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T224904-f456a770 |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.7 s | r-20261224T224904-c79c111e |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.6 s | r-20261224T224904-dc5832ee |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.3 s | r-20261224T224904-f9a3c309 |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.7 s | r-20261224T224904-1f7163ea |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.6 s | r-20261224T224904-2a12a208 |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.5 s | r-20261224T224904-5f49ceda |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.6 s | r-20261224T224904-87b3dfe5 |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.5 s | r-20261224T224904-cc72dcba |  |
| 1 | 25 | no server | SIM-01, 32 at once | accepted | 25.5 s | r-20261224T224904-5d00c2bd |  |
| 1 | 26 | a server for each | SIM-01, 16 at once | accepted | 11.4 s | r-20261224T224930-8459f2d6 |  |
| 1 | 26 | a server for each | SIM-01, 16 at once | accepted | 11.1 s | r-20261224T224930-d7bed454 |  |
| 1 | 26 | a server for each | SIM-01, 16 at once | accepted | 11 s | r-20261224T224930-e5c11216 |  |
| 1 | 26 | a server for each | SIM-01, 16 at once | accepted | 11.3 s | r-20261224T224930-bca010b4 |  |
| 1 | 26 | a server for each | SIM-01, 16 at once | accepted | 11.3 s | r-20261224T224930-5d826dd6 |  |
| 1 | 26 | a server for each | SIM-01, 16 at once | accepted | 11.3 s | r-20261224T224930-74468beb |  |
| 1 | 26 | a server for each | SIM-01, 16 at once | accepted | 11.3 s | r-20261224T224930-02cdc4da |  |
| 1 | 26 | a server for each | SIM-01, 16 at once | accepted | 11.4 s | r-20261224T224930-f6467af7 |  |
| 1 | 26 | a server for each | SIM-01, 16 at once | accepted | 11.2 s | r-20261224T224930-fef8e732 |  |
| 1 | 26 | a server for each | SIM-01, 16 at once | accepted | 10.7 s | r-20261224T224930-8459500b |  |
| 1 | 26 | a server for each | SIM-01, 16 at once | accepted | 11.3 s | r-20261224T224930-4d42a75e |  |
| 1 | 26 | a server for each | SIM-01, 16 at once | accepted | 11.2 s | r-20261224T224930-c4cdf980 |  |
| 1 | 26 | a server for each | SIM-01, 16 at once | accepted | 10.8 s | r-20261224T224930-a05bfc74 |  |
| 1 | 26 | a server for each | SIM-01, 16 at once | accepted | 11.1 s | r-20261224T224930-c8091198 |  |
| 1 | 26 | a server for each | SIM-01, 16 at once | accepted | 11.2 s | r-20261224T224930-337709cf |  |
| 1 | 26 | a server for each | SIM-01, 16 at once | accepted | 11.3 s | r-20261224T224930-81dc623e |  |
| 1 | 27 | a shared server | SIM-01, 4 at once | accepted | 1.77 s | r-20261224T224942-c968e2ff |  |
| 1 | 27 | a shared server | SIM-01, 4 at once | accepted | 1.74 s | r-20261224T224942-74ff72d6 |  |
| 1 | 27 | a shared server | SIM-01, 4 at once | accepted | 1.78 s | r-20261224T224942-fe4507f0 |  |
| 1 | 27 | a shared server | SIM-01, 4 at once | accepted | 1.9 s | r-20261224T224942-f6c26c79 |  |
| 1 | 28 | a shared server | SIM-01, 8 at once | accepted | 3.71 s | r-20261224T224944-58332d16 |  |
| 1 | 28 | a shared server | SIM-01, 8 at once | accepted | 3.5 s | r-20261224T224944-6b2b02fe |  |
| 1 | 28 | a shared server | SIM-01, 8 at once | accepted | 3.55 s | r-20261224T224944-9509f581 |  |
| 1 | 28 | a shared server | SIM-01, 8 at once | accepted | 3.48 s | r-20261224T224944-56603ebb |  |
| 1 | 28 | a shared server | SIM-01, 8 at once | accepted | 3.68 s | r-20261224T224944-41f1ba10 |  |
| 1 | 28 | a shared server | SIM-01, 8 at once | accepted | 3.56 s | r-20261224T224944-4320717c |  |
| 1 | 28 | a shared server | SIM-01, 8 at once | accepted | 3.58 s | r-20261224T224944-69516cb7 |  |
| 1 | 28 | a shared server | SIM-01, 8 at once | accepted | 3.71 s | r-20261224T224944-250441c3 |  |
| 1 | 29 | no server | SIM-01, 16 at once | accepted | 9.07 s | r-20261224T224948-9bd665db |  |
| 1 | 29 | no server | SIM-01, 16 at once | accepted | 8.95 s | r-20261224T224948-5d4130bb |  |
| 1 | 29 | no server | SIM-01, 16 at once | accepted | 8.91 s | r-20261224T224948-c1e809a1 |  |
| 1 | 29 | no server | SIM-01, 16 at once | accepted | 8.7 s | r-20261224T224948-2611ddc6 |  |
| 1 | 29 | no server | SIM-01, 16 at once | accepted | 9.01 s | r-20261224T224948-6f474356 |  |
| 1 | 29 | no server | SIM-01, 16 at once | accepted | 8.97 s | r-20261224T224948-5f72393a |  |
| 1 | 29 | no server | SIM-01, 16 at once | accepted | 9.07 s | r-20261224T224948-ba373539 |  |
| 1 | 29 | no server | SIM-01, 16 at once | accepted | 9.08 s | r-20261224T224948-8d5f0953 |  |
| 1 | 29 | no server | SIM-01, 16 at once | accepted | 8.61 s | r-20261224T224948-3d4e9667 |  |
| 1 | 29 | no server | SIM-01, 16 at once | accepted | 8.84 s | r-20261224T224948-62308eca |  |
| 1 | 29 | no server | SIM-01, 16 at once | accepted | 9.09 s | r-20261224T224948-b3a4d04e |  |
| 1 | 29 | no server | SIM-01, 16 at once | accepted | 8.8 s | r-20261224T224948-554dea33 |  |
| 1 | 29 | no server | SIM-01, 16 at once | accepted | 9.01 s | r-20261224T224948-a3ad6ba8 |  |
| 1 | 29 | no server | SIM-01, 16 at once | accepted | 8.72 s | r-20261224T224948-4b686ff0 |  |
| 1 | 29 | no server | SIM-01, 16 at once | accepted | 8.87 s | r-20261224T224948-878bd004 |  |
| 1 | 29 | no server | SIM-01, 16 at once | accepted | 8.95 s | r-20261224T224948-e1ea2a8c |  |
| 1 | 30 | a shared server | SIM-01 | accepted | 1.19 s | r-20261224T224957-ef9fdc16 |  |
| 1 | 31 | no server | SIM-01, 8 at once | accepted | 3.46 s | r-20261224T224959-af64d8f2 |  |
| 1 | 31 | no server | SIM-01, 8 at once | accepted | 3.61 s | r-20261224T224959-b0c9a9bd |  |
| 1 | 31 | no server | SIM-01, 8 at once | accepted | 3.49 s | r-20261224T224959-e63cef40 |  |
| 1 | 31 | no server | SIM-01, 8 at once | accepted | 3.44 s | r-20261224T224959-de0a18dc |  |
| 1 | 31 | no server | SIM-01, 8 at once | accepted | 3.5 s | r-20261224T224959-692e1590 |  |
| 1 | 31 | no server | SIM-01, 8 at once | accepted | 3.47 s | r-20261224T224959-58d76b67 |  |
| 1 | 31 | no server | SIM-01, 8 at once | accepted | 3.49 s | r-20261224T224959-e677bdd7 |  |
| 1 | 31 | no server | SIM-01, 8 at once | accepted | 3.39 s | r-20261224T224959-6043eae8 |  |
| 1 | 32 | a server for each | SIM-01, 8 at once | accepted | 4.75 s | r-20261224T225002-4cafa1c4 |  |
| 1 | 32 | a server for each | SIM-01, 8 at once | accepted | 4.71 s | r-20261224T225002-e1cbacf9 |  |
| 1 | 32 | a server for each | SIM-01, 8 at once | accepted | 4.21 s | r-20261224T225002-fee040f6 |  |
| 1 | 32 | a server for each | SIM-01, 8 at once | accepted | 4.54 s | r-20261224T225002-6b937b71 |  |
| 1 | 32 | a server for each | SIM-01, 8 at once | accepted | 4.74 s | r-20261224T225002-e9d84fc3 |  |
| 1 | 32 | a server for each | SIM-01, 8 at once | accepted | 4.31 s | r-20261224T225002-b4bebfb1 |  |
| 1 | 32 | a server for each | SIM-01, 8 at once | accepted | 4.23 s | r-20261224T225002-8dc995c3 |  |
| 1 | 32 | a server for each | SIM-01, 8 at once | accepted | 4.79 s | r-20261224T225002-c6530196 |  |
| 1 | 33 | a shared server | SIM-01, 16 at once | accepted | 9.25 s | r-20261224T225007-3a44b91c |  |
| 1 | 33 | a shared server | SIM-01, 16 at once | accepted | 9.39 s | r-20261224T225007-647959d4 |  |
| 1 | 33 | a shared server | SIM-01, 16 at once | accepted | 9.41 s | r-20261224T225007-f7c3799c |  |
| 1 | 33 | a shared server | SIM-01, 16 at once | accepted | 9.02 s | r-20261224T225007-3d89e37e |  |
| 1 | 33 | a shared server | SIM-01, 16 at once | accepted | 9.22 s | r-20261224T225007-62027c2d |  |
| 1 | 33 | a shared server | SIM-01, 16 at once | accepted | 8.89 s | r-20261224T225007-74f56208 |  |
| 1 | 33 | a shared server | SIM-01, 16 at once | accepted | 9.47 s | r-20261224T225007-0c54aa4d |  |
| 1 | 33 | a shared server | SIM-01, 16 at once | accepted | 9.29 s | r-20261224T225007-91b5605c |  |
| 1 | 33 | a shared server | SIM-01, 16 at once | accepted | 9.42 s | r-20261224T225007-95b52105 |  |
| 1 | 33 | a shared server | SIM-01, 16 at once | accepted | 9.17 s | r-20261224T225007-53339fbf |  |
| 1 | 33 | a shared server | SIM-01, 16 at once | accepted | 9.03 s | r-20261224T225007-a267868c |  |
| 1 | 33 | a shared server | SIM-01, 16 at once | accepted | 9.14 s | r-20261224T225007-59a3218c |  |
| 1 | 33 | a shared server | SIM-01, 16 at once | accepted | 9.38 s | r-20261224T225007-2f80809d |  |
| 1 | 33 | a shared server | SIM-01, 16 at once | accepted | 9.39 s | r-20261224T225007-a2f3f72e |  |
| 1 | 33 | a shared server | SIM-01, 16 at once | accepted | 9.31 s | r-20261224T225007-c9a9582e |  |
| 1 | 33 | a shared server | SIM-01, 16 at once | accepted | 9.08 s | r-20261224T225007-f77ecb26 |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 37.4 s | r-20261224T225017-48789ab7 |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 36.7 s | r-20261224T225017-16b18704 |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 37.3 s | r-20261224T225017-bade0c84 |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 36.3 s | r-20261224T225017-acf841c3 |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 37.3 s | r-20261224T225017-1172916e |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 37.4 s | r-20261224T225017-f2280583 |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 37.2 s | r-20261224T225017-28d9d495 |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 37.2 s | r-20261224T225017-485c83e1 |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 37.2 s | r-20261224T225017-1add3974 |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 37.2 s | r-20261224T225017-56fed907 |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 35.4 s | r-20261224T225017-48974399 |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 37.3 s | r-20261224T225017-eb35f50c |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 37.3 s | r-20261224T225017-180fd962 |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 37.4 s | r-20261224T225017-16cded62 |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 36.8 s | r-20261224T225017-a77292ba |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 37.2 s | r-20261224T225017-a9b25e85 |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 36.7 s | r-20261224T225017-90ade32a |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 37.2 s | r-20261224T225017-06d40647 |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 36 s | r-20261224T225017-251e3ded |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 37.1 s | r-20261224T225017-57b4de10 |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 37.2 s | r-20261224T225017-d13aedf8 |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 37 s | r-20261224T225017-2a312e4f |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 37.1 s | r-20261224T225017-9d12049a |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 37.2 s | r-20261224T225017-00f2306a |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 36.9 s | r-20261224T225017-9ebc996a |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 37 s | r-20261224T225017-677d8600 |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 36.9 s | r-20261224T225017-aa4cec9e |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 37.1 s | r-20261224T225017-93115e2b |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 37.2 s | r-20261224T225017-544636aa |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 36.4 s | r-20261224T225017-56aa0a33 |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 37.1 s | r-20261224T225017-c809803b |  |
| 1 | 34 | a server for each | SIM-01, 32 at once | accepted | 37.2 s | r-20261224T225017-370b49a6 |  |
| 1 | 35 | no server | SIM-01 | accepted | 1.24 s | r-20261224T225056-0d3d137c |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 29.3 s | r-20261224T225057-eca140e8 |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 29.2 s | r-20261224T225057-21fab61b |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 29.9 s | r-20261224T225057-4f15d350 |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 29.8 s | r-20261224T225057-65076e34 |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 30 s | r-20261224T225057-8bdf6c62 |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 29.8 s | r-20261224T225057-38d2b4f1 |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 30 s | r-20261224T225057-6d06ce16 |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 30.3 s | r-20261224T225057-14607f2a |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 30.1 s | r-20261224T225057-93aefc43 |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 30.3 s | r-20261224T225057-0fae032f |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 30.2 s | r-20261224T225057-eef80097 |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 30.2 s | r-20261224T225057-b61b9fba |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 30.1 s | r-20261224T225057-37877b10 |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 29.8 s | r-20261224T225057-6486829c |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 30.2 s | r-20261224T225057-160e2835 |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 30 s | r-20261224T225057-e33b9ad5 |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 30.1 s | r-20261224T225057-4b1cc263 |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 30.1 s | r-20261224T225057-4b3ede6a |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 30.2 s | r-20261224T225057-2b8ac0e5 |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 30.1 s | r-20261224T225057-f51c66e4 |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 29.9 s | r-20261224T225057-10982ef1 |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 30 s | r-20261224T225057-36399f40 |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 29.3 s | r-20261224T225057-49d31515 |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 28.6 s | r-20261224T225057-de2b6fc0 |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 29.7 s | r-20261224T225057-5aec639e |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 29.9 s | r-20261224T225057-b4d47c6e |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 29.9 s | r-20261224T225057-28f2e59e |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 30 s | r-20261224T225057-02d14460 |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 30 s | r-20261224T225057-99e69b34 |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 29.7 s | r-20261224T225057-c37604cd |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 29.8 s | r-20261224T225057-eef7794d |  |
| 1 | 36 | a shared server | SIM-01, 32 at once | accepted | 29.8 s | r-20261224T225057-f6412c04 |  |
| 1 | 37 | no server | SIM-01, 4 at once | accepted | 1.79 s | r-20261224T225128-2ff5f01f |  |
| 1 | 37 | no server | SIM-01, 4 at once | accepted | 1.76 s | r-20261224T225128-67459051 |  |
| 1 | 37 | no server | SIM-01, 4 at once | accepted | 1.79 s | r-20261224T225128-b8a5fa85 |  |
| 1 | 37 | no server | SIM-01, 4 at once | accepted | 1.8 s | r-20261224T225128-09986702 |  |
| 1 | 38 | a shared server | SIM-01, 2 at once | accepted | 1.3 s | r-20261224T225130-3f12fb52 |  |
| 1 | 38 | a shared server | SIM-01, 2 at once | accepted | 1.29 s | r-20261224T225130-e044b788 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 26.8 s | r-20261224T225131-ad2d3c16 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.6 s | r-20261224T225131-4525cf6f |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.8 s | r-20261224T225131-83d6e176 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.5 s | r-20261224T225131-930f2029 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.9 s | r-20261224T225131-ca669d64 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.8 s | r-20261224T225131-418c4237 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 27.8 s | r-20261224T225131-5e2c4611 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.8 s | r-20261224T225131-2bca00bb |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.7 s | r-20261224T225131-1f291370 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.8 s | r-20261224T225131-c835cd63 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.8 s | r-20261224T225131-808cf789 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.6 s | r-20261224T225131-6cb850a8 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 27.5 s | r-20261224T225131-e8488db2 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.8 s | r-20261224T225131-92770d28 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.2 s | r-20261224T225131-f8870f49 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.7 s | r-20261224T225131-beb43cf9 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.8 s | r-20261224T225131-a27b12c9 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.6 s | r-20261224T225131-ddc7a8b3 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.6 s | r-20261224T225131-f0dc34bc |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.6 s | r-20261224T225131-af4a6a5c |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.9 s | r-20261224T225131-09e8c602 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.8 s | r-20261224T225131-f501a013 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.9 s | r-20261224T225131-2c046e92 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.6 s | r-20261224T225131-14d9a9eb |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.6 s | r-20261224T225131-77369317 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.3 s | r-20261224T225131-f170d656 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.5 s | r-20261224T225131-66da262f |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.5 s | r-20261224T225131-e26784e6 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.6 s | r-20261224T225131-f8ec3845 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.6 s | r-20261224T225131-272ca077 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.7 s | r-20261224T225131-5f8bd9c5 |  |
| 2 | 39 | a shared server | SIM-01, 32 at once | accepted | 28.7 s | r-20261224T225131-f71538f9 |  |
| 2 | 40 | no server | SIM-01 | accepted | 1.32 s | r-20261224T225201-e9ae4a08 |  |
| 2 | 41 | no server | SIM-01, 4 at once | accepted | 1.85 s | r-20261224T225202-236bb662 |  |
| 2 | 41 | no server | SIM-01, 4 at once | accepted | 1.81 s | r-20261224T225202-812a5c0d |  |
| 2 | 41 | no server | SIM-01, 4 at once | accepted | 1.85 s | r-20261224T225202-fb8604b4 |  |
| 2 | 41 | no server | SIM-01, 4 at once | accepted | 1.8 s | r-20261224T225202-8eb64c82 |  |
| 2 | 42 | a shared server | SIM-01, 2 at once | accepted | 1.32 s | r-20261224T225204-fa82000e |  |
| 2 | 42 | a shared server | SIM-01, 2 at once | accepted | 1.39 s | r-20261224T225204-d38db10e |  |
| 2 | 43 | a server for each | SIM-01, 4 at once | accepted | 2.27 s | r-20261224T225206-69e0aeb6 |  |
| 2 | 43 | a server for each | SIM-01, 4 at once | accepted | 2.32 s | r-20261224T225206-fc6f562f |  |
| 2 | 43 | a server for each | SIM-01, 4 at once | accepted | 2.32 s | r-20261224T225206-0625d08d |  |
| 2 | 43 | a server for each | SIM-01, 4 at once | accepted | 2.26 s | r-20261224T225206-0fa0a9ba |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 37.1 s | r-20261224T225208-5c5b3cee |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 37 s | r-20261224T225208-af7b064d |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 36.9 s | r-20261224T225208-5f986982 |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 34.6 s | r-20261224T225208-830e5fca |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 36.8 s | r-20261224T225208-ecacba04 |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 37.1 s | r-20261224T225208-659d25e2 |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 36.7 s | r-20261224T225208-c8ae592c |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 36.1 s | r-20261224T225208-08f3c3d9 |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 36.7 s | r-20261224T225208-5012e258 |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 36.9 s | r-20261224T225208-be360551 |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 36.8 s | r-20261224T225208-656dea84 |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 36.8 s | r-20261224T225208-69b2ae08 |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 36.7 s | r-20261224T225208-1f5b2b74 |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 36.9 s | r-20261224T225208-0c5e0e9e |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 36.8 s | r-20261224T225208-c0ad28ff |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 36.8 s | r-20261224T225208-4a6a6afa |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 37 s | r-20261224T225208-4ea7a01e |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 36.9 s | r-20261224T225208-032562e1 |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 37 s | r-20261224T225208-8be7b80b |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 36.9 s | r-20261224T225208-2038bddf |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 36.8 s | r-20261224T225208-c48a5240 |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 37 s | r-20261224T225208-4c975c8c |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 36.9 s | r-20261224T225208-ae7f33ec |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 36.9 s | r-20261224T225208-b5d60ac0 |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 36.9 s | r-20261224T225208-b0510dd0 |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 37 s | r-20261224T225208-625bee7b |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 37 s | r-20261224T225208-f6a04ac2 |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 36.5 s | r-20261224T225208-a6c458cc |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 36.9 s | r-20261224T225208-f51ccb33 |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 37 s | r-20261224T225208-8696f3b5 |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 37 s | r-20261224T225208-b6ae6ac5 |  |
| 2 | 44 | a server for each | SIM-01, 32 at once | accepted | 36.7 s | r-20261224T225208-e260d7f5 |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 25.9 s | r-20261224T225246-4e48bcca |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.6 s | r-20261224T225246-462c73b9 |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.4 s | r-20261224T225246-6c8237ce |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.3 s | r-20261224T225246-bef459bf |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.6 s | r-20261224T225246-b28c2a53 |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.1 s | r-20261224T225246-45d98fdd |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.4 s | r-20261224T225246-d0652d77 |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.6 s | r-20261224T225246-32234cce |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.2 s | r-20261224T225246-d3ee8482 |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.1 s | r-20261224T225246-a29cb19b |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.6 s | r-20261224T225246-580e427f |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.3 s | r-20261224T225246-33e146d8 |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.7 s | r-20261224T225246-a8146d87 |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.6 s | r-20261224T225246-cac74804 |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.8 s | r-20261224T225246-fd065f47 |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.6 s | r-20261224T225246-cdd11df5 |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.8 s | r-20261224T225246-3e45a35e |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.5 s | r-20261224T225246-12b8d025 |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.5 s | r-20261224T225246-1f1f1345 |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.4 s | r-20261224T225246-94334697 |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.3 s | r-20261224T225246-c066c4ec |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.4 s | r-20261224T225246-eeb957d5 |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.4 s | r-20261224T225246-24542448 |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.5 s | r-20261224T225246-1aa842be |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.5 s | r-20261224T225246-e5a95149 |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.5 s | r-20261224T225246-9d7787db |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.4 s | r-20261224T225246-ce4087a1 |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.4 s | r-20261224T225246-bfcbf098 |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.6 s | r-20261224T225246-d84f853d |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.4 s | r-20261224T225246-d3248349 |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26 s | r-20261224T225246-615bdc60 |  |
| 2 | 45 | no server | SIM-01, 32 at once | accepted | 26.3 s | r-20261224T225246-4c4645e2 |  |
| 2 | 46 | a shared server | SIM-01, 8 at once | accepted | 4.16 s | r-20261224T225314-a29fcfef |  |
| 2 | 46 | a shared server | SIM-01, 8 at once | accepted | 4.05 s | r-20261224T225314-212bff6b |  |
| 2 | 46 | a shared server | SIM-01, 8 at once | accepted | 4.15 s | r-20261224T225314-90915cc2 |  |
| 2 | 46 | a shared server | SIM-01, 8 at once | accepted | 4.04 s | r-20261224T225314-1d405891 |  |
| 2 | 46 | a shared server | SIM-01, 8 at once | accepted | 4.01 s | r-20261224T225314-ac90c0d8 |  |
| 2 | 46 | a shared server | SIM-01, 8 at once | accepted | 4.08 s | r-20261224T225314-d3eca25c |  |
| 2 | 46 | a shared server | SIM-01, 8 at once | accepted | 4.05 s | r-20261224T225314-0cd64972 |  |
| 2 | 46 | a shared server | SIM-01, 8 at once | accepted | 3.96 s | r-20261224T225314-32ce6802 |  |
| 2 | 47 | a shared server | SIM-01, 4 at once | accepted | 1.79 s | r-20261224T225318-f4a18403 |  |
| 2 | 47 | a shared server | SIM-01, 4 at once | accepted | 1.8 s | r-20261224T225318-9e5234cc |  |
| 2 | 47 | a shared server | SIM-01, 4 at once | accepted | 1.76 s | r-20261224T225318-10feeabf |  |
| 2 | 47 | a shared server | SIM-01, 4 at once | accepted | 1.8 s | r-20261224T225318-f4263be1 |  |
| 2 | 48 | a server for each | SIM-01, 2 at once | accepted | 1.65 s | r-20261224T225320-45da2107 |  |
| 2 | 48 | a server for each | SIM-01, 2 at once | accepted | 1.52 s | r-20261224T225320-57e93040 |  |
| 2 | 49 | a server for each | SIM-01, 16 at once | accepted | 11.9 s | r-20261224T225322-3740ca3c |  |
| 2 | 49 | a server for each | SIM-01, 16 at once | accepted | 12.2 s | r-20261224T225322-25d47774 |  |
| 2 | 49 | a server for each | SIM-01, 16 at once | accepted | 12.4 s | r-20261224T225322-dee0dfb6 |  |
| 2 | 49 | a server for each | SIM-01, 16 at once | accepted | 12.3 s | r-20261224T225322-d1048759 |  |
| 2 | 49 | a server for each | SIM-01, 16 at once | accepted | 12.3 s | r-20261224T225322-8ca72ba7 |  |
| 2 | 49 | a server for each | SIM-01, 16 at once | accepted | 11.8 s | r-20261224T225322-2f822b24 |  |
| 2 | 49 | a server for each | SIM-01, 16 at once | accepted | 12.4 s | r-20261224T225322-a839501a |  |
| 2 | 49 | a server for each | SIM-01, 16 at once | accepted | 12.4 s | r-20261224T225322-035be585 |  |
| 2 | 49 | a server for each | SIM-01, 16 at once | accepted | 12.4 s | r-20261224T225322-1d9b3f8e |  |
| 2 | 49 | a server for each | SIM-01, 16 at once | accepted | 12.4 s | r-20261224T225322-18f470bb |  |
| 2 | 49 | a server for each | SIM-01, 16 at once | accepted | 12 s | r-20261224T225322-20abff7e |  |
| 2 | 49 | a server for each | SIM-01, 16 at once | accepted | 12.2 s | r-20261224T225322-94d80001 |  |
| 2 | 49 | a server for each | SIM-01, 16 at once | accepted | 12.4 s | r-20261224T225322-4c767cdb |  |
| 2 | 49 | a server for each | SIM-01, 16 at once | accepted | 12.2 s | r-20261224T225322-ec67f42e |  |
| 2 | 49 | a server for each | SIM-01, 16 at once | accepted | 12.4 s | r-20261224T225322-9310c3b1 |  |
| 2 | 49 | a server for each | SIM-01, 16 at once | accepted | 12.3 s | r-20261224T225322-8fa06837 |  |
| 2 | 50 | a server for each | SIM-01 | accepted | 1.38 s | r-20261224T225335-a10e764c |  |
| 2 | 51 | a shared server | SIM-01 | accepted | 1.24 s | r-20261224T225336-3a23ed93 |  |
| 2 | 52 | a server for each | SIM-01, 8 at once | accepted | 5.12 s | r-20261224T225337-81fabc1f |  |
| 2 | 52 | a server for each | SIM-01, 8 at once | accepted | 4.92 s | r-20261224T225337-b93512f4 |  |
| 2 | 52 | a server for each | SIM-01, 8 at once | accepted | 4.85 s | r-20261224T225337-0e5b010d |  |
| 2 | 52 | a server for each | SIM-01, 8 at once | accepted | 4.96 s | r-20261224T225337-c5352d1d |  |
| 2 | 52 | a server for each | SIM-01, 8 at once | accepted | 5.06 s | r-20261224T225337-61582d50 |  |
| 2 | 52 | a server for each | SIM-01, 8 at once | accepted | 5.22 s | r-20261224T225337-3aceceb1 |  |
| 2 | 52 | a server for each | SIM-01, 8 at once | accepted | 5.14 s | r-20261224T225337-0de6eca9 |  |
| 2 | 52 | a server for each | SIM-01, 8 at once | accepted | 5.1 s | r-20261224T225337-43a80415 |  |
| 2 | 53 | no server | SIM-01, 16 at once | accepted | 8.51 s | r-20261224T225343-83f74f10 |  |
| 2 | 53 | no server | SIM-01, 16 at once | accepted | 8.17 s | r-20261224T225343-eaacff01 |  |
| 2 | 53 | no server | SIM-01, 16 at once | accepted | 8.71 s | r-20261224T225343-d72b0a33 |  |
| 2 | 53 | no server | SIM-01, 16 at once | accepted | 8.02 s | r-20261224T225343-33413131 |  |
| 2 | 53 | no server | SIM-01, 16 at once | accepted | 8.68 s | r-20261224T225343-7d2147d9 |  |
| 2 | 53 | no server | SIM-01, 16 at once | accepted | 8.77 s | r-20261224T225343-473f3d9f |  |
| 2 | 53 | no server | SIM-01, 16 at once | accepted | 8.73 s | r-20261224T225343-81614e25 |  |
| 2 | 53 | no server | SIM-01, 16 at once | accepted | 8.58 s | r-20261224T225343-6e5f0154 |  |
| 2 | 53 | no server | SIM-01, 16 at once | accepted | 8.58 s | r-20261224T225343-7a00829b |  |
| 2 | 53 | no server | SIM-01, 16 at once | accepted | 8.62 s | r-20261224T225343-4ee7d467 |  |
| 2 | 53 | no server | SIM-01, 16 at once | accepted | 8.54 s | r-20261224T225343-1e627bbf |  |
| 2 | 53 | no server | SIM-01, 16 at once | accepted | 8.66 s | r-20261224T225343-ef693dc3 |  |
| 2 | 53 | no server | SIM-01, 16 at once | accepted | 8.69 s | r-20261224T225343-99777100 |  |
| 2 | 53 | no server | SIM-01, 16 at once | accepted | 8.66 s | r-20261224T225343-054af872 |  |
| 2 | 53 | no server | SIM-01, 16 at once | accepted | 8.71 s | r-20261224T225343-0b541e7f |  |
| 2 | 53 | no server | SIM-01, 16 at once | accepted | 8.55 s | r-20261224T225343-9b5b3e3a |  |
| 2 | 54 | no server | SIM-01, 8 at once | accepted | 4.04 s | r-20261224T225352-9f264dfa |  |
| 2 | 54 | no server | SIM-01, 8 at once | accepted | 3.95 s | r-20261224T225352-2d1ddc17 |  |
| 2 | 54 | no server | SIM-01, 8 at once | accepted | 3.87 s | r-20261224T225352-bcbf33ba |  |
| 2 | 54 | no server | SIM-01, 8 at once | accepted | 3.87 s | r-20261224T225352-a3c20020 |  |
| 2 | 54 | no server | SIM-01, 8 at once | accepted | 3.84 s | r-20261224T225352-5d7bd266 |  |
| 2 | 54 | no server | SIM-01, 8 at once | accepted | 3.94 s | r-20261224T225352-42e58b39 |  |
| 2 | 54 | no server | SIM-01, 8 at once | accepted | 3.92 s | r-20261224T225352-a9a25450 |  |
| 2 | 54 | no server | SIM-01, 8 at once | accepted | 3.76 s | r-20261224T225352-d728996b |  |
| 2 | 55 | a shared server | SIM-01, 16 at once | accepted | 9.49 s | r-20261224T225356-340e86de |  |
| 2 | 55 | a shared server | SIM-01, 16 at once | accepted | 9.6 s | r-20261224T225356-c821782c |  |
| 2 | 55 | a shared server | SIM-01, 16 at once | accepted | 9.67 s | r-20261224T225356-72f75305 |  |
| 2 | 55 | a shared server | SIM-01, 16 at once | accepted | 9.6 s | r-20261224T225356-202c5017 |  |
| 2 | 55 | a shared server | SIM-01, 16 at once | accepted | 9.57 s | r-20261224T225356-fcd83b2a |  |
| 2 | 55 | a shared server | SIM-01, 16 at once | accepted | 9.7 s | r-20261224T225356-fbe68070 |  |
| 2 | 55 | a shared server | SIM-01, 16 at once | accepted | 9.7 s | r-20261224T225356-82177c04 |  |
| 2 | 55 | a shared server | SIM-01, 16 at once | accepted | 9.74 s | r-20261224T225356-d45394fd |  |
| 2 | 55 | a shared server | SIM-01, 16 at once | accepted | 9.8 s | r-20261224T225356-ab6e4c3e |  |
| 2 | 55 | a shared server | SIM-01, 16 at once | accepted | 9.71 s | r-20261224T225356-96a62ddb |  |
| 2 | 55 | a shared server | SIM-01, 16 at once | accepted | 9.79 s | r-20261224T225356-bacfc559 |  |
| 2 | 55 | a shared server | SIM-01, 16 at once | accepted | 9.8 s | r-20261224T225356-bbab13f6 |  |
| 2 | 55 | a shared server | SIM-01, 16 at once | accepted | 9.68 s | r-20261224T225356-c479d91f |  |
| 2 | 55 | a shared server | SIM-01, 16 at once | accepted | 9.67 s | r-20261224T225356-d5106937 |  |
| 2 | 55 | a shared server | SIM-01, 16 at once | accepted | 9.51 s | r-20261224T225356-a21c178e |  |
| 2 | 55 | a shared server | SIM-01, 16 at once | accepted | 9.2 s | r-20261224T225356-248f0101 |  |
| 2 | 56 | no server | SIM-01, 2 at once | accepted | 1.31 s | r-20261224T225406-44f8664e |  |
| 2 | 56 | no server | SIM-01, 2 at once | accepted | 1.34 s | r-20261224T225406-4cb86852 |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 29 s | r-20261224T225408-b234864d |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 28.8 s | r-20261224T225408-6a15561a |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 29.2 s | r-20261224T225408-db8bd2e0 |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 28.8 s | r-20261224T225408-471412cb |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 28 s | r-20261224T225408-6c905008 |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 29.1 s | r-20261224T225408-ab00622f |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 29.1 s | r-20261224T225408-ebd9ee16 |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 29.2 s | r-20261224T225408-037bb528 |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 27.8 s | r-20261224T225408-c61ebc66 |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 29.2 s | r-20261224T225408-83b7a220 |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 28.4 s | r-20261224T225408-7fa86c06 |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 29 s | r-20261224T225408-beb4c6cd |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 29.1 s | r-20261224T225408-aee45f87 |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 29 s | r-20261224T225408-a643bd58 |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 28.7 s | r-20261224T225408-e473a036 |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 29.1 s | r-20261224T225408-8484071c |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 28.7 s | r-20261224T225408-e73481da |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 28.5 s | r-20261224T225408-d5f094d3 |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 28.8 s | r-20261224T225408-84956be5 |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 29 s | r-20261224T225408-c477840c |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 29 s | r-20261224T225408-d16112f5 |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 28.8 s | r-20261224T225408-3d1462ac |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 28.7 s | r-20261224T225408-57571bb8 |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 28.7 s | r-20261224T225408-62019b7f |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 29 s | r-20261224T225408-69de396c |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 28.8 s | r-20261224T225408-0884fd5f |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 28.7 s | r-20261224T225408-4e0a8877 |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 28.9 s | r-20261224T225408-ebc13b74 |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 28.7 s | r-20261224T225408-a43aaaca |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 28.5 s | r-20261224T225408-24bc9fa6 |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 28.6 s | r-20261224T225408-99a5812f |  |
| 3 | 57 | a shared server | SIM-01, 32 at once | accepted | 28.5 s | r-20261224T225408-17308bab |  |
| 3 | 58 | a shared server | SIM-01, 4 at once | accepted | 1.93 s | r-20261224T225438-46811dc6 |  |
| 3 | 58 | a shared server | SIM-01, 4 at once | accepted | 1.9 s | r-20261224T225438-122fb4dc |  |
| 3 | 58 | a shared server | SIM-01, 4 at once | accepted | 1.92 s | r-20261224T225438-fe0d1ba5 |  |
| 3 | 58 | a shared server | SIM-01, 4 at once | accepted | 1.9 s | r-20261224T225438-c746398e |  |
| 3 | 59 | a server for each | SIM-01, 8 at once | accepted | 4.63 s | r-20261224T225440-e70ca44f |  |
| 3 | 59 | a server for each | SIM-01, 8 at once | accepted | 4.59 s | r-20261224T225440-631e505f |  |
| 3 | 59 | a server for each | SIM-01, 8 at once | accepted | 4.55 s | r-20261224T225440-b52b62a1 |  |
| 3 | 59 | a server for each | SIM-01, 8 at once | accepted | 4.58 s | r-20261224T225440-f270f632 |  |
| 3 | 59 | a server for each | SIM-01, 8 at once | accepted | 4.48 s | r-20261224T225440-bb16fb24 |  |
| 3 | 59 | a server for each | SIM-01, 8 at once | accepted | 4.47 s | r-20261224T225440-9e38cb91 |  |
| 3 | 59 | a server for each | SIM-01, 8 at once | accepted | 4.61 s | r-20261224T225440-a4b04583 |  |
| 3 | 59 | a server for each | SIM-01, 8 at once | accepted | 4.5 s | r-20261224T225440-48d63763 |  |
| 3 | 60 | no server | SIM-01, 2 at once | accepted | 1.29 s | r-20261224T225445-304ba9b1 |  |
| 3 | 60 | no server | SIM-01, 2 at once | accepted | 1.27 s | r-20261224T225445-5c06347b |  |
| 3 | 61 | a shared server | SIM-01 | accepted | 1.25 s | r-20261224T225446-2acaf505 |  |
| 3 | 62 | a shared server | SIM-01, 2 at once | accepted | 1.32 s | r-20261224T225447-64e1783a |  |
| 3 | 62 | a shared server | SIM-01, 2 at once | accepted | 1.3 s | r-20261224T225447-f10636f5 |  |
| 3 | 63 | no server | SIM-01, 8 at once | accepted | 3.64 s | r-20261224T225449-522f51e4 |  |
| 3 | 63 | no server | SIM-01, 8 at once | accepted | 3.33 s | r-20261224T225449-5a323fc8 |  |
| 3 | 63 | no server | SIM-01, 8 at once | accepted | 3.53 s | r-20261224T225449-6000c95d |  |
| 3 | 63 | no server | SIM-01, 8 at once | accepted | 3.61 s | r-20261224T225449-0874d04a |  |
| 3 | 63 | no server | SIM-01, 8 at once | accepted | 3.33 s | r-20261224T225449-5fd12e77 |  |
| 3 | 63 | no server | SIM-01, 8 at once | accepted | 3.58 s | r-20261224T225449-8980fb40 |  |
| 3 | 63 | no server | SIM-01, 8 at once | accepted | 3.54 s | r-20261224T225449-4650b6c7 |  |
| 3 | 63 | no server | SIM-01, 8 at once | accepted | 3.59 s | r-20261224T225449-384e21e1 |  |
| 3 | 64 | a server for each | SIM-01, 4 at once | accepted | 2.13 s | r-20261224T225453-4ca8811a |  |
| 3 | 64 | a server for each | SIM-01, 4 at once | accepted | 2.15 s | r-20261224T225453-e2cb540f |  |
| 3 | 64 | a server for each | SIM-01, 4 at once | accepted | 2.11 s | r-20261224T225453-99e31182 |  |
| 3 | 64 | a server for each | SIM-01, 4 at once | accepted | 2.18 s | r-20261224T225453-b525d55b |  |
| 3 | 65 | no server | SIM-01, 4 at once | accepted | 1.71 s | r-20261224T225455-ae64607a |  |
| 3 | 65 | no server | SIM-01, 4 at once | accepted | 1.77 s | r-20261224T225455-cbd7099a |  |
| 3 | 65 | no server | SIM-01, 4 at once | accepted | 1.75 s | r-20261224T225455-db70177c |  |
| 3 | 65 | no server | SIM-01, 4 at once | accepted | 1.73 s | r-20261224T225455-b5d68599 |  |
| 3 | 66 | no server | SIM-01 | accepted | 1.2 s | r-20261224T225457-1e88a774 |  |
| 3 | 67 | a server for each | SIM-01, 2 at once | accepted | 1.54 s | r-20261224T225458-477d6ea4 |  |
| 3 | 67 | a server for each | SIM-01, 2 at once | accepted | 1.49 s | r-20261224T225458-7e3e5e54 |  |
| 3 | 68 | a shared server | SIM-01, 8 at once | accepted | 3.79 s | r-20261224T225500-c76d9105 |  |
| 3 | 68 | a shared server | SIM-01, 8 at once | accepted | 3.71 s | r-20261224T225500-7ccd6e5f |  |
| 3 | 68 | a shared server | SIM-01, 8 at once | accepted | 3.76 s | r-20261224T225500-6f956b91 |  |
| 3 | 68 | a shared server | SIM-01, 8 at once | accepted | 3.76 s | r-20261224T225500-5861a4d2 |  |
| 3 | 68 | a shared server | SIM-01, 8 at once | accepted | 3.5 s | r-20261224T225500-b6ecb802 |  |
| 3 | 68 | a shared server | SIM-01, 8 at once | accepted | 3.74 s | r-20261224T225500-3a58cef8 |  |
| 3 | 68 | a shared server | SIM-01, 8 at once | accepted | 3.76 s | r-20261224T225500-2bb5d3b9 |  |
| 3 | 68 | a shared server | SIM-01, 8 at once | accepted | 3.79 s | r-20261224T225500-ee40a1aa |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26.2 s | r-20261224T225504-c7c90f3f |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26.2 s | r-20261224T225504-3425b615 |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26.5 s | r-20261224T225504-e645d18e |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 25.4 s | r-20261224T225504-3a681584 |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26.1 s | r-20261224T225504-8bfd037c |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26.5 s | r-20261224T225504-664ecab7 |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26.5 s | r-20261224T225504-e737eaff |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26.3 s | r-20261224T225504-384fba0a |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26 s | r-20261224T225504-cf3dca31 |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26.3 s | r-20261224T225504-6801a2a9 |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T225504-2c511c33 |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26.1 s | r-20261224T225504-293141f4 |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26.3 s | r-20261224T225504-c69935f9 |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26.3 s | r-20261224T225504-71532fe6 |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26.1 s | r-20261224T225504-38a29280 |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26.4 s | r-20261224T225504-bfd291a5 |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26.1 s | r-20261224T225504-71e2e8f1 |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26.1 s | r-20261224T225504-1dd3f72c |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 25.1 s | r-20261224T225504-bf257df7 |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 25.3 s | r-20261224T225504-0ef524fd |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26.4 s | r-20261224T225504-98a798b0 |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T225504-57131b43 |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26.3 s | r-20261224T225504-fda4ed97 |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26.2 s | r-20261224T225504-638e7e00 |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26.1 s | r-20261224T225504-5132d6e4 |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26.1 s | r-20261224T225504-e46727a7 |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26.3 s | r-20261224T225504-20367525 |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26.4 s | r-20261224T225504-cfe8f302 |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26.2 s | r-20261224T225504-a26530dc |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26.2 s | r-20261224T225504-218ad582 |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 26 s | r-20261224T225504-d0a8dcc8 |  |
| 3 | 69 | no server | SIM-01, 32 at once | accepted | 25.9 s | r-20261224T225504-9475ce7c |  |
| 3 | 70 | a server for each | SIM-01, 16 at once | accepted | 11.6 s | r-20261224T225531-432405be |  |
| 3 | 70 | a server for each | SIM-01, 16 at once | accepted | 11.5 s | r-20261224T225531-1dfecc14 |  |
| 3 | 70 | a server for each | SIM-01, 16 at once | accepted | 11.8 s | r-20261224T225531-81b66d43 |  |
| 3 | 70 | a server for each | SIM-01, 16 at once | accepted | 11.6 s | r-20261224T225531-a0cd6c06 |  |
| 3 | 70 | a server for each | SIM-01, 16 at once | accepted | 11.5 s | r-20261224T225531-aa3183f2 |  |
| 3 | 70 | a server for each | SIM-01, 16 at once | accepted | 11.4 s | r-20261224T225531-31f32afb |  |
| 3 | 70 | a server for each | SIM-01, 16 at once | accepted | 10.9 s | r-20261224T225531-571f97a4 |  |
| 3 | 70 | a server for each | SIM-01, 16 at once | accepted | 11.4 s | r-20261224T225531-eb6cd02e |  |
| 3 | 70 | a server for each | SIM-01, 16 at once | accepted | 10.9 s | r-20261224T225531-5cfdcc52 |  |
| 3 | 70 | a server for each | SIM-01, 16 at once | accepted | 11.6 s | r-20261224T225531-1b3ec21d |  |
| 3 | 70 | a server for each | SIM-01, 16 at once | accepted | 11.7 s | r-20261224T225531-2f0e921f |  |
| 3 | 70 | a server for each | SIM-01, 16 at once | accepted | 11.5 s | r-20261224T225531-c3ffade0 |  |
| 3 | 70 | a server for each | SIM-01, 16 at once | accepted | 11.7 s | r-20261224T225531-31a76fa8 |  |
| 3 | 70 | a server for each | SIM-01, 16 at once | accepted | 10.8 s | r-20261224T225531-486a93bd |  |
| 3 | 70 | a server for each | SIM-01, 16 at once | accepted | 11.3 s | r-20261224T225531-8f0fdf3c |  |
| 3 | 70 | a server for each | SIM-01, 16 at once | accepted | 10.9 s | r-20261224T225531-72a339a6 |  |
| 3 | 71 | a shared server | SIM-01, 16 at once | accepted | 8.78 s | r-20261224T225543-462dbc98 |  |
| 3 | 71 | a shared server | SIM-01, 16 at once | accepted | 9.09 s | r-20261224T225543-468afdd7 |  |
| 3 | 71 | a shared server | SIM-01, 16 at once | accepted | 9.14 s | r-20261224T225543-b126d97e |  |
| 3 | 71 | a shared server | SIM-01, 16 at once | accepted | 8.63 s | r-20261224T225543-030d5d17 |  |
| 3 | 71 | a shared server | SIM-01, 16 at once | accepted | 9.19 s | r-20261224T225543-ec46b5e6 |  |
| 3 | 71 | a shared server | SIM-01, 16 at once | accepted | 9.12 s | r-20261224T225543-a5c5db12 |  |
| 3 | 71 | a shared server | SIM-01, 16 at once | accepted | 8.62 s | r-20261224T225543-27de46f0 |  |
| 3 | 71 | a shared server | SIM-01, 16 at once | accepted | 8.77 s | r-20261224T225543-bea9c23b |  |
| 3 | 71 | a shared server | SIM-01, 16 at once | accepted | 9.07 s | r-20261224T225543-56920454 |  |
| 3 | 71 | a shared server | SIM-01, 16 at once | accepted | 9.15 s | r-20261224T225543-5b10c877 |  |
| 3 | 71 | a shared server | SIM-01, 16 at once | accepted | 9.15 s | r-20261224T225543-a34f0658 |  |
| 3 | 71 | a shared server | SIM-01, 16 at once | accepted | 8.98 s | r-20261224T225543-20a8b5f2 |  |
| 3 | 71 | a shared server | SIM-01, 16 at once | accepted | 9.14 s | r-20261224T225543-3fcd4dab |  |
| 3 | 71 | a shared server | SIM-01, 16 at once | accepted | 8.92 s | r-20261224T225543-82b3fe05 |  |
| 3 | 71 | a shared server | SIM-01, 16 at once | accepted | 8.8 s | r-20261224T225543-8e169f7c |  |
| 3 | 71 | a shared server | SIM-01, 16 at once | accepted | 9.04 s | r-20261224T225543-430c1320 |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.9 s | r-20261224T225553-7a7c5f4e |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.9 s | r-20261224T225553-f86f05ad |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37 s | r-20261224T225553-563e08fc |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.9 s | r-20261224T225553-b4928316 |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.6 s | r-20261224T225553-adab8a42 |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.5 s | r-20261224T225553-162539b0 |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.8 s | r-20261224T225553-338d371e |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.9 s | r-20261224T225553-8582d211 |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 38 s | r-20261224T225553-a948033f |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.4 s | r-20261224T225553-09b20c7d |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.5 s | r-20261224T225553-d99bb297 |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.8 s | r-20261224T225553-d0bba532 |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.7 s | r-20261224T225553-313913c0 |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.7 s | r-20261224T225553-8e9a795d |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.8 s | r-20261224T225553-d1975a5e |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.3 s | r-20261224T225553-f4a954e6 |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.8 s | r-20261224T225553-e3ed98ca |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.9 s | r-20261224T225553-11b030ba |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.7 s | r-20261224T225553-069030a7 |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.8 s | r-20261224T225553-a5de8071 |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.6 s | r-20261224T225553-09a7959d |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.5 s | r-20261224T225553-41ef408e |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.8 s | r-20261224T225553-6d54c7a5 |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.8 s | r-20261224T225553-c04d75da |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.7 s | r-20261224T225553-ecd8d02a |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.8 s | r-20261224T225553-c6cca570 |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.6 s | r-20261224T225553-af895deb |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.6 s | r-20261224T225553-05db2b82 |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.6 s | r-20261224T225553-ab74f36d |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.8 s | r-20261224T225553-d3ec4d54 |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.8 s | r-20261224T225553-e0aee64d |  |
| 3 | 72 | a server for each | SIM-01, 32 at once | accepted | 37.6 s | r-20261224T225553-d22dc0a0 |  |
| 3 | 73 | no server | SIM-01, 16 at once | accepted | 9.56 s | r-20261224T225631-f31256ed |  |
| 3 | 73 | no server | SIM-01, 16 at once | accepted | 9.31 s | r-20261224T225631-2d0e4ad1 |  |
| 3 | 73 | no server | SIM-01, 16 at once | accepted | 9.46 s | r-20261224T225631-ff74721c |  |
| 3 | 73 | no server | SIM-01, 16 at once | accepted | 9.21 s | r-20261224T225631-a60d4f84 |  |
| 3 | 73 | no server | SIM-01, 16 at once | accepted | 8.96 s | r-20261224T225631-72189e22 |  |
| 3 | 73 | no server | SIM-01, 16 at once | accepted | 9.24 s | r-20261224T225631-4d2d247c |  |
| 3 | 73 | no server | SIM-01, 16 at once | accepted | 9.46 s | r-20261224T225631-9edb5fa6 |  |
| 3 | 73 | no server | SIM-01, 16 at once | accepted | 9.33 s | r-20261224T225631-719e34c4 |  |
| 3 | 73 | no server | SIM-01, 16 at once | accepted | 9.47 s | r-20261224T225631-b89bd7ae |  |
| 3 | 73 | no server | SIM-01, 16 at once | accepted | 9.38 s | r-20261224T225631-71e6f309 |  |
| 3 | 73 | no server | SIM-01, 16 at once | accepted | 9.5 s | r-20261224T225631-213b8b34 |  |
| 3 | 73 | no server | SIM-01, 16 at once | accepted | 9.45 s | r-20261224T225631-eaec0520 |  |
| 3 | 73 | no server | SIM-01, 16 at once | accepted | 9.37 s | r-20261224T225631-3286e8d4 |  |
| 3 | 73 | no server | SIM-01, 16 at once | accepted | 8.74 s | r-20261224T225631-db382f70 |  |
| 3 | 73 | no server | SIM-01, 16 at once | accepted | 9.43 s | r-20261224T225631-0e7a2dc0 |  |
| 3 | 73 | no server | SIM-01, 16 at once | accepted | 9.1 s | r-20261224T225631-7195e0ee |  |
| 3 | 74 | a server for each | SIM-01 | accepted | 1.36 s | r-20261224T225641-4499d4b3 |  |
| 4 | 75 | a server for each | SIM-01, 16 at once | accepted | 11.9 s | r-20261224T225643-fd0dca31 |  |
| 4 | 75 | a server for each | SIM-01, 16 at once | accepted | 11.8 s | r-20261224T225643-3c63affd |  |
| 4 | 75 | a server for each | SIM-01, 16 at once | accepted | 12.3 s | r-20261224T225643-fb0aaad2 |  |
| 4 | 75 | a server for each | SIM-01, 16 at once | accepted | 12.2 s | r-20261224T225643-f3240665 |  |
| 4 | 75 | a server for each | SIM-01, 16 at once | accepted | 12.2 s | r-20261224T225643-9853b080 |  |
| 4 | 75 | a server for each | SIM-01, 16 at once | accepted | 12.1 s | r-20261224T225643-0dffe073 |  |
| 4 | 75 | a server for each | SIM-01, 16 at once | accepted | 12.1 s | r-20261224T225643-a8e3b8f0 |  |
| 4 | 75 | a server for each | SIM-01, 16 at once | accepted | 11.9 s | r-20261224T225643-f0fae142 |  |
| 4 | 75 | a server for each | SIM-01, 16 at once | accepted | 12.1 s | r-20261224T225643-01975b40 |  |
| 4 | 75 | a server for each | SIM-01, 16 at once | accepted | 12.1 s | r-20261224T225643-8f52e89e |  |
| 4 | 75 | a server for each | SIM-01, 16 at once | accepted | 12.1 s | r-20261224T225643-4a1f3da1 |  |
| 4 | 75 | a server for each | SIM-01, 16 at once | accepted | 12.1 s | r-20261224T225643-e12602a0 |  |
| 4 | 75 | a server for each | SIM-01, 16 at once | accepted | 11.5 s | r-20261224T225643-1ac3f898 |  |
| 4 | 75 | a server for each | SIM-01, 16 at once | accepted | 12.2 s | r-20261224T225643-25557369 |  |
| 4 | 75 | a server for each | SIM-01, 16 at once | accepted | 12.2 s | r-20261224T225643-546fe407 |  |
| 4 | 75 | a server for each | SIM-01, 16 at once | accepted | 12.2 s | r-20261224T225643-bc3ab743 |  |
| 4 | 76 | a server for each | SIM-01, 8 at once | accepted | 4.63 s | r-20261224T225655-cae05f24 |  |
| 4 | 76 | a server for each | SIM-01, 8 at once | accepted | 4.58 s | r-20261224T225655-8c567c43 |  |
| 4 | 76 | a server for each | SIM-01, 8 at once | accepted | 4.79 s | r-20261224T225655-83c52bac |  |
| 4 | 76 | a server for each | SIM-01, 8 at once | accepted | 4.75 s | r-20261224T225655-1a5dbf98 |  |
| 4 | 76 | a server for each | SIM-01, 8 at once | accepted | 4.54 s | r-20261224T225655-a19cb0c5 |  |
| 4 | 76 | a server for each | SIM-01, 8 at once | accepted | 4.51 s | r-20261224T225655-9df1651e |  |
| 4 | 76 | a server for each | SIM-01, 8 at once | accepted | 4.48 s | r-20261224T225655-fa4a71a6 |  |
| 4 | 76 | a server for each | SIM-01, 8 at once | accepted | 4.56 s | r-20261224T225655-5638a058 |  |
| 4 | 77 | a shared server | SIM-01 | accepted | 1.24 s | r-20261224T225700-84f0147c |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 31 s | r-20261224T225702-71e9a281 |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 29.6 s | r-20261224T225702-38d8d587 |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 28.9 s | r-20261224T225702-fbc4d96c |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 31.3 s | r-20261224T225702-90f2580a |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 31.3 s | r-20261224T225702-e4737449 |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 31.2 s | r-20261224T225702-616b885d |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 31.1 s | r-20261224T225702-ff3294ec |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 31 s | r-20261224T225702-3d943515 |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 30 s | r-20261224T225702-038668a7 |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 31 s | r-20261224T225702-0dc36581 |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 31.2 s | r-20261224T225702-2e964c09 |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 30.7 s | r-20261224T225702-e8534736 |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 30.9 s | r-20261224T225702-df0d68a2 |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 31.3 s | r-20261224T225702-40f1c479 |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 31 s | r-20261224T225702-c9f66c78 |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 31 s | r-20261224T225702-44716035 |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 30.6 s | r-20261224T225702-ef126bba |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 31 s | r-20261224T225702-1ebb125c |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 31.1 s | r-20261224T225702-aebd98ed |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 31 s | r-20261224T225702-356f6369 |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 31.2 s | r-20261224T225702-c38022a6 |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 30.9 s | r-20261224T225702-8aecf104 |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 31 s | r-20261224T225702-cdc33723 |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 31 s | r-20261224T225702-55e941b5 |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 30.7 s | r-20261224T225702-628ab858 |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 31.1 s | r-20261224T225702-bdab6d3c |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 31 s | r-20261224T225702-dd685934 |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 31 s | r-20261224T225702-8e88f606 |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 31.2 s | r-20261224T225702-a52c3acf |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 31 s | r-20261224T225702-88230555 |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 30.8 s | r-20261224T225702-46f8abfd |  |
| 4 | 78 | a shared server | SIM-01, 32 at once | accepted | 30.5 s | r-20261224T225702-efa2c79b |  |
| 4 | 79 | no server | SIM-01, 2 at once | accepted | 1.31 s | r-20261224T225734-f2fc4f17 |  |
| 4 | 79 | no server | SIM-01, 2 at once | accepted | 1.31 s | r-20261224T225734-f2cf3c3b |  |
| 4 | 80 | a server for each | SIM-01 | accepted | 1.39 s | r-20261224T225735-e80d8f0f |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 38.4 s | r-20261224T225737-435d1afc |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.7 s | r-20261224T225737-7c141461 |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.8 s | r-20261224T225737-7d852811 |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.7 s | r-20261224T225737-0226a82f |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.4 s | r-20261224T225737-f3589c3c |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.4 s | r-20261224T225737-cb1092ed |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.5 s | r-20261224T225737-859e96e2 |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 38.6 s | r-20261224T225737-2e5d91dd |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.1 s | r-20261224T225737-1c10a6f3 |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 38 s | r-20261224T225737-61be5134 |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.6 s | r-20261224T225737-1811b78e |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 38.4 s | r-20261224T225737-d4960560 |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.1 s | r-20261224T225737-b4dcb84a |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.7 s | r-20261224T225737-9b89e96e |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.5 s | r-20261224T225737-afa91d56 |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.7 s | r-20261224T225737-fa6f5a73 |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.8 s | r-20261224T225737-448c19d6 |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.5 s | r-20261224T225737-887b036b |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.1 s | r-20261224T225737-d20b65c7 |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.7 s | r-20261224T225737-337753d4 |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.6 s | r-20261224T225737-709ee8ce |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.7 s | r-20261224T225737-0dc18ea6 |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.5 s | r-20261224T225737-026f0e2d |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.6 s | r-20261224T225737-473e1be3 |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.3 s | r-20261224T225737-fdb42c14 |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.4 s | r-20261224T225737-15f325d4 |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.3 s | r-20261224T225737-74086563 |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.5 s | r-20261224T225737-f1e15c4c |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.2 s | r-20261224T225737-0df8d010 |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.3 s | r-20261224T225737-46ca88f5 |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.3 s | r-20261224T225737-eea6745e |  |
| 4 | 81 | a server for each | SIM-01, 32 at once | accepted | 39.3 s | r-20261224T225737-902c7a3a |  |
| 4 | 82 | no server | SIM-01, 4 at once | accepted | 1.87 s | r-20261224T225817-c556a5df |  |
| 4 | 82 | no server | SIM-01, 4 at once | accepted | 1.85 s | r-20261224T225817-f0ca800c |  |
| 4 | 82 | no server | SIM-01, 4 at once | accepted | 1.82 s | r-20261224T225817-d9d109f3 |  |
| 4 | 82 | no server | SIM-01, 4 at once | accepted | 1.8 s | r-20261224T225817-f138f3b4 |  |
| 4 | 83 | no server | SIM-01, 8 at once | accepted | 3.57 s | r-20261224T225819-3984eed2 |  |
| 4 | 83 | no server | SIM-01, 8 at once | accepted | 3.75 s | r-20261224T225819-fe34a192 |  |
| 4 | 83 | no server | SIM-01, 8 at once | accepted | 3.82 s | r-20261224T225819-432008b8 |  |
| 4 | 83 | no server | SIM-01, 8 at once | accepted | 3.69 s | r-20261224T225819-648e8408 |  |
| 4 | 83 | no server | SIM-01, 8 at once | accepted | 3.72 s | r-20261224T225819-fc86412a |  |
| 4 | 83 | no server | SIM-01, 8 at once | accepted | 3.74 s | r-20261224T225819-aedf89c5 |  |
| 4 | 83 | no server | SIM-01, 8 at once | accepted | 3.75 s | r-20261224T225819-c8620e1d |  |
| 4 | 83 | no server | SIM-01, 8 at once | accepted | 3.78 s | r-20261224T225819-68e5f30a |  |
| 4 | 84 | a shared server | SIM-01, 16 at once | accepted | 9.25 s | r-20261224T225823-f3b40b2b |  |
| 4 | 84 | a shared server | SIM-01, 16 at once | accepted | 8.6 s | r-20261224T225823-a060ebca |  |
| 4 | 84 | a shared server | SIM-01, 16 at once | accepted | 8.85 s | r-20261224T225823-0d51c84c |  |
| 4 | 84 | a shared server | SIM-01, 16 at once | accepted | 8.93 s | r-20261224T225823-7ff87168 |  |
| 4 | 84 | a shared server | SIM-01, 16 at once | accepted | 9.26 s | r-20261224T225823-10dca33d |  |
| 4 | 84 | a shared server | SIM-01, 16 at once | accepted | 9.06 s | r-20261224T225823-2afa43d5 |  |
| 4 | 84 | a shared server | SIM-01, 16 at once | accepted | 9.17 s | r-20261224T225823-a280853c |  |
| 4 | 84 | a shared server | SIM-01, 16 at once | accepted | 9.12 s | r-20261224T225823-df9a8c6e |  |
| 4 | 84 | a shared server | SIM-01, 16 at once | accepted | 8.86 s | r-20261224T225823-37b4b30b |  |
| 4 | 84 | a shared server | SIM-01, 16 at once | accepted | 9.14 s | r-20261224T225823-36191b29 |  |
| 4 | 84 | a shared server | SIM-01, 16 at once | accepted | 8.83 s | r-20261224T225823-46298348 |  |
| 4 | 84 | a shared server | SIM-01, 16 at once | accepted | 9.03 s | r-20261224T225823-e97fdb14 |  |
| 4 | 84 | a shared server | SIM-01, 16 at once | accepted | 8.91 s | r-20261224T225823-7a4abb46 |  |
| 4 | 84 | a shared server | SIM-01, 16 at once | accepted | 9.05 s | r-20261224T225823-be28e88e |  |
| 4 | 84 | a shared server | SIM-01, 16 at once | accepted | 9.01 s | r-20261224T225823-f8dcfa32 |  |
| 4 | 84 | a shared server | SIM-01, 16 at once | accepted | 9.08 s | r-20261224T225823-d6dd7578 |  |
| 4 | 85 | a server for each | SIM-01, 4 at once | accepted | 2.4 s | r-20261224T225833-d360f332 |  |
| 4 | 85 | a server for each | SIM-01, 4 at once | accepted | 2.41 s | r-20261224T225833-89dedd84 |  |
| 4 | 85 | a server for each | SIM-01, 4 at once | accepted | 2.43 s | r-20261224T225833-d4d95c74 |  |
| 4 | 85 | a server for each | SIM-01, 4 at once | accepted | 2.46 s | r-20261224T225833-96070133 |  |
| 4 | 86 | no server | SIM-01 | accepted | 1.21 s | r-20261224T225836-1db43896 |  |
| 4 | 87 | no server | SIM-01, 16 at once | accepted | 9.04 s | r-20261224T225837-61f08975 |  |
| 4 | 87 | no server | SIM-01, 16 at once | accepted | 8.92 s | r-20261224T225837-c12e36d1 |  |
| 4 | 87 | no server | SIM-01, 16 at once | accepted | 8.98 s | r-20261224T225837-64e8460a |  |
| 4 | 87 | no server | SIM-01, 16 at once | accepted | 8.79 s | r-20261224T225837-6ad5341f |  |
| 4 | 87 | no server | SIM-01, 16 at once | accepted | 8.86 s | r-20261224T225837-3e5afe33 |  |
| 4 | 87 | no server | SIM-01, 16 at once | accepted | 8.75 s | r-20261224T225837-bbea7f6d |  |
| 4 | 87 | no server | SIM-01, 16 at once | accepted | 8.45 s | r-20261224T225837-410f3882 |  |
| 4 | 87 | no server | SIM-01, 16 at once | accepted | 8.77 s | r-20261224T225837-1825fa27 |  |
| 4 | 87 | no server | SIM-01, 16 at once | accepted | 8.92 s | r-20261224T225837-ba6122f5 |  |
| 4 | 87 | no server | SIM-01, 16 at once | accepted | 8.98 s | r-20261224T225837-cea6d545 |  |
| 4 | 87 | no server | SIM-01, 16 at once | accepted | 8.86 s | r-20261224T225837-2af179a9 |  |
| 4 | 87 | no server | SIM-01, 16 at once | accepted | 8.27 s | r-20261224T225837-276af2fd |  |
| 4 | 87 | no server | SIM-01, 16 at once | accepted | 8.68 s | r-20261224T225837-3c64bd98 |  |
| 4 | 87 | no server | SIM-01, 16 at once | accepted | 8.89 s | r-20261224T225837-4bc78e51 |  |
| 4 | 87 | no server | SIM-01, 16 at once | accepted | 8.92 s | r-20261224T225837-07182f47 |  |
| 4 | 87 | no server | SIM-01, 16 at once | accepted | 8.86 s | r-20261224T225837-23d4d6f8 |  |
| 4 | 88 | a shared server | SIM-01, 4 at once | accepted | 1.81 s | r-20261224T225846-7d803233 |  |
| 4 | 88 | a shared server | SIM-01, 4 at once | accepted | 1.83 s | r-20261224T225846-08ce2323 |  |
| 4 | 88 | a shared server | SIM-01, 4 at once | accepted | 1.8 s | r-20261224T225846-74c78d96 |  |
| 4 | 88 | a shared server | SIM-01, 4 at once | accepted | 1.83 s | r-20261224T225846-c30441f1 |  |
| 4 | 89 | a server for each | SIM-01, 2 at once | accepted | 1.47 s | r-20261224T225848-bc0f787a |  |
| 4 | 89 | a server for each | SIM-01, 2 at once | accepted | 1.48 s | r-20261224T225848-6ba3512e |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T225850-d7627566 |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.9 s | r-20261224T225850-2ec7d993 |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.9 s | r-20261224T225850-6299d389 |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.7 s | r-20261224T225850-b1bf064a |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.5 s | r-20261224T225850-fd88a9f3 |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.9 s | r-20261224T225850-374f5795 |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 24.8 s | r-20261224T225850-bb3d038a |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.7 s | r-20261224T225850-d889c120 |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.3 s | r-20261224T225850-3b18e316 |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.7 s | r-20261224T225850-f1c5487d |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T225850-7e295f88 |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.4 s | r-20261224T225850-1a243fc3 |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T225850-962306f8 |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 24.6 s | r-20261224T225850-e59c1413 |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T225850-b6bb441c |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T225850-01ba1d84 |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.7 s | r-20261224T225850-1d5fefc7 |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T225850-a5e239cc |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T225850-c4009f73 |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.7 s | r-20261224T225850-b9edb81c |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T225850-9a13e6e7 |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.7 s | r-20261224T225850-758090f2 |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.7 s | r-20261224T225850-cb424895 |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.6 s | r-20261224T225850-ae7b5e70 |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.6 s | r-20261224T225850-0eb265f0 |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.5 s | r-20261224T225850-22a1738d |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.6 s | r-20261224T225850-0191c7cd |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.5 s | r-20261224T225850-389b679f |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.4 s | r-20261224T225850-4af4c9a3 |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.4 s | r-20261224T225850-cd1fca40 |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.7 s | r-20261224T225850-d4f3ba36 |  |
| 4 | 90 | no server | SIM-01, 32 at once | accepted | 25.2 s | r-20261224T225850-b9c6bdde |  |
| 4 | 91 | a shared server | SIM-01, 8 at once | accepted | 3.69 s | r-20261224T225917-2484f926 |  |
| 4 | 91 | a shared server | SIM-01, 8 at once | accepted | 3.66 s | r-20261224T225917-f45d15a6 |  |
| 4 | 91 | a shared server | SIM-01, 8 at once | accepted | 3.7 s | r-20261224T225917-ddf286b1 |  |
| 4 | 91 | a shared server | SIM-01, 8 at once | accepted | 3.75 s | r-20261224T225917-48146a6e |  |
| 4 | 91 | a shared server | SIM-01, 8 at once | accepted | 3.72 s | r-20261224T225917-fcc892c6 |  |
| 4 | 91 | a shared server | SIM-01, 8 at once | accepted | 3.7 s | r-20261224T225917-0642082b |  |
| 4 | 91 | a shared server | SIM-01, 8 at once | accepted | 3.75 s | r-20261224T225917-e29d88e3 |  |
| 4 | 91 | a shared server | SIM-01, 8 at once | accepted | 3.7 s | r-20261224T225917-a5e140fd |  |
| 4 | 92 | a shared server | SIM-01, 2 at once | accepted | 1.3 s | r-20261224T225921-6d616e20 |  |
| 4 | 92 | a shared server | SIM-01, 2 at once | accepted | 1.29 s | r-20261224T225921-32b7d83a |  |
| 5 | 93 | a server for each | SIM-01, 8 at once | accepted | 4.64 s | r-20261224T225922-5cd833f0 |  |
| 5 | 93 | a server for each | SIM-01, 8 at once | accepted | 4.75 s | r-20261224T225922-141d88b3 |  |
| 5 | 93 | a server for each | SIM-01, 8 at once | accepted | 4.71 s | r-20261224T225922-8a898aa6 |  |
| 5 | 93 | a server for each | SIM-01, 8 at once | accepted | 4.62 s | r-20261224T225922-b565f24d |  |
| 5 | 93 | a server for each | SIM-01, 8 at once | accepted | 4.83 s | r-20261224T225922-903aa1d5 |  |
| 5 | 93 | a server for each | SIM-01, 8 at once | accepted | 4.65 s | r-20261224T225922-55c46a63 |  |
| 5 | 93 | a server for each | SIM-01, 8 at once | accepted | 4.67 s | r-20261224T225922-64a851cf |  |
| 5 | 93 | a server for each | SIM-01, 8 at once | accepted | 4.73 s | r-20261224T225922-d2e176eb |  |
| 5 | 94 | no server | SIM-01 | accepted | 1.22 s | r-20261224T225927-c763881f |  |
| 5 | 95 | a shared server | SIM-01, 16 at once | accepted | 9.43 s | r-20261224T225928-93fb2f8e |  |
| 5 | 95 | a shared server | SIM-01, 16 at once | accepted | 9.18 s | r-20261224T225928-785b10ae |  |
| 5 | 95 | a shared server | SIM-01, 16 at once | accepted | 9.32 s | r-20261224T225928-77cd9b30 |  |
| 5 | 95 | a shared server | SIM-01, 16 at once | accepted | 9.08 s | r-20261224T225928-7fa6c03f |  |
| 5 | 95 | a shared server | SIM-01, 16 at once | accepted | 9.28 s | r-20261224T225928-60657368 |  |
| 5 | 95 | a shared server | SIM-01, 16 at once | accepted | 9.01 s | r-20261224T225928-6ca0e23a |  |
| 5 | 95 | a shared server | SIM-01, 16 at once | accepted | 9.34 s | r-20261224T225928-3be49339 |  |
| 5 | 95 | a shared server | SIM-01, 16 at once | accepted | 9.32 s | r-20261224T225928-c5f01192 |  |
| 5 | 95 | a shared server | SIM-01, 16 at once | accepted | 9.07 s | r-20261224T225928-747f8857 |  |
| 5 | 95 | a shared server | SIM-01, 16 at once | accepted | 8.9 s | r-20261224T225928-93380a33 |  |
| 5 | 95 | a shared server | SIM-01, 16 at once | accepted | 9.19 s | r-20261224T225928-b246cc86 |  |
| 5 | 95 | a shared server | SIM-01, 16 at once | accepted | 9.33 s | r-20261224T225928-f4699ce8 |  |
| 5 | 95 | a shared server | SIM-01, 16 at once | accepted | 9.35 s | r-20261224T225928-3ed26059 |  |
| 5 | 95 | a shared server | SIM-01, 16 at once | accepted | 8.89 s | r-20261224T225928-3a90a787 |  |
| 5 | 95 | a shared server | SIM-01, 16 at once | accepted | 9.16 s | r-20261224T225928-eee8ae7e |  |
| 5 | 95 | a shared server | SIM-01, 16 at once | accepted | 9.27 s | r-20261224T225928-e35975ce |  |
| 5 | 96 | no server | SIM-01, 16 at once | accepted | 8.6 s | r-20261224T225938-83d525c9 |  |
| 5 | 96 | no server | SIM-01, 16 at once | accepted | 8.79 s | r-20261224T225938-90a61d46 |  |
| 5 | 96 | no server | SIM-01, 16 at once | accepted | 8.7 s | r-20261224T225938-b35bb17b |  |
| 5 | 96 | no server | SIM-01, 16 at once | accepted | 8.68 s | r-20261224T225938-25f05709 |  |
| 5 | 96 | no server | SIM-01, 16 at once | accepted | 8.46 s | r-20261224T225938-4ec508d2 |  |
| 5 | 96 | no server | SIM-01, 16 at once | accepted | 8.86 s | r-20261224T225938-737b766a |  |
| 5 | 96 | no server | SIM-01, 16 at once | accepted | 8.49 s | r-20261224T225938-fba4426a |  |
| 5 | 96 | no server | SIM-01, 16 at once | accepted | 8.73 s | r-20261224T225938-ae6ef98d |  |
| 5 | 96 | no server | SIM-01, 16 at once | accepted | 8.69 s | r-20261224T225938-fe3f51e8 |  |
| 5 | 96 | no server | SIM-01, 16 at once | accepted | 8.78 s | r-20261224T225938-fb7784d6 |  |
| 5 | 96 | no server | SIM-01, 16 at once | accepted | 8.89 s | r-20261224T225938-13b6bb2d |  |
| 5 | 96 | no server | SIM-01, 16 at once | accepted | 8.79 s | r-20261224T225938-720f6cdf |  |
| 5 | 96 | no server | SIM-01, 16 at once | accepted | 8.8 s | r-20261224T225938-2c67b73e |  |
| 5 | 96 | no server | SIM-01, 16 at once | accepted | 8.56 s | r-20261224T225938-87f83c1a |  |
| 5 | 96 | no server | SIM-01, 16 at once | accepted | 8.72 s | r-20261224T225938-b8a3979d |  |
| 5 | 96 | no server | SIM-01, 16 at once | accepted | 8.75 s | r-20261224T225938-6161cd83 |  |
| 5 | 97 | a shared server | SIM-01, 2 at once | accepted | 1.29 s | r-20261224T225947-660d0b67 |  |
| 5 | 97 | a shared server | SIM-01, 2 at once | accepted | 1.28 s | r-20261224T225947-2dea977d |  |
| 5 | 98 | a server for each | SIM-01, 16 at once | accepted | 12.4 s | r-20261224T225949-ae134ec0 |  |
| 5 | 98 | a server for each | SIM-01, 16 at once | accepted | 11.8 s | r-20261224T225949-80197f24 |  |
| 5 | 98 | a server for each | SIM-01, 16 at once | accepted | 12.4 s | r-20261224T225949-51dee75c |  |
| 5 | 98 | a server for each | SIM-01, 16 at once | accepted | 12.3 s | r-20261224T225949-1fe7bc91 |  |
| 5 | 98 | a server for each | SIM-01, 16 at once | accepted | 12.2 s | r-20261224T225949-753ee83e |  |
| 5 | 98 | a server for each | SIM-01, 16 at once | accepted | 11.8 s | r-20261224T225949-1ab18342 |  |
| 5 | 98 | a server for each | SIM-01, 16 at once | accepted | 12.4 s | r-20261224T225949-b8276ca4 |  |
| 5 | 98 | a server for each | SIM-01, 16 at once | accepted | 12.1 s | r-20261224T225949-b8f8f5d9 |  |
| 5 | 98 | a server for each | SIM-01, 16 at once | accepted | 12.3 s | r-20261224T225949-3a66cd5b |  |
| 5 | 98 | a server for each | SIM-01, 16 at once | accepted | 12.3 s | r-20261224T225949-e7ef3537 |  |
| 5 | 98 | a server for each | SIM-01, 16 at once | accepted | 12.4 s | r-20261224T225949-442e326f |  |
| 5 | 98 | a server for each | SIM-01, 16 at once | accepted | 11.6 s | r-20261224T225949-99e8c80c |  |
| 5 | 98 | a server for each | SIM-01, 16 at once | accepted | 12.2 s | r-20261224T225949-942278c7 |  |
| 5 | 98 | a server for each | SIM-01, 16 at once | accepted | 12.3 s | r-20261224T225949-119a689a |  |
| 5 | 98 | a server for each | SIM-01, 16 at once | accepted | 12.3 s | r-20261224T225949-6c077a16 |  |
| 5 | 98 | a server for each | SIM-01, 16 at once | accepted | 12 s | r-20261224T225949-9a1c0b54 |  |
| 5 | 99 | no server | SIM-01, 4 at once | accepted | 1.77 s | r-20261224T230001-a528a70e |  |
| 5 | 99 | no server | SIM-01, 4 at once | accepted | 1.83 s | r-20261224T230001-ba0c0b2d |  |
| 5 | 99 | no server | SIM-01, 4 at once | accepted | 1.79 s | r-20261224T230001-0d0cd86d |  |
| 5 | 99 | no server | SIM-01, 4 at once | accepted | 1.77 s | r-20261224T230001-58bd0eb7 |  |
| 5 | 100 | a server for each | SIM-01, 2 at once | accepted | 1.47 s | r-20261224T230003-6c272b03 |  |
| 5 | 100 | a server for each | SIM-01, 2 at once | accepted | 1.47 s | r-20261224T230003-1e576297 |  |
| 5 | 101 | no server | SIM-01, 2 at once | accepted | 1.32 s | r-20261224T230005-04885b1e |  |
| 5 | 101 | no server | SIM-01, 2 at once | accepted | 1.27 s | r-20261224T230005-9d7ede26 |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 29.9 s | r-20261224T230006-dfa7a6fe |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 29.9 s | r-20261224T230006-f0d23e26 |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 29.2 s | r-20261224T230006-9d741c15 |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 27.9 s | r-20261224T230006-e9fa82fc |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 29.9 s | r-20261224T230006-028ec658 |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 30.2 s | r-20261224T230006-48f0c069 |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 30 s | r-20261224T230006-ef2e1f6b |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 29 s | r-20261224T230006-8e872dc8 |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 30.1 s | r-20261224T230006-2ce94d5b |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 30.1 s | r-20261224T230006-d2580bdc |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 29.6 s | r-20261224T230006-419f974c |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 30 s | r-20261224T230006-eeb81eb0 |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 30 s | r-20261224T230006-618417c9 |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 29.8 s | r-20261224T230006-6d3475f0 |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 29.7 s | r-20261224T230006-8aff4fb8 |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 30 s | r-20261224T230006-568078c9 |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 29.9 s | r-20261224T230006-3e80c856 |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 30 s | r-20261224T230006-38949e00 |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 29.5 s | r-20261224T230006-806e923b |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 29 s | r-20261224T230006-29ae2ba4 |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 30.1 s | r-20261224T230006-ded9b7db |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 30 s | r-20261224T230006-3053a2d9 |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 29.8 s | r-20261224T230006-86a0ea8e |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 29.9 s | r-20261224T230006-31697443 |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 29.9 s | r-20261224T230006-22903686 |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 29.8 s | r-20261224T230006-65034328 |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 29.9 s | r-20261224T230006-e5711583 |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 30 s | r-20261224T230006-c478311b |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 29.2 s | r-20261224T230006-e0ab9c6d |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 29 s | r-20261224T230006-6aaa80e1 |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 29.8 s | r-20261224T230006-b91a5c69 |  |
| 5 | 102 | a shared server | SIM-01, 32 at once | accepted | 29.6 s | r-20261224T230006-ebfba1f3 |  |
| 5 | 103 | a shared server | SIM-01, 8 at once | accepted | 3.62 s | r-20261224T230037-301a3bda |  |
| 5 | 103 | a shared server | SIM-01, 8 at once | accepted | 3.77 s | r-20261224T230037-85d54f5b |  |
| 5 | 103 | a shared server | SIM-01, 8 at once | accepted | 3.75 s | r-20261224T230037-2ba67d44 |  |
| 5 | 103 | a shared server | SIM-01, 8 at once | accepted | 3.73 s | r-20261224T230037-9e1137e8 |  |
| 5 | 103 | a shared server | SIM-01, 8 at once | accepted | 3.68 s | r-20261224T230037-219751b2 |  |
| 5 | 103 | a shared server | SIM-01, 8 at once | accepted | 3.7 s | r-20261224T230037-60aab08b |  |
| 5 | 103 | a shared server | SIM-01, 8 at once | accepted | 3.81 s | r-20261224T230037-958dea6d |  |
| 5 | 103 | a shared server | SIM-01, 8 at once | accepted | 3.73 s | r-20261224T230037-c435abb5 |  |
| 5 | 104 | no server | SIM-01, 8 at once | accepted | 3.76 s | r-20261224T230041-8b57a52d |  |
| 5 | 104 | no server | SIM-01, 8 at once | accepted | 3.79 s | r-20261224T230041-fc94d0e3 |  |
| 5 | 104 | no server | SIM-01, 8 at once | accepted | 3.75 s | r-20261224T230041-46382e3d |  |
| 5 | 104 | no server | SIM-01, 8 at once | accepted | 3.69 s | r-20261224T230041-29af702e |  |
| 5 | 104 | no server | SIM-01, 8 at once | accepted | 3.65 s | r-20261224T230041-f43ca4f0 |  |
| 5 | 104 | no server | SIM-01, 8 at once | accepted | 3.79 s | r-20261224T230041-0df25798 |  |
| 5 | 104 | no server | SIM-01, 8 at once | accepted | 3.7 s | r-20261224T230041-07e5ca0e |  |
| 5 | 104 | no server | SIM-01, 8 at once | accepted | 3.51 s | r-20261224T230041-8a3b0c3c |  |
| 5 | 105 | a shared server | SIM-01, 4 at once | accepted | 1.82 s | r-20261224T230045-3823a1c0 |  |
| 5 | 105 | a shared server | SIM-01, 4 at once | accepted | 1.84 s | r-20261224T230045-2ddb16c2 |  |
| 5 | 105 | a shared server | SIM-01, 4 at once | accepted | 1.81 s | r-20261224T230045-5979ebcc |  |
| 5 | 105 | a shared server | SIM-01, 4 at once | accepted | 1.84 s | r-20261224T230045-59d44bac |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 37.9 s | r-20261224T230047-be405000 |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.5 s | r-20261224T230047-9f817037 |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.4 s | r-20261224T230047-3cd3b08e |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.9 s | r-20261224T230047-9ef22710 |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.6 s | r-20261224T230047-1f7ba5d1 |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 37.5 s | r-20261224T230047-0cf9d1f3 |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38 s | r-20261224T230047-f3e599a3 |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.8 s | r-20261224T230047-35243c8f |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.8 s | r-20261224T230047-1f85bb3d |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.2 s | r-20261224T230047-290983c3 |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.7 s | r-20261224T230047-5bacfeca |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.8 s | r-20261224T230047-286aa9f1 |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.7 s | r-20261224T230047-e2166761 |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.3 s | r-20261224T230047-c46ba190 |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.5 s | r-20261224T230047-57b4a2ac |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.8 s | r-20261224T230047-6664e86a |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.6 s | r-20261224T230047-05b98058 |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.6 s | r-20261224T230047-1922a654 |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.7 s | r-20261224T230047-9592c00f |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.6 s | r-20261224T230047-8c1dd299 |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.7 s | r-20261224T230047-3a1a0ebf |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.6 s | r-20261224T230047-0dc49ed9 |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.4 s | r-20261224T230047-1730a7f0 |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.7 s | r-20261224T230047-526b4e6a |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.5 s | r-20261224T230047-c6eb31cc |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.6 s | r-20261224T230047-ddbc2c1a |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.5 s | r-20261224T230047-2219c838 |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.5 s | r-20261224T230047-348061ef |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.6 s | r-20261224T230047-2e6245a0 |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.4 s | r-20261224T230047-ae48ce26 |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.2 s | r-20261224T230047-982d59d4 |  |
| 5 | 106 | a server for each | SIM-01, 32 at once | accepted | 38.3 s | r-20261224T230047-bf0dda85 |  |
| 5 | 107 | a server for each | SIM-01, 4 at once | accepted | 2.18 s | r-20261224T230127-15d9f506 |  |
| 5 | 107 | a server for each | SIM-01, 4 at once | accepted | 2.43 s | r-20261224T230127-1548168b |  |
| 5 | 107 | a server for each | SIM-01, 4 at once | accepted | 2.22 s | r-20261224T230127-a40583d7 |  |
| 5 | 107 | a server for each | SIM-01, 4 at once | accepted | 2.19 s | r-20261224T230127-f2a5470a |  |
| 5 | 108 | a shared server | SIM-01 | accepted | 1.35 s | r-20261224T230130-15e9ce94 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 25.6 s | r-20261224T230131-cf4d25d6 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 25.9 s | r-20261224T230131-56ee95d2 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 25 s | r-20261224T230131-4a954173 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 26.1 s | r-20261224T230131-f1b4f59c |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 26.2 s | r-20261224T230131-2ddeb9f0 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 26.3 s | r-20261224T230131-74bb2843 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 26.2 s | r-20261224T230131-c3871506 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 24.7 s | r-20261224T230131-2a9ded67 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 25.5 s | r-20261224T230131-75740309 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 26.2 s | r-20261224T230131-88929885 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 26.3 s | r-20261224T230131-809e9178 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 26.1 s | r-20261224T230131-c99a8fb1 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 26.1 s | r-20261224T230131-8f753362 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 26.1 s | r-20261224T230131-62f8a39a |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 26.2 s | r-20261224T230131-4bcbdb5c |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T230131-99e87c71 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 26.2 s | r-20261224T230131-10e832a9 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 26.3 s | r-20261224T230131-b63e0248 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 25.6 s | r-20261224T230131-aeb1eba4 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 26 s | r-20261224T230131-54dfecc4 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 26 s | r-20261224T230131-5a8fc5c8 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 26.1 s | r-20261224T230131-67a26786 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 26 s | r-20261224T230131-3ed6ed49 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 26.1 s | r-20261224T230131-5f8948d8 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 26.1 s | r-20261224T230131-d2833d80 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T230131-90b42f0b |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 26 s | r-20261224T230131-0a1cf4e5 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 23.6 s | r-20261224T230131-ec2b67cd |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 26 s | r-20261224T230131-d10a0d6a |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 26.1 s | r-20261224T230131-7ad4a061 |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 25.7 s | r-20261224T230131-6867163f |  |
| 5 | 109 | no server | SIM-01, 32 at once | accepted | 26 s | r-20261224T230131-4206be3e |  |
| 5 | 110 | a server for each | SIM-01 | accepted | 1.41 s | r-20261224T230158-218eb656 |  |
| 6 | 111 | no server | SIM-01, 8 at once | accepted | 3.59 s | r-20261224T230200-e19bd1b2 |  |
| 6 | 111 | no server | SIM-01, 8 at once | accepted | 3.62 s | r-20261224T230200-f7e8223d |  |
| 6 | 111 | no server | SIM-01, 8 at once | accepted | 3.56 s | r-20261224T230200-9abef71e |  |
| 6 | 111 | no server | SIM-01, 8 at once | accepted | 3.58 s | r-20261224T230200-20fc2be0 |  |
| 6 | 111 | no server | SIM-01, 8 at once | accepted | 3.63 s | r-20261224T230200-290a757d |  |
| 6 | 111 | no server | SIM-01, 8 at once | accepted | 3.36 s | r-20261224T230200-5b799ad8 |  |
| 6 | 111 | no server | SIM-01, 8 at once | accepted | 3.53 s | r-20261224T230200-413c23bf |  |
| 6 | 111 | no server | SIM-01, 8 at once | accepted | 3.63 s | r-20261224T230200-7edf031f |  |
| 6 | 112 | a server for each | SIM-01 | accepted | 1.41 s | r-20261224T230204-c7476483 |  |
| 6 | 113 | a server for each | SIM-01, 4 at once | accepted | 2.22 s | r-20261224T230205-13043917 |  |
| 6 | 113 | a server for each | SIM-01, 4 at once | accepted | 2.18 s | r-20261224T230205-3e10a6e9 |  |
| 6 | 113 | a server for each | SIM-01, 4 at once | accepted | 2.15 s | r-20261224T230205-c8e1574e |  |
| 6 | 113 | a server for each | SIM-01, 4 at once | accepted | 2.15 s | r-20261224T230205-297ca7db |  |
| 6 | 114 | a server for each | SIM-01, 2 at once | accepted | 1.55 s | r-20261224T230207-bcebc097 |  |
| 6 | 114 | a server for each | SIM-01, 2 at once | accepted | 1.54 s | r-20261224T230207-20741bcc |  |
| 6 | 115 | a server for each | SIM-01, 16 at once | accepted | 13 s | r-20261224T230209-170e0af7 |  |
| 6 | 115 | a server for each | SIM-01, 16 at once | accepted | 12.9 s | r-20261224T230209-a3c62a17 |  |
| 6 | 115 | a server for each | SIM-01, 16 at once | accepted | 12.9 s | r-20261224T230209-64496556 |  |
| 6 | 115 | a server for each | SIM-01, 16 at once | accepted | 12.5 s | r-20261224T230209-626cae45 |  |
| 6 | 115 | a server for each | SIM-01, 16 at once | accepted | 12.1 s | r-20261224T230209-5215b3ea |  |
| 6 | 115 | a server for each | SIM-01, 16 at once | accepted | 12.8 s | r-20261224T230209-99481d70 |  |
| 6 | 115 | a server for each | SIM-01, 16 at once | accepted | 13 s | r-20261224T230209-b84343ea |  |
| 6 | 115 | a server for each | SIM-01, 16 at once | accepted | 12.8 s | r-20261224T230209-28f7918c |  |
| 6 | 115 | a server for each | SIM-01, 16 at once | accepted | 12.8 s | r-20261224T230209-4a9a5e48 |  |
| 6 | 115 | a server for each | SIM-01, 16 at once | accepted | 12.7 s | r-20261224T230209-b36796f9 |  |
| 6 | 115 | a server for each | SIM-01, 16 at once | accepted | 12 s | r-20261224T230209-9907ffbb |  |
| 6 | 115 | a server for each | SIM-01, 16 at once | accepted | 13 s | r-20261224T230209-f4c7ba62 |  |
| 6 | 115 | a server for each | SIM-01, 16 at once | accepted | 12.7 s | r-20261224T230209-2f13b64e |  |
| 6 | 115 | a server for each | SIM-01, 16 at once | accepted | 12.9 s | r-20261224T230209-4f498fdb |  |
| 6 | 115 | a server for each | SIM-01, 16 at once | accepted | 12.5 s | r-20261224T230209-e08e8a01 |  |
| 6 | 115 | a server for each | SIM-01, 16 at once | accepted | 12.8 s | r-20261224T230209-0b5a4932 |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 29.9 s | r-20261224T230222-3b330794 |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 30 s | r-20261224T230222-0cf81f60 |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 30.1 s | r-20261224T230222-20be8ff1 |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 30.2 s | r-20261224T230222-300c73a9 |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 29.6 s | r-20261224T230222-cd44ffb3 |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 29 s | r-20261224T230222-c5e743d7 |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 28.2 s | r-20261224T230222-58ac1a9f |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 30 s | r-20261224T230222-7dab2c0f |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 30 s | r-20261224T230222-2db3d71f |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 30.2 s | r-20261224T230222-9f2c9133 |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 30.2 s | r-20261224T230222-afc3aabd |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 29.6 s | r-20261224T230222-b4c445f2 |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 29.7 s | r-20261224T230222-bc8190aa |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 30 s | r-20261224T230222-a934083d |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 30.2 s | r-20261224T230222-23b7e924 |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 30.3 s | r-20261224T230222-da6bac88 |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 29.8 s | r-20261224T230222-3e39a8dd |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 30 s | r-20261224T230222-035c1a7a |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 29.9 s | r-20261224T230222-2aa78c0a |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 29.9 s | r-20261224T230222-5e24d798 |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 29.3 s | r-20261224T230222-16fa9d24 |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 29.9 s | r-20261224T230222-e2692060 |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 29.8 s | r-20261224T230222-442b81a9 |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 29.8 s | r-20261224T230222-3d568594 |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 30.1 s | r-20261224T230222-1af94004 |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 29.9 s | r-20261224T230222-750861b5 |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 29.9 s | r-20261224T230222-aef67725 |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 29.9 s | r-20261224T230222-7bacf31d |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 30 s | r-20261224T230222-d7d27129 |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 30 s | r-20261224T230222-d07237b9 |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 29.9 s | r-20261224T230222-7d85d1a7 |  |
| 6 | 116 | a shared server | SIM-01, 32 at once | accepted | 29.9 s | r-20261224T230222-17c90937 |  |
| 6 | 117 | no server | SIM-01 | accepted | 1.3 s | r-20261224T230254-1b747973 |  |
| 6 | 118 | a server for each | SIM-01, 8 at once | accepted | 4.41 s | r-20261224T230255-c516a8bb |  |
| 6 | 118 | a server for each | SIM-01, 8 at once | accepted | 4.53 s | r-20261224T230255-a52b7bae |  |
| 6 | 118 | a server for each | SIM-01, 8 at once | accepted | 4.58 s | r-20261224T230255-2f8d2e97 |  |
| 6 | 118 | a server for each | SIM-01, 8 at once | accepted | 4.57 s | r-20261224T230255-da33213d |  |
| 6 | 118 | a server for each | SIM-01, 8 at once | accepted | 4.45 s | r-20261224T230255-be22cc64 |  |
| 6 | 118 | a server for each | SIM-01, 8 at once | accepted | 4.53 s | r-20261224T230255-2fc0e099 |  |
| 6 | 118 | a server for each | SIM-01, 8 at once | accepted | 4.5 s | r-20261224T230255-f013cb0b |  |
| 6 | 118 | a server for each | SIM-01, 8 at once | accepted | 4.6 s | r-20261224T230255-d7ade1c8 |  |
| 6 | 119 | no server | SIM-01, 4 at once | accepted | 1.74 s | r-20261224T230300-c91012cc |  |
| 6 | 119 | no server | SIM-01, 4 at once | accepted | 1.78 s | r-20261224T230300-76eb8542 |  |
| 6 | 119 | no server | SIM-01, 4 at once | accepted | 1.77 s | r-20261224T230300-5c2ef087 |  |
| 6 | 119 | no server | SIM-01, 4 at once | accepted | 1.72 s | r-20261224T230300-fae39ff1 |  |
| 6 | 120 | a shared server | SIM-01, 16 at once | accepted | 9.07 s | r-20261224T230302-f3172e46 |  |
| 6 | 120 | a shared server | SIM-01, 16 at once | accepted | 9.54 s | r-20261224T230302-a5098d9a |  |
| 6 | 120 | a shared server | SIM-01, 16 at once | accepted | 9.13 s | r-20261224T230302-76f6d0ea |  |
| 6 | 120 | a shared server | SIM-01, 16 at once | accepted | 9.51 s | r-20261224T230302-cb446143 |  |
| 6 | 120 | a shared server | SIM-01, 16 at once | accepted | 9.59 s | r-20261224T230302-84883eda |  |
| 6 | 120 | a shared server | SIM-01, 16 at once | accepted | 9.62 s | r-20261224T230302-c589f0fa |  |
| 6 | 120 | a shared server | SIM-01, 16 at once | accepted | 9.44 s | r-20261224T230302-72e134b3 |  |
| 6 | 120 | a shared server | SIM-01, 16 at once | accepted | 8.94 s | r-20261224T230302-cf81efc1 |  |
| 6 | 120 | a shared server | SIM-01, 16 at once | accepted | 9.47 s | r-20261224T230302-af36825a |  |
| 6 | 120 | a shared server | SIM-01, 16 at once | accepted | 9.38 s | r-20261224T230302-2fbb636c |  |
| 6 | 120 | a shared server | SIM-01, 16 at once | accepted | 9.18 s | r-20261224T230302-d7617603 |  |
| 6 | 120 | a shared server | SIM-01, 16 at once | accepted | 9.48 s | r-20261224T230302-75c26dd6 |  |
| 6 | 120 | a shared server | SIM-01, 16 at once | accepted | 9.5 s | r-20261224T230302-3535714b |  |
| 6 | 120 | a shared server | SIM-01, 16 at once | accepted | 9.52 s | r-20261224T230302-620f0de0 |  |
| 6 | 120 | a shared server | SIM-01, 16 at once | accepted | 8.66 s | r-20261224T230302-e42e9f42 |  |
| 6 | 120 | a shared server | SIM-01, 16 at once | accepted | 9.36 s | r-20261224T230302-5af16d1f |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.8 s | r-20261224T230312-ecca21f5 |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 25.3 s | r-20261224T230312-7eceb459 |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.4 s | r-20261224T230312-9557ec13 |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.6 s | r-20261224T230312-f3d7d4f5 |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.8 s | r-20261224T230312-9b91c494 |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.8 s | r-20261224T230312-4371cd91 |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 25.7 s | r-20261224T230312-6286c642 |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.8 s | r-20261224T230312-edc5ac4a |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.4 s | r-20261224T230312-f22eab57 |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.9 s | r-20261224T230312-021cdf2b |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.6 s | r-20261224T230312-d07f8597 |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 25.2 s | r-20261224T230312-b89078b2 |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.5 s | r-20261224T230312-93ca2074 |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.7 s | r-20261224T230312-ea5ed09e |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.7 s | r-20261224T230312-4ceb237a |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.8 s | r-20261224T230312-bd07a41a |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.5 s | r-20261224T230312-039fd424 |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.6 s | r-20261224T230312-e9839098 |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.4 s | r-20261224T230312-01c765f7 |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.7 s | r-20261224T230312-7ee6de3d |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.7 s | r-20261224T230312-7736a6ea |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.5 s | r-20261224T230312-ba949a2b |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.7 s | r-20261224T230312-b07c5c9d |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.7 s | r-20261224T230312-1ac02419 |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.4 s | r-20261224T230312-6bee2b7f |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 25.8 s | r-20261224T230312-42c27909 |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.6 s | r-20261224T230312-2f26506b |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.5 s | r-20261224T230312-e588c479 |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.3 s | r-20261224T230312-55c03d0f |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.4 s | r-20261224T230312-21f180b3 |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.2 s | r-20261224T230312-b938fc36 |  |
| 6 | 121 | no server | SIM-01, 32 at once | accepted | 26.5 s | r-20261224T230312-76b8aad5 |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 38.1 s | r-20261224T230340-df639dbc |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 37.2 s | r-20261224T230340-42c60abf |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 38.5 s | r-20261224T230340-59396d62 |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 38.1 s | r-20261224T230340-52a9bf94 |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 38.1 s | r-20261224T230340-a43cf89f |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 38.5 s | r-20261224T230340-3ebd48f6 |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 37.4 s | r-20261224T230340-0a7b9660 |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 38.4 s | r-20261224T230340-9a06a652 |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 38.4 s | r-20261224T230340-2798215b |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 38.5 s | r-20261224T230340-cd3f674b |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 38 s | r-20261224T230340-1c3ba4f6 |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 37.8 s | r-20261224T230340-d4a2d4a7 |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 38.4 s | r-20261224T230340-fae1bf72 |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 37.8 s | r-20261224T230340-9e4a2a8e |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 38.3 s | r-20261224T230340-f65fc210 |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 37.7 s | r-20261224T230340-fded0e7f |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 37.8 s | r-20261224T230340-d0a48437 |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 38.2 s | r-20261224T230340-21dd0a27 |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 37.8 s | r-20261224T230340-a153c27a |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 38.1 s | r-20261224T230340-fe0e1162 |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 38.3 s | r-20261224T230340-8163e001 |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 38.3 s | r-20261224T230340-a9bcbd76 |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 38.3 s | r-20261224T230340-f037386a |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 38.3 s | r-20261224T230340-1124e8f0 |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 37.9 s | r-20261224T230340-83904b45 |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 37.8 s | r-20261224T230340-afe42578 |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 38.2 s | r-20261224T230340-8fa41de7 |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 38.1 s | r-20261224T230340-743589b0 |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 38.1 s | r-20261224T230340-ee82d0a4 |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 38.1 s | r-20261224T230340-51846ea6 |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 38.1 s | r-20261224T230340-2ef2669a |  |
| 6 | 122 | a server for each | SIM-01, 32 at once | accepted | 38.1 s | r-20261224T230340-1fe76673 |  |
| 6 | 123 | a shared server | SIM-01 | accepted | 1.23 s | r-20261224T230419-a77e05e7 |  |
| 6 | 124 | a shared server | SIM-01, 8 at once | accepted | 3.84 s | r-20261224T230420-de93d688 |  |
| 6 | 124 | a shared server | SIM-01, 8 at once | accepted | 3.74 s | r-20261224T230420-015c068a |  |
| 6 | 124 | a shared server | SIM-01, 8 at once | accepted | 3.65 s | r-20261224T230420-f6d5d14c |  |
| 6 | 124 | a shared server | SIM-01, 8 at once | accepted | 3.54 s | r-20261224T230420-404e13e9 |  |
| 6 | 124 | a shared server | SIM-01, 8 at once | accepted | 3.77 s | r-20261224T230420-e3d7793e |  |
| 6 | 124 | a shared server | SIM-01, 8 at once | accepted | 3.49 s | r-20261224T230420-f645a7ce |  |
| 6 | 124 | a shared server | SIM-01, 8 at once | accepted | 3.75 s | r-20261224T230420-c58c50b6 |  |
| 6 | 124 | a shared server | SIM-01, 8 at once | accepted | 3.8 s | r-20261224T230420-1fb88397 |  |
| 6 | 125 | no server | SIM-01, 16 at once | accepted | 8.73 s | r-20261224T230424-030b4d0a |  |
| 6 | 125 | no server | SIM-01, 16 at once | accepted | 8.88 s | r-20261224T230424-ccec92e4 |  |
| 6 | 125 | no server | SIM-01, 16 at once | accepted | 8.29 s | r-20261224T230424-732427c4 |  |
| 6 | 125 | no server | SIM-01, 16 at once | accepted | 8.86 s | r-20261224T230424-7d1a6ad0 |  |
| 6 | 125 | no server | SIM-01, 16 at once | accepted | 8.61 s | r-20261224T230424-aaff8767 |  |
| 6 | 125 | no server | SIM-01, 16 at once | accepted | 8.7 s | r-20261224T230424-7a913dde |  |
| 6 | 125 | no server | SIM-01, 16 at once | accepted | 8.86 s | r-20261224T230424-223b0fd3 |  |
| 6 | 125 | no server | SIM-01, 16 at once | accepted | 8.6 s | r-20261224T230424-8ffede26 |  |
| 6 | 125 | no server | SIM-01, 16 at once | accepted | 8.85 s | r-20261224T230424-b89eeb8f |  |
| 6 | 125 | no server | SIM-01, 16 at once | accepted | 8.89 s | r-20261224T230424-13c8c6e8 |  |
| 6 | 125 | no server | SIM-01, 16 at once | accepted | 8.75 s | r-20261224T230424-5362a4fe |  |
| 6 | 125 | no server | SIM-01, 16 at once | accepted | 8.86 s | r-20261224T230424-41ce862b |  |
| 6 | 125 | no server | SIM-01, 16 at once | accepted | 8.71 s | r-20261224T230424-18b31b59 |  |
| 6 | 125 | no server | SIM-01, 16 at once | accepted | 8.87 s | r-20261224T230424-0d7d5f17 |  |
| 6 | 125 | no server | SIM-01, 16 at once | accepted | 8.63 s | r-20261224T230424-82e3302d |  |
| 6 | 125 | no server | SIM-01, 16 at once | accepted | 8.84 s | r-20261224T230424-4d63e5d2 |  |
| 6 | 126 | a shared server | SIM-01, 4 at once | accepted | 1.85 s | r-20261224T230433-cacff65e |  |
| 6 | 126 | a shared server | SIM-01, 4 at once | accepted | 1.84 s | r-20261224T230433-5d2c0156 |  |
| 6 | 126 | a shared server | SIM-01, 4 at once | accepted | 1.83 s | r-20261224T230433-75ad3905 |  |
| 6 | 126 | a shared server | SIM-01, 4 at once | accepted | 1.77 s | r-20261224T230433-5717a144 |  |
| 6 | 127 | no server | SIM-01, 2 at once | accepted | 1.3 s | r-20261224T230435-032c557a |  |
| 6 | 127 | no server | SIM-01, 2 at once | accepted | 1.29 s | r-20261224T230435-664abd03 |  |
| 6 | 128 | a shared server | SIM-01, 2 at once | accepted | 1.28 s | r-20261224T230437-af60cbf8 |  |
| 6 | 128 | a shared server | SIM-01, 2 at once | accepted | 1.32 s | r-20261224T230437-b0861873 |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.4 s | r-20261224T230438-4b50229a |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.7 s | r-20261224T230438-c6096057 |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 37.7 s | r-20261224T230438-e6ac0242 |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.3 s | r-20261224T230438-e355f764 |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 38.9 s | r-20261224T230438-302f1272 |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.7 s | r-20261224T230438-47e57877 |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.6 s | r-20261224T230438-60deb246 |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.6 s | r-20261224T230438-c6f2a118 |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.4 s | r-20261224T230438-2d8bcdde |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.5 s | r-20261224T230438-be25d203 |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.6 s | r-20261224T230438-caad0756 |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.6 s | r-20261224T230438-c459cbe5 |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.6 s | r-20261224T230438-388463ab |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.6 s | r-20261224T230438-db527605 |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.5 s | r-20261224T230438-26c30dc8 |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.4 s | r-20261224T230438-8ecedef0 |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.5 s | r-20261224T230438-f20cbcd7 |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.3 s | r-20261224T230438-96a333c1 |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 38.5 s | r-20261224T230438-0e44227f |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.4 s | r-20261224T230438-a4552dd6 |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.3 s | r-20261224T230438-af1268ff |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.5 s | r-20261224T230438-041800b6 |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.4 s | r-20261224T230438-9ab78b66 |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.3 s | r-20261224T230438-ce9698e9 |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39 s | r-20261224T230438-23f55eeb |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.5 s | r-20261224T230438-56c4d3c9 |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39 s | r-20261224T230438-74b0c9a8 |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.3 s | r-20261224T230438-eb5a3119 |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.4 s | r-20261224T230438-e7964ffe |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.2 s | r-20261224T230438-38d478fc |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.4 s | r-20261224T230438-10c66f8c |  |
| 7 | 129 | a server for each | SIM-01, 32 at once | accepted | 39.2 s | r-20261224T230438-afdd417a |  |
| 7 | 130 | a shared server | SIM-01 | accepted | 1.23 s | r-20261224T230519-1bf8b11f |  |
| 7 | 131 | a shared server | SIM-01, 4 at once | accepted | 1.88 s | r-20261224T230520-dbd6a9ba |  |
| 7 | 131 | a shared server | SIM-01, 4 at once | accepted | 1.86 s | r-20261224T230520-fe6324bd |  |
| 7 | 131 | a shared server | SIM-01, 4 at once | accepted | 1.84 s | r-20261224T230520-44414421 |  |
| 7 | 131 | a shared server | SIM-01, 4 at once | accepted | 1.87 s | r-20261224T230520-22e1603b |  |
| 7 | 132 | no server | SIM-01, 8 at once | accepted | 3.48 s | r-20261224T230522-15990d0b |  |
| 7 | 132 | no server | SIM-01, 8 at once | accepted | 3.52 s | r-20261224T230522-7da6ccaf |  |
| 7 | 132 | no server | SIM-01, 8 at once | accepted | 3.59 s | r-20261224T230522-511bb2e3 |  |
| 7 | 132 | no server | SIM-01, 8 at once | accepted | 3.62 s | r-20261224T230522-f4e2ff17 |  |
| 7 | 132 | no server | SIM-01, 8 at once | accepted | 3.55 s | r-20261224T230522-2a6b90ee |  |
| 7 | 132 | no server | SIM-01, 8 at once | accepted | 3.6 s | r-20261224T230522-fff9d49d |  |
| 7 | 132 | no server | SIM-01, 8 at once | accepted | 3.65 s | r-20261224T230522-4964e36e |  |
| 7 | 132 | no server | SIM-01, 8 at once | accepted | 3.57 s | r-20261224T230522-b0a1b711 |  |
| 7 | 133 | a shared server | SIM-01, 8 at once | accepted | 4.06 s | r-20261224T230526-fd4f64db |  |
| 7 | 133 | a shared server | SIM-01, 8 at once | accepted | 3.95 s | r-20261224T230526-a94fbd18 |  |
| 7 | 133 | a shared server | SIM-01, 8 at once | accepted | 3.88 s | r-20261224T230526-6d41a1bb |  |
| 7 | 133 | a shared server | SIM-01, 8 at once | accepted | 3.88 s | r-20261224T230526-db34506d |  |
| 7 | 133 | a shared server | SIM-01, 8 at once | accepted | 3.79 s | r-20261224T230526-ba8859d6 |  |
| 7 | 133 | a shared server | SIM-01, 8 at once | accepted | 3.85 s | r-20261224T230526-3ea06110 |  |
| 7 | 133 | a shared server | SIM-01, 8 at once | accepted | 4.01 s | r-20261224T230526-629447e3 |  |
| 7 | 133 | a shared server | SIM-01, 8 at once | accepted | 3.88 s | r-20261224T230526-ffa2c21f |  |
| 7 | 134 | a server for each | SIM-01, 8 at once | accepted | 4.9 s | r-20261224T230530-4acc636d |  |
| 7 | 134 | a server for each | SIM-01, 8 at once | accepted | 4.95 s | r-20261224T230530-82d65735 |  |
| 7 | 134 | a server for each | SIM-01, 8 at once | accepted | 4.92 s | r-20261224T230530-088767cf |  |
| 7 | 134 | a server for each | SIM-01, 8 at once | accepted | 4.88 s | r-20261224T230530-c4221614 |  |
| 7 | 134 | a server for each | SIM-01, 8 at once | accepted | 4.91 s | r-20261224T230530-bc231d25 |  |
| 7 | 134 | a server for each | SIM-01, 8 at once | accepted | 4.84 s | r-20261224T230530-dc8a3316 |  |
| 7 | 134 | a server for each | SIM-01, 8 at once | accepted | 4.8 s | r-20261224T230530-bf0ba57d |  |
| 7 | 134 | a server for each | SIM-01, 8 at once | accepted | 4.92 s | r-20261224T230530-6f924a97 |  |
| 7 | 135 | no server | SIM-01, 16 at once | accepted | 9.15 s | r-20261224T230535-ad3743cc |  |
| 7 | 135 | no server | SIM-01, 16 at once | accepted | 9 s | r-20261224T230535-7d4bcfce |  |
| 7 | 135 | no server | SIM-01, 16 at once | accepted | 8.98 s | r-20261224T230535-47cdafc8 |  |
| 7 | 135 | no server | SIM-01, 16 at once | accepted | 9.06 s | r-20261224T230535-7b702b13 |  |
| 7 | 135 | no server | SIM-01, 16 at once | accepted | 9.03 s | r-20261224T230535-44f2c74c |  |
| 7 | 135 | no server | SIM-01, 16 at once | accepted | 9.04 s | r-20261224T230535-c2c5c3a7 |  |
| 7 | 135 | no server | SIM-01, 16 at once | accepted | 8.29 s | r-20261224T230535-3fa5c407 |  |
| 7 | 135 | no server | SIM-01, 16 at once | accepted | 8.98 s | r-20261224T230535-4da82eb5 |  |
| 7 | 135 | no server | SIM-01, 16 at once | accepted | 8.55 s | r-20261224T230535-07ac6fd1 |  |
| 7 | 135 | no server | SIM-01, 16 at once | accepted | 8.5 s | r-20261224T230535-7c759a42 |  |
| 7 | 135 | no server | SIM-01, 16 at once | accepted | 8.86 s | r-20261224T230535-dcf8d7d1 |  |
| 7 | 135 | no server | SIM-01, 16 at once | accepted | 8.82 s | r-20261224T230535-f0409d3d |  |
| 7 | 135 | no server | SIM-01, 16 at once | accepted | 8.68 s | r-20261224T230535-1f54e2f7 |  |
| 7 | 135 | no server | SIM-01, 16 at once | accepted | 8.77 s | r-20261224T230535-136f87f8 |  |
| 7 | 135 | no server | SIM-01, 16 at once | accepted | 8.83 s | r-20261224T230535-aa1d14f4 |  |
| 7 | 135 | no server | SIM-01, 16 at once | accepted | 8.87 s | r-20261224T230535-4f2917e4 |  |
| 7 | 136 | a shared server | SIM-01, 2 at once | accepted | 1.37 s | r-20261224T230545-a22e8873 |  |
| 7 | 136 | a shared server | SIM-01, 2 at once | accepted | 1.36 s | r-20261224T230545-91f525bc |  |
| 7 | 137 | no server | SIM-01 | accepted | 1.25 s | r-20261224T230546-8fbb5f40 |  |
| 7 | 138 | a server for each | SIM-01, 16 at once | accepted | 11.2 s | r-20261224T230548-4c79fcbb |  |
| 7 | 138 | a server for each | SIM-01, 16 at once | accepted | 11.7 s | r-20261224T230548-5be75b5d |  |
| 7 | 138 | a server for each | SIM-01, 16 at once | accepted | 11.6 s | r-20261224T230548-10807c07 |  |
| 7 | 138 | a server for each | SIM-01, 16 at once | accepted | 11.8 s | r-20261224T230548-6736748e |  |
| 7 | 138 | a server for each | SIM-01, 16 at once | accepted | 11.7 s | r-20261224T230548-9faf3ad9 |  |
| 7 | 138 | a server for each | SIM-01, 16 at once | accepted | 11.8 s | r-20261224T230548-0aff8a77 |  |
| 7 | 138 | a server for each | SIM-01, 16 at once | accepted | 11.6 s | r-20261224T230548-25fda18d |  |
| 7 | 138 | a server for each | SIM-01, 16 at once | accepted | 11.6 s | r-20261224T230548-3fa8a86d |  |
| 7 | 138 | a server for each | SIM-01, 16 at once | accepted | 11.4 s | r-20261224T230548-f14477d8 |  |
| 7 | 138 | a server for each | SIM-01, 16 at once | accepted | 11.7 s | r-20261224T230548-e49f0a14 |  |
| 7 | 138 | a server for each | SIM-01, 16 at once | accepted | 11.6 s | r-20261224T230548-ce8c459b |  |
| 7 | 138 | a server for each | SIM-01, 16 at once | accepted | 11.6 s | r-20261224T230548-ff6d8e63 |  |
| 7 | 138 | a server for each | SIM-01, 16 at once | accepted | 11.2 s | r-20261224T230548-ca1608c7 |  |
| 7 | 138 | a server for each | SIM-01, 16 at once | accepted | 11.6 s | r-20261224T230548-2ecc7e5e |  |
| 7 | 138 | a server for each | SIM-01, 16 at once | accepted | 11.4 s | r-20261224T230548-0fb8869e |  |
| 7 | 138 | a server for each | SIM-01, 16 at once | accepted | 11.6 s | r-20261224T230548-e1fd41d8 |  |
| 7 | 139 | no server | SIM-01, 4 at once | accepted | 1.77 s | r-20261224T230600-ef3d2dab |  |
| 7 | 139 | no server | SIM-01, 4 at once | accepted | 1.76 s | r-20261224T230600-7a6637a4 |  |
| 7 | 139 | no server | SIM-01, 4 at once | accepted | 1.72 s | r-20261224T230600-f0b4fbe3 |  |
| 7 | 139 | no server | SIM-01, 4 at once | accepted | 1.76 s | r-20261224T230600-3e2a3ce6 |  |
| 7 | 140 | a server for each | SIM-01, 2 at once | accepted | 1.69 s | r-20261224T230602-1ccb2bdb |  |
| 7 | 140 | a server for each | SIM-01, 2 at once | accepted | 1.64 s | r-20261224T230602-ef046024 |  |
| 7 | 141 | a shared server | SIM-01, 16 at once | accepted | 9.44 s | r-20261224T230603-97a65820 |  |
| 7 | 141 | a shared server | SIM-01, 16 at once | accepted | 9.52 s | r-20261224T230603-ff00a0f3 |  |
| 7 | 141 | a shared server | SIM-01, 16 at once | accepted | 9.54 s | r-20261224T230603-ec75ad76 |  |
| 7 | 141 | a shared server | SIM-01, 16 at once | accepted | 9.6 s | r-20261224T230603-a8366ddb |  |
| 7 | 141 | a shared server | SIM-01, 16 at once | accepted | 9.27 s | r-20261224T230603-fd93b810 |  |
| 7 | 141 | a shared server | SIM-01, 16 at once | accepted | 9.57 s | r-20261224T230603-bc0b729b |  |
| 7 | 141 | a shared server | SIM-01, 16 at once | accepted | 9.57 s | r-20261224T230603-897efd32 |  |
| 7 | 141 | a shared server | SIM-01, 16 at once | accepted | 9.64 s | r-20261224T230603-b22d8e01 |  |
| 7 | 141 | a shared server | SIM-01, 16 at once | accepted | 9.37 s | r-20261224T230603-883a317f |  |
| 7 | 141 | a shared server | SIM-01, 16 at once | accepted | 9.11 s | r-20261224T230603-7bf9c12b |  |
| 7 | 141 | a shared server | SIM-01, 16 at once | accepted | 9.62 s | r-20261224T230603-5cab1661 |  |
| 7 | 141 | a shared server | SIM-01, 16 at once | accepted | 9.29 s | r-20261224T230603-0d43f0b0 |  |
| 7 | 141 | a shared server | SIM-01, 16 at once | accepted | 9.5 s | r-20261224T230603-e5563ba3 |  |
| 7 | 141 | a shared server | SIM-01, 16 at once | accepted | 9.5 s | r-20261224T230603-e778d71e |  |
| 7 | 141 | a shared server | SIM-01, 16 at once | accepted | 9.56 s | r-20261224T230603-8bd37870 |  |
| 7 | 141 | a shared server | SIM-01, 16 at once | accepted | 9.46 s | r-20261224T230603-b10322dc |  |
| 7 | 142 | a server for each | SIM-01, 4 at once | accepted | 2.2 s | r-20261224T230614-d1476f90 |  |
| 7 | 142 | a server for each | SIM-01, 4 at once | accepted | 2.15 s | r-20261224T230614-01507846 |  |
| 7 | 142 | a server for each | SIM-01, 4 at once | accepted | 2.18 s | r-20261224T230614-358a8920 |  |
| 7 | 142 | a server for each | SIM-01, 4 at once | accepted | 2.22 s | r-20261224T230614-2c208132 |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.5 s | r-20261224T230616-5c722870 |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.5 s | r-20261224T230616-46f85f7c |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27 s | r-20261224T230616-3a8f1ce2 |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.6 s | r-20261224T230616-30c97c49 |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.2 s | r-20261224T230616-8f7bfc73 |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.7 s | r-20261224T230616-c7f20a07 |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 26.4 s | r-20261224T230616-a72ff597 |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.4 s | r-20261224T230616-af8dcc8d |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.3 s | r-20261224T230616-0872efc8 |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 26 s | r-20261224T230616-09c4cf69 |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.4 s | r-20261224T230616-1a43a0f7 |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.4 s | r-20261224T230616-74144301 |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.6 s | r-20261224T230616-2853b9e9 |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.6 s | r-20261224T230616-386577ad |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.3 s | r-20261224T230616-741da445 |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.6 s | r-20261224T230616-cd7f2d9c |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 26.9 s | r-20261224T230616-a3d6370d |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.6 s | r-20261224T230616-379d312b |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.5 s | r-20261224T230616-d45a2f6b |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.6 s | r-20261224T230616-66cba7a4 |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.4 s | r-20261224T230616-32b85fc7 |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.4 s | r-20261224T230616-3b9ad312 |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.5 s | r-20261224T230616-f9ffd463 |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27 s | r-20261224T230616-4b9eaeb1 |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.3 s | r-20261224T230616-258c4074 |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.3 s | r-20261224T230616-fb541828 |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.2 s | r-20261224T230616-e667029a |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.2 s | r-20261224T230616-29cbb866 |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.1 s | r-20261224T230616-0d5c12a8 |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.2 s | r-20261224T230616-532155b3 |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27.2 s | r-20261224T230616-c010b259 |  |
| 7 | 143 | no server | SIM-01, 32 at once | accepted | 27 s | r-20261224T230616-cc1361fd |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 27.7 s | r-20261224T230644-1f37369e |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29 s | r-20261224T230644-ead53ff0 |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29.4 s | r-20261224T230644-cc849741 |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29.2 s | r-20261224T230644-163727ad |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 28.6 s | r-20261224T230644-e007d6ce |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 28.9 s | r-20261224T230644-bb36702a |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29.3 s | r-20261224T230644-5d6a4222 |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29.5 s | r-20261224T230644-dd4ce1ff |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 28.8 s | r-20261224T230644-084ad9d9 |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29.5 s | r-20261224T230644-9fbcd249 |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29.5 s | r-20261224T230644-69965023 |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29.2 s | r-20261224T230644-49ac7371 |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 28.9 s | r-20261224T230644-8b2d4cff |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29.3 s | r-20261224T230644-80607c17 |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29.4 s | r-20261224T230644-ad112fb2 |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29.1 s | r-20261224T230644-7fdc28e1 |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29.3 s | r-20261224T230644-cc459254 |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29.3 s | r-20261224T230644-a5fa2aec |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29.2 s | r-20261224T230644-cc54fac5 |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29.2 s | r-20261224T230644-a05a6cd8 |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29.2 s | r-20261224T230644-3128e321 |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29.3 s | r-20261224T230644-f3caaa82 |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29.2 s | r-20261224T230644-3380195c |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29.4 s | r-20261224T230644-34af6c77 |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 28.4 s | r-20261224T230644-2744dad4 |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29.1 s | r-20261224T230644-b5194c3e |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29 s | r-20261224T230644-581a71e7 |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29.1 s | r-20261224T230644-3bb67c99 |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29.2 s | r-20261224T230644-a9b07170 |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29 s | r-20261224T230644-474e77b3 |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29 s | r-20261224T230644-cdf27b29 |  |
| 7 | 144 | a shared server | SIM-01, 32 at once | accepted | 29.1 s | r-20261224T230644-be5aa74b |  |
| 7 | 145 | a server for each | SIM-01 | accepted | 1.39 s | r-20261224T230715-7f975721 |  |
| 7 | 146 | no server | SIM-01, 2 at once | accepted | 1.25 s | r-20261224T230716-a19e31b7 |  |
| 7 | 146 | no server | SIM-01, 2 at once | accepted | 1.27 s | r-20261224T230716-1cfe3612 |  |

