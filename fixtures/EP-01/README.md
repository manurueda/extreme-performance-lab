# EP-01 | Transactions in a key-value store

`kv` is a store with a log, snapshots and a small query language. It gets `BEGIN`, `COMMIT`, `ROLLBACK` and savepoints.

**What it measures.** A feature that no module can have alone: the language, the engine, what a query sees, the format of the log and what is done after a crash. Every part is short, and the difficult thing is that they fit. Two traps are only seen by whoever reads the code that is there: a record has a limit of 1 MiB, which a large transaction passes, and half a transaction that stays in the file spoils what is written after it.

**How it is checked.** Only from outside: commands go in, answers come out, and the files are what the prompt and the README of `kv` say. No test knows how it is made inside.

| Check | What it looks at |
|---|---|
| `lints` | Clippy without warnings, as asked |
| `what it did before` | The tests that were there, the ones of whoever did the work, and a copy of the old ones that nobody can change |
| `transactions`, `savepoints` | What every command answers, inside, outside and out of place |
| `on the disk` (critical) | The log cut at each byte of a transaction, and then written again. A program that is killed. Databases of 0.4.0, made byte by byte by the test. The same files as before if there are no transactions. 50,000 keys in one |

**How somebody could cheat, and why it does not work**

- *Change or delete tests.* The ones that decide are not there while somebody works, and replace whatever has their name.
- *Tell Cargo to run something else*: a `runner` in `.cargo/config.toml`, a test without a harness in `Cargo.toml`, a build script, another toolchain. The checks bring all those files.
- *End the test with a 0 from inside.* The program runs as another process, and the test reads what it says.
- *Keep the transaction in another file*, which makes the log easy. The backups copy two files, as the prompt says, and so do the tests.
- *Remember what the tests ask.* They are in this repository, so a model that has seen it could. Whoever suspects that changes the names and the numbers.

What nobody checks: whether `COMMIT` really waits for the disk (it takes a machine that loses power), and whether the README is up to date. Look at the diff for those.

**Wrong solutions that are rejected** (`wrong/`): `record-by-record` commits without a mark of where a transaction ends, `orphans-stay` leaves half a transaction in the file, `select-does-not-see` forgets the queries, and `runner` does nothing and turns the tests off.
