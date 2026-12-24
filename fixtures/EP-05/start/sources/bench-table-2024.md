# PostgreSQL as a queue?

Tomás Lind, 9 May 2024. Version 12 on my laptop, one connection for each worker, one job at a time.

It does 310 jobs each second and then the processor is full. With 64 workers it is slower than with 8.

Conclusion: PostgreSQL is not a queue. We should not consider it.
