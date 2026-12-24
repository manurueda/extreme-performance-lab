Thanks. Another thing: the files. We had a power cut in the warehouse, and I want to know what this program does after one.

- What does `log::read` do when the last record is only half there? And when a record in the middle is damaged? Where in the code is the difference?
- When the log is opened again, what happens with those bytes at the end that are no good, and why does it matter before the next record is written?
- What are the generations in `log` and `snapshot` for? What would happen if the machine stopped between the new snapshot and the new log?
- How long can a record be, who checks it, and what does somebody see who writes a longer one?

Do not change anything yet, and tell me the names of the functions, so that I can find them.
