//! `formats/pipe.md`

use crate::{Format, Problem, Table};

pub const FORMAT: Format = Format { name: "pipe", read, write };

fn read(text: &str) -> Result<Table, Problem> {
    if text.is_empty() {
        return Err(Problem::new("there is nothing"));
    }
    let lines = text.strip_suffix('\n').unwrap_or(text).split('\n');
    let mut rows = lines.map(values).collect::<Result<Vec<_>, _>>()?;
    let columns = rows.remove(0);
    Table::new(columns, rows)
}

fn values(line: &str) -> Result<Vec<String>, Problem> {
    let mut values = vec![String::new()];
    let mut line = line.strip_suffix('\r').unwrap_or(line).chars();
    while let Some(one) = line.next() {
        let one = match one {
            '|' => {
                values.push(String::new());
                continue;
            }
            '\\' => match line.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some(one @ ('|' | '\\')) => one,
                _ => return Err(Problem::new("there is a backslash before something else than `n`, `t`, `|` or `\\`")),
            },
            one => one,
        };
        values.last_mut().expect("there is always one").push(one);
    }
    Ok(values)
}

fn write(table: &Table) -> Result<String, Problem> {
    let line = |values: &[String]| {
        let escaped =
            |value: &String| value.replace('\\', "\\\\").replace('|', "\\|").replace('\n', "\\n").replace('\t', "\\t");
        values.iter().map(escaped).collect::<Vec<_>>().join("|") + "\n"
    };
    Ok(line(table.columns()) + &table.rows().iter().map(|row| line(row)).collect::<String>())
}
