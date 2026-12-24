// As it was in 1.6.2, to compare with.
//! What can be done to a table, one type for each thing.

use crate::table::{Table, find, number};
use crate::{Condition, Error, Formula};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};

/// A step of a pipeline. A table goes in and another one comes out.
pub trait Stage: Send + Sync {
    /// What it does, for `Pipeline::explain`.
    fn name(&self) -> String;

    /// Does it.
    fn apply(&self, table: Table) -> Result<Table, Error>;
}

/// In which order to sort.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Order {
    /// From the smallest.
    Ascending,
    /// From the largest.
    Descending,
}

/// What to say of all the rows of a group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Aggregate {
    /// How many there are, as `count`.
    Count,
    /// The sum of a column, as `sum_` and its name.
    Sum(String),
    /// The smallest number of a column, as `min_` and its name.
    Min(String),
    /// The largest number of a column, as `max_` and its name.
    Max(String),
}

impl Aggregate {
    fn name(&self) -> String {
        match self {
            Self::Count => "count".to_owned(),
            Self::Sum(column) => format!("sum_{column}"),
            Self::Min(column) => format!("min_{column}"),
            Self::Max(column) => format!("max_{column}"),
        }
    }

    fn column(&self) -> Option<&str> {
        match self {
            Self::Count => None,
            Self::Sum(column) | Self::Min(column) | Self::Max(column) => Some(column),
        }
    }

    fn of(&self, numbers: &[f64]) -> f64 {
        match self {
            Self::Count => numbers.len() as f64,
            Self::Sum(_) => numbers.iter().fold(0.0, |sum, number| sum + number),
            Self::Min(_) => numbers.iter().copied().fold(f64::INFINITY, f64::min),
            Self::Max(_) => numbers.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        }
    }
}

pub struct Filter(pub Condition);
pub struct Select(pub Vec<String>);
pub struct Rename {
    pub from: String,
    pub to: String,
}
pub struct Derive {
    pub name: String,
    pub formula: Formula,
}
pub struct Distinct(pub Vec<String>);
pub struct SortBy {
    pub column: String,
    pub order: Order,
}
pub struct Group {
    pub by: Vec<String>,
    pub aggregates: Vec<Aggregate>,
}
pub struct Limit(pub usize);

/// Several columns, by their names.
fn columns(header: &[String], names: &[String]) -> Result<Vec<usize>, Error> {
    names.iter().map(|name| find(header, name)).collect()
}

fn pick(row: &[String], columns: &[usize]) -> Vec<String> {
    columns.iter().map(|column| row[*column].clone()).collect()
}

impl Stage for Filter {
    fn name(&self) -> String {
        "filter".to_owned()
    }

    fn apply(&self, table: Table) -> Result<Table, Error> {
        self.0.check(&table.header)?;
        let mut rows = Vec::new();
        for row in table.rows {
            if self.0.holds(&table.header, &row)? {
                rows.push(row);
            }
        }
        Ok(Table { header: table.header, rows })
    }
}

impl Stage for Select {
    fn name(&self) -> String {
        format!("select {}", self.0.join(", "))
    }

    fn apply(&self, table: Table) -> Result<Table, Error> {
        let columns = columns(&table.header, &self.0)?;
        Table::new(pick(&table.header, &columns), table.rows.iter().map(|row| pick(row, &columns)).collect())
    }
}

impl Stage for Rename {
    fn name(&self) -> String {
        format!("rename {} to {}", self.from, self.to)
    }

    fn apply(&self, mut table: Table) -> Result<Table, Error> {
        let column = table.column(&self.from)?;
        if table.header.contains(&self.to) {
            return Err(Error::DuplicateColumn(self.to.clone()));
        }
        table.header[column] = self.to.clone();
        Ok(table)
    }
}

impl Stage for Derive {
    fn name(&self) -> String {
        format!("derive {}", self.name)
    }

    fn apply(&self, mut table: Table) -> Result<Table, Error> {
        if table.header.contains(&self.name) {
            return Err(Error::DuplicateColumn(self.name.clone()));
        }
        let columns = self.formula.columns(&table.header)?;
        for row in &mut table.rows {
            let value = self.formula.value(&table.header, row, columns)?;
            row.push(value);
        }
        table.header.push(self.name.clone());
        Ok(table)
    }
}

impl Stage for Distinct {
    fn name(&self) -> String {
        format!("distinct {}", self.0.join(", "))
    }

    fn apply(&self, mut table: Table) -> Result<Table, Error> {
        let columns = columns(&table.header, &self.0)?;
        let mut seen = HashSet::new();
        table.rows.retain(|row| seen.insert(pick(row, &columns)));
        Ok(table)
    }
}

impl Stage for SortBy {
    fn name(&self) -> String {
        match self.order {
            Order::Ascending => format!("sort by {}", self.column),
            Order::Descending => format!("sort by {} from the largest", self.column),
        }
    }

    fn apply(&self, mut table: Table) -> Result<Table, Error> {
        let column = table.column(&self.column)?;
        table.rows.sort_by(|a, b| {
            let ordering = compare(&a[column], &b[column]);
            if self.order == Order::Descending { ordering.reverse() } else { ordering }
        });
        Ok(table)
    }
}

/// Numbers before texts.
fn compare(a: &str, b: &str) -> Ordering {
    let number = |text: &str| text.trim().parse::<f64>().ok().filter(|number| number.is_finite());
    match (number(a), number(b)) {
        (Some(a), Some(b)) => a.total_cmp(&b),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => a.cmp(b),
    }
}

impl Stage for Group {
    fn name(&self) -> String {
        format!("group by {}", self.by.join(", "))
    }

    fn apply(&self, table: Table) -> Result<Table, Error> {
        let by = columns(&table.header, &self.by)?;
        let mut calculated = Vec::new();
        for aggregate in &self.aggregates {
            calculated.push(aggregate.column().map(|column| find(&table.header, column)).transpose()?);
        }
        let mut order: Vec<Vec<String>> = Vec::new();
        let mut groups: HashMap<Vec<String>, Vec<Vec<f64>>> = HashMap::new();
        for row in &table.rows {
            let key = pick(row, &by);
            let numbers = groups.entry(key.clone()).or_insert_with(|| {
                order.push(key);
                vec![Vec::new(); self.aggregates.len()]
            });
            for (numbers, column) in numbers.iter_mut().zip(&calculated) {
                numbers.push(column.map_or(Ok(0.0), |column| number(&table.header, row, column))?);
            }
        }
        let mut header = pick(&table.header, &by);
        header.extend(self.aggregates.iter().map(Aggregate::name));
        let rows = order.into_iter().map(|mut key| {
            let numbers = &groups[&key];
            key.extend(
                self.aggregates.iter().zip(numbers).map(|(aggregate, numbers)| aggregate.of(numbers).to_string()),
            );
            key
        });
        Table::new(header, rows.collect())
    }
}

impl Stage for Limit {
    fn name(&self) -> String {
        format!("limit {}", self.0)
    }

    fn apply(&self, mut table: Table) -> Result<Table, Error> {
        table.rows.truncate(self.0);
        Ok(table)
    }
}
