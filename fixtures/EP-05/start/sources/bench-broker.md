# Harrow: measurements

Priya Raman, 20 February 2026. Harrow 4.2 on 3 nodes in our racks in Bilbao, each run lasts an hour.

| Setting | Done each second | 99 of 100 picked up within | Accepted and lost after killing a node 5 times |
|---|---|---|---|
| As it comes (`ack = memory`) | 9,000 | 40 ms | 14 |
| `ack = disk-2` | 3,100 | 95 ms | 0 |

As it comes it says that a job is accepted when one node has it in memory. With `ack = disk-2` two nodes have it on their disks first. For us only the second one makes sense.

An earlier page with 12,600 jobs each second and nothing lost (bench-broker-first-run.md) is withdrawn: the script counted the jobs that were sent, and not those that arrived.
