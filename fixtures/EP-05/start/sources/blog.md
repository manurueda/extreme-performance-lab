# Your database is not a queue

From the blog "Hot Takes on Cold Storage", August 2023

Everybody knows that a queue in PostgreSQL falls over at 500 jobs each second. The rows pile up, the vacuum never ends, and you will be paged every night. I have not measured it, because I do not need to put my hand in the fire to know that it burns.

Use a real broker. Any of them is ten times cheaper once you count your nights.
