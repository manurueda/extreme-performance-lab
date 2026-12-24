// As it was in 1.6.2, to compare with.
use crate::stages::{Derive, Distinct, Filter, Group, Limit, Rename, Select, SortBy};
use crate::{Aggregate, Condition, Error, Formula, Order, Stage, Table};

/// Stages, one after another. It can be used as many times as one likes, also from several threads at once.
#[derive(Default)]
pub struct Pipeline {
    stages: Vec<Box<dyn Stage>>,
}

impl Pipeline {
    /// One that does nothing yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Keeps the rows where this holds.
    pub fn filter(self, condition: Condition) -> Self {
        self.stage(Filter(condition))
    }

    /// Only these columns, in this order.
    pub fn select(self, columns: &[&str]) -> Self {
        self.stage(Select(owned(columns)))
    }

    /// Another name for a column.
    pub fn rename(self, from: &str, to: &str) -> Self {
        self.stage(Rename { from: from.to_owned(), to: to.to_owned() })
    }

    /// A new column at the end.
    pub fn derive(self, name: &str, formula: Formula) -> Self {
        self.stage(Derive { name: name.to_owned(), formula })
    }

    /// The first row of each combination of these columns.
    pub fn distinct(self, columns: &[&str]) -> Self {
        self.stage(Distinct(owned(columns)))
    }

    /// Sorts the rows. Equal ones stay as they were.
    pub fn sort_by(self, column: &str, order: Order) -> Self {
        self.stage(SortBy { column: column.to_owned(), order })
    }

    /// A row for each combination of these columns, with what is asked of its rows.
    pub fn group(self, by: &[&str], aggregates: &[Aggregate]) -> Self {
        self.stage(Group { by: owned(by), aggregates: aggregates.to_vec() })
    }

    /// The first rows.
    pub fn limit(self, rows: usize) -> Self {
        self.stage(Limit(rows))
    }

    /// A stage of yours.
    pub fn stage(mut self, stage: impl Stage + 'static) -> Self {
        self.stages.push(Box::new(stage));
        self
    }

    /// What it does, stage by stage.
    pub fn explain(&self) -> Vec<String> {
        self.stages.iter().map(|stage| stage.name()).collect()
    }

    /// Takes a table through all the stages.
    pub fn run(&self, table: &Table) -> Result<Table, Error> {
        let mut table = table.clone();
        for stage in &self.stages {
            table = stage.apply(table)?;
        }
        Ok(table)
    }
}

fn owned(names: &[&str]) -> Vec<String> {
    names.iter().map(|&name| name.to_owned()).collect()
}
