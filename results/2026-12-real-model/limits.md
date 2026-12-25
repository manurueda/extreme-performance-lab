## The most that each part could give

Of 15 accepted runs of the arm \`standard\` of EXP-0001, along the critical path.

### How many times faster the whole task would be

| phase | of the whole | in one run | twice as fast | 10 times | if it took no time |
|---|---:|---|---:|---:|---:|
| generation | 80% | 41.9% to 94.8% | 1.67x | 3.58x | 5.01x |
| tools | 10.9% | 0.3% to 53.5% | 1.06x | 1.11x | 1.12x |
| waiting | 5.1% | 1.4% to 13.6% | 1.03x | 1.05x | 1.05x |
| validation | 3.3% | 1.2% to 4.7% | 1.02x | 1.03x | 1.03x |
| runtime | 0.6% | 0.1% to 2.1% | 1.00x | 1.01x | 1.01x |
| build | 0% | 0% to 0.4% | 1.00x | 1.00x | 1.00x |
| permission | 0% | 0% to 0% | 1.00x | 1.00x | 1.00x |

- The model, with the way to it, is 85.2% of the whole. If everything else took no time, the whole would be 1.17x as fast.
- It is arithmetic and no measurement (Amdahl). When a part gets shorter, something that ran next to it can take its place on the critical path, so what comes out is less than this and never more.

