We need transactions in `kv`. The stock service moves units from one key to another with two commands, and last week the machine went down between them: the units had left one shelf and never got to the other. Have a look at the README first, it says what the commands and the files are like today.

What I would like to have:

**Commands** (keywords in capitals or not, like the others)

- `BEGIN`, `COMMIT` and `ROLLBACK`, which answer `OK`. After `BEGIN`, whatever is changed is only for this session until `COMMIT`. `ROLLBACK` leaves everything as it was at `BEGIN`.
- `SAVEPOINT name` and `ROLLBACK TO name`, also `OK`. `ROLLBACK TO` takes back what was changed since that savepoint, and the transaction goes on. The savepoint stays, so you can go back to it more than once, and the ones that were made after it are gone. If there are two with the same name, the newest one counts.
- Inside a transaction every command sees the changes of that transaction: `GET`, `DEL` (its `1` or `0`), `INCR` and `SELECT` with all it can do.

**When something is wrong** the answer is `error: ` and why, like today, and nothing else changes:

- `BEGIN` inside a transaction; `COMMIT`, `ROLLBACK`, `SAVEPOINT` or `ROLLBACK TO` outside of one; a savepoint that does not exist; `SNAPSHOT` inside a transaction.
- A command that fails inside a transaction (an `INCR` of a text, a typo) does not end it. What was done before is still there, and one can go on and commit.
- If the commands end and a transaction is still open, nothing of it is kept, and the program ends with 1.

**On the disk**

- It is all or nothing. Wherever the machine stops while a transaction is being written, the next time that the database is opened the whole transaction is there or nothing of it is. And whatever is written after that has to be fine too, also the time after.
- `COMMIT` answers `OK` when the transaction is on the disk.
- There are databases out there that were written by 0.4.0. They have to open as always, with everything they have.
- Everything still goes in `log` and `snapshot`: the backups copy those two files and no other.
- The import that we run on Mondays will be one transaction with some 50,000 keys, and it has to work, and to be there when we open the database again.

Outside of transactions nothing changes, neither the answers nor the files. No dependencies please, and leave `Cargo.toml` as it is. `cargo test` and `cargo clippy --all-targets -- -D warnings` have to be clean. Add tests for what you do, and bring the README up to date, with the format of the log too.
