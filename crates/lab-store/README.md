# lab-store

What the lab keeps: a database to ask questions, raw results put away encrypted, and what is deleted when. It is a library; `cc-report` and `cc-lab` are the programs that use it.

## The files are the truth

Each run has a folder, `data/runs/<run>/`:

| File | What it has |
|---|---|
| `run.json` | The record of the run. It is written at the end, so a folder without one is of a run that goes on |
| `events.jsonl` | Its events |
| `measures.jsonl` | What its probes printed, a `Measure` on each line, if there were any |
| anything else | Raw results: what each program printed. If Claude Code took part, most of it goes when the run ends: see below |

`data/lab.db` has the same in tables (SQLite, with several readers and a writer at once). `Store::rebuild` makes it again from the files, also when it is damaged.

```rust
let mut store = Store::open(&lab)?;
let all = store.import_all()?;             // reads only what has changed
for (path, why) in &all.problems { eprintln!("{}: {why}", path.display()); }

let which = Which::of(Dataset::Real).experiment("EXP-0001").valid();
store.runs(&which)?;                       // the records, from the oldest to the newest
store.by_arm_and_task(&which)?;            // the same, in groups
store.history("tvc_ms", &which)?;          // a metric over time, with version and environment
store.metrics(&which)?;                    // every number
store.measures(&which, Some("net.tls"))?;  // what a probe printed
store.events(&run)?;                       // what happened in a run
store.as_it_ran(&run)?;                    // the experiment as it was then, whatever its file says now
```

- A question always says which dataset it is about. Real, simulated and demo numbers are together only if somebody names each one.
- A number is known, estimated with its method, or unknown with its reason, also in the database. The fields of the record, such as `tvc_ms`, can be asked for by name like the others. A run that was not accepted has no `tvc_ms`, and says why.
- If a file is not the one that the record says, or has lines that nobody understands, the run gets in and `store.state(&run)` says it.

## Tables for other programs

`export::write(format, &rows, &mut out)` takes runs, points of a history, metrics, measures, events and experiments. CSV has the columns that fit in a table, with an empty cell for what is not known. Words that a spreadsheet would take for a formula, such as an arm called `=1+1`, have an apostrophe in front. JSON lines have everything as it is. `cc-report table` is the command for it.

## Put away

`store.put_away(&run)` encrypts everything of a run apart from its record, in the format of [age](https://age-encryption.org/v1), for everybody in `encrypt_to` of `lab.toml`. Each file is opened again and compared before the original goes. Then the events of that run are not in the database either.

```toml
encrypt_to = ["age1…"]   # what `age-keygen` calls the public key; `age1pq1…` works too, and the two kinds do not mix
```

```sh
age -d -i key.txt data/runs/r-1/events.jsonl.age
```

Each file is also encrypted for a key that lives only until we have compared it, because we do not have yours. That is why there is one recipient more than you wrote.

## What was said to Claude Code

`conversation::stays(file)` says which files of a run with Claude Code stay when it has ended. The others go with `conversation::send_away`: deleted, or encrypted if there is somebody in `encrypt_to`. One that cannot be encrypted is deleted too. `gone` in the record has the size of each one, and `files` its SHA-256, so nobody takes a file that went for a damaged run.

`conversation::sweep(&lab)` does the same for runs that somebody killed, and takes away the folders outside of the lab that they left. It is for whoever holds the lab (`lab.alone()`). `cc-bench run` and `cc-report prune --yes` do it.

## What is deleted

```toml
keep = { raw_days = 30, runs_days = 365, conversation = false }
```

`store.overdue(now)` says what has been there for longer, and `store.delete(&plan)` deletes it if it is still as it was. Of what it says, nothing goes by itself. Raw results go after `raw_days` and the record, with all that is left, after `runs_days`. What was put away encrypted stays as long as the record.

`rest::rest(&lab, What::Delete, yes, now)` does the same for what is in `data/` apart from the runs, and `What::Encrypt(days)` puts it away. [One list](../lab-core/src/kept.rs) has all that our programs write there and until when it stays, and a test fails if a program writes something that is not in it. `cc-report prune` and `cc-report archive` do both things.

| In `data/` | Until when |
|---|---|
| `logs`, `services`, `profiles`, `resources.log` | `raw_days` after somebody last wrote to the file, or to anything in the folder of a profile |
| `telemetry.jsonl`, `hooks.jsonl`, `resources.jsonl` | Each line for `raw_days`. The newer ones stay |
| One of these that was put away (`….age`) | `runs_days` after that |
| `cache`, `index` | `cc-cache gc` and `cc-index gc` make room, when somebody runs them. `prune` says how large they are |
| `git` | Until somebody deletes the folder: the next run gets the repositories again |
| `reviews` | They stay, because experiments are decided with them |

- What somebody still writes to stays, and `prune` says so: a server of `cc-resources`, a service, `cc-profiler serve`. The writers hold a lock on the file, and the system lets go of it when they end. So the file of a server that never ends has no end either: stop it, and then prune.
- A log cannot say how old its lines are. So `resources.log` and the logs of services begin again when somebody opens one that is more than a day old and nobody writes to it, and one old file of each stays, as `….old.log`.
- What is in `data/` and not in the list is of somebody else. It stays, and `prune` says that it is there.

**In plain text until their end**, also with `encrypt_to`: `cache` (with what commands printed), `index`, `git`, `reviews` and the records of the runs in `data/`, and all of `private/`, that has no end but the one that you give it. `cc-lab doctor` says which of these there are. The others are in plain text until somebody runs `cc-report archive --yes`, and only what Claude Code was told goes by itself.

## What it cannot do

- Deleting a file does not wipe the disk: copies in snapshots and backups are beyond it.
- A copy that somebody exported is theirs to delete.
- It never follows a link inside of the lab. If `data/` is a link to another disk, it says so and stops: move the whole lab there.
