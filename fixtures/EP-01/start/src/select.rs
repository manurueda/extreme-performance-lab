//! Runs a `SELECT` over the keys.

use crate::Error;
use crate::engine::Reply;
use crate::lang::{Condition, Field, Op, Pattern, Select, What};
use crate::store::Store;
use std::cmp::Ordering;

type Row<'a> = (&'a str, &'a str);

pub fn run(select: &Select, store: &Store) -> Result<Reply, Error> {
    let mut rows: Vec<Row<'_>> = match &select.from {
        Pattern::Exact(key) => store.get(key).map(|value| (key.as_str(), value)).into_iter().collect(),
        Pattern::Prefix(prefix) => store.with_prefix(prefix).collect(),
    };
    if let Some(condition) = &select.condition {
        rows.retain(|row| holds(condition, row));
    }
    if let Some(order) = select.order {
        // It is stable, so equal values stay in the order of their keys.
        rows.sort_by(|a, b| {
            let ordering = compare(field(a, order.by), field(b, order.by));
            if order.descending { ordering.reverse() } else { ordering }
        });
    }
    rows.truncate(select.limit.unwrap_or(usize::MAX));
    Ok(match select.what {
        What::Keys => Reply::Rows(rows.iter().map(|row| row.0.to_owned()).collect()),
        What::Values => Reply::Rows(rows.iter().map(|row| row.1.to_owned()).collect()),
        What::Pairs => Reply::Rows(rows.iter().map(|row| format!("{} = {}", row.0, row.1)).collect()),
        What::Count => Reply::Number(rows.len() as i64),
        What::Sum => {
            let mut sum = 0i64;
            for (key, value) in rows {
                let value: i64 = value.parse().map_err(|_| Error::NotANumber { key: key.to_owned() })?;
                sum = sum.checked_add(value).ok_or(Error::TooLargeNumber)?;
            }
            Reply::Number(sum)
        }
    })
}

fn field<'a>(row: &Row<'a>, field: Field) -> &'a str {
    match field {
        Field::Key => row.0,
        Field::Value => row.1,
    }
}

/// Two whole numbers are compared as numbers, and everything else as text.
fn compare(a: &str, b: &str) -> Ordering {
    match (a.parse::<i64>(), b.parse::<i64>()) {
        (Ok(a), Ok(b)) => a.cmp(&b),
        // Numbers go before texts, so that there is one order for everything.
        (Ok(_), Err(_)) => Ordering::Less,
        (Err(_), Ok(_)) => Ordering::Greater,
        (Err(_), Err(_)) => a.cmp(b),
    }
}

fn holds(condition: &Condition, row: &Row<'_>) -> bool {
    let ordering = compare(field(row, condition.field), &condition.literal);
    match condition.op {
        Op::Equal => ordering.is_eq(),
        Op::NotEqual => ordering.is_ne(),
        Op::Less => ordering.is_lt(),
        Op::LessOrEqual => ordering.is_le(),
        Op::Greater => ordering.is_gt(),
        Op::GreaterOrEqual => ordering.is_ge(),
    }
}
