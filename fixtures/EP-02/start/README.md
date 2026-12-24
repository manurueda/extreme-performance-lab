# rowpipe

Takes a table in CSV through some stages and gives another one.

```rust
use rowpipe::{Aggregate, Order, Pipeline, Table, greater, product};

let sales = Table::parse("shop,units,price\nnorth,3,2.5\nsouth,0,9\nnorth,1,4\n")?;
let totals = Pipeline::new()
    .filter(greater("units", 0.0))
    .derive("total", product("units", "price"))
    .group(&["shop"], &[Aggregate::Sum("total".into())])
    .sort_by("sum_total", Order::Descending)
    .run(&sales)?;
assert_eq!(totals.to_csv(), "shop,sum_total\nnorth,11.5\n");
# Ok::<(), rowpipe::Error>(())
```

| Stage | What it does |
|---|---|
| `filter(condition)` | Keeps the rows where it holds |
| `select(&columns)` | Only these columns, in this order |
| `rename(from, to)` | Another name for a column |
| `derive(name, formula)` | A new column at the end |
| `distinct(&columns)` | The first row of each combination |
| `sort_by(column, order)` | Numbers before texts. Equal ones stay as they were |
| `group(&columns, &aggregates)` | A row for each combination, in the order in which they come |
| `limit(n)` | The first `n` rows |
| `stage(yours)` | Anything that has the trait `Stage`: a table goes in and another one comes out |

A stage begins when the one before has done all its rows. If something is wrong in two stages, the error is that of the first stage, whichever row it is in.

## CSV

A line for each row, with `\n` or `\r\n` at the end, and the first one has the names of the columns. A field in double quotes can have commas, line breaks, and quotes written twice. A line with nothing in it is skipped. All rows have as many fields as the header. `to_csv` writes `\n`, and quotes only what needs them.

Numbers are decimal, with a point. Only the stages that calculate want them.

## Where things are

`src/csv.rs` reads and writes the text, `src/table.rs` is the table, `src/condition.rs` and `src/formula.rs` are what looks at one row, `src/stages.rs` has a type for each stage, and `src/pipeline.rs` puts them one after another.
