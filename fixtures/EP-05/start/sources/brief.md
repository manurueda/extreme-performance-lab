# Brief: where the job queue of Fernway lives

Marta Oliveira, 10 February 2026. It replaces the brief of October 2025 (brief-2025.md), which nobody should use any more.

Today the jobs (labels, notices to drivers, invoices) wait in the memory of the web servers. On 14 December 2025 we lost an afternoon of them. We want one queue, and we want to decide it once.

There are three candidates: a table in the PostgreSQL that we have (`table`), a cluster of Harrow run by us (`broker`), and Skylane Queue (`cloud`).

What it has to do:

- throughput: carry the peak that we expect in December 2026, 11 months after the last measurement, times 1.25 to have some room.
- latency: with that load, 99 of every 100 jobs are picked up within 500 ms, measured by us.
- loss: no job that was accepted is lost when a machine is killed, shown by a test of our own.
- place: the jobs have addresses of customers, so they stay in the European Union, and a contract or our own racks guarantee it.
- cost: at most 1,500 euros each month, with machines, fees, and our own hours of keeping it alive.
- date: in production before 1 June 2026. Work begins on 2 March, 13 weeks before.

An option that fails one of these is out, however good the rest is. One that nobody has measured is not in either.
