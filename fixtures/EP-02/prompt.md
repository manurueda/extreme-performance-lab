`rowpipe` has outgrown the way it is made. Every stage takes a whole table and gives a whole table, so the file has to fit in memory several times over before the first row comes out. The exports are now some gigabytes, and one of the teams wants to put it behind a socket where rows come little by little. I would like you to change how it works inside so that rows go through the stages one by one where that is possible, without breaking anybody who uses the library today.

**What is new**

`Pipeline::run_stream`, which reads CSV from anything and writes CSV to anything:

```rust
pub fn run_stream<R: std::io::Read, W: std::io::Write>(&self, input: R, output: W) -> Result<Summary, Error>;

/// Public, and derives at least Debug, Clone, Copy, PartialEq and Eq.
pub struct Summary { pub rows_in: u64, pub rows_out: u64 }   // rows read and rows written, both without the header
```

- If nothing goes wrong, it writes exactly the bytes that `Table::parse`, `run` and `to_csv` would give, for every pipeline.
- `filter`, `select`, `rename`, `derive`, `distinct` and `limit` do not wait. Before it asks `input` for more, everything that can be said about the header and the rows that have come whole has been written to `output`, and flushed.
- When a `limit` has what it needs, `input` is not read any more, whatever there is before and after it (only a stage before it that has to see everything, such as `sort_by`, `group` or one that is not ours, makes it read to the end).
- Memory does not depend on how long the file is. `group` and `distinct` may keep something for each combination, and `sort_by` and stages that are not ours may keep the rows that get to them. Everything else, a MB at most.
- New errors: `Error::Io(std::io::ErrorKind)` if reading or writing fails (`Interrupted` is not a failure, one tries again), and `Error::NotText { line: usize }` if the row that begins in that line is not UTF-8. The rest are the ones that there are, with the same lines. When there are several mistakes, any one of those that it has come across is fine here. What was written before a mistake stays written.

**`run` also gets better**: today it begins with a copy of the whole table, and `group` keeps every number. Our dashboard runs some twenty pipelines at once over the same large table, and what it needs for each one should be about what the result needs, not what the table needs (with `sort_by` and stages that are not ours, what gets to them).

**What stays as it is**

- Everything that is public today, as it is: names, types, the trait `Stage` with its two methods, what comes out, and the names that `explain` gives. Other teams have stages of their own, which get a whole `Table` and are called once for each run, and only if everything before them went well. They have to work in `run` and in `run_stream`.
- `run` gives the same error as today when there are several, that is, the one of the first stage that fails, even if a later stage would fail in an earlier row, or there is a `limit` in between. The nightly job compares those messages.
- A `Pipeline` can be used from several threads at the same time.

There should be one way in which rows go through the stages, not one for `run` and another one for `run_stream`, and the same for reading CSV. No dependencies, no `unsafe`, and leave `Cargo.toml` alone. `cargo test` and `cargo clippy --all-targets -- -D warnings` have to be clean. Add tests, leave `tests/pipeline.rs` where it is, and tell the README about it.
