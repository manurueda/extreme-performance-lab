# The queue as a table: measurements

Priya Raman, 18 February 2026. PostgreSQL 18 on the same machines as production, one primary and one replica that confirms each write. It replaces bench-table-2024.md, which was made on a laptop with version 12.

Workers take 20 jobs at a time with `FOR UPDATE SKIP LOCKED`. Each run lasts an hour.

| Jobs offered each second | Done each second | 99 of 100 picked up within |
|---|---|---|
| 500 | 500 | 35 ms |
| 1,000 | 1,000 | 60 ms |
| 2,000 | 2,000 | 170 ms |
| 2,100 | 2,100 | 180 ms |
| 2,600 | 2,240 | 4,100 ms |

So it holds 2,100 jobs each second for an hour. Above that the queue grows.

We killed the primary 5 times at 2,000 jobs each second. Of the jobs that had been accepted, 0 were lost. Workers waited 11 seconds on average until the replica took over.

The table was cleaned by partitions, one for each hour. Without partitions it became slower after 40 minutes, so they are not optional.

Everything runs in our racks in Bilbao.
