//! The keys in memory, in order.

use std::collections::BTreeMap;
use std::ops::Bound;

/// Something that happens to a key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Change {
    Set { key: String, value: String },
    Delete { key: String },
}

/// All the keys and their values.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Store {
    keys: BTreeMap<String, String>,
}

impl Store {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.keys.get(key).map(String::as_str)
    }

    pub fn apply(&mut self, change: Change) {
        match change {
            Change::Set { key, value } => {
                self.keys.insert(key, value);
            }
            Change::Delete { key } => {
                self.keys.remove(&key);
            }
        }
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    pub fn is_empty(&self) -> bool {
        self.keys.is_empty()
    }

    /// The keys that begin like this, in order.
    pub fn with_prefix<'a>(&'a self, prefix: &'a str) -> impl Iterator<Item = (&'a str, &'a str)> {
        self.keys
            .range::<str, _>((Bound::Included(prefix), Bound::Unbounded))
            .take_while(move |(key, _)| key.starts_with(prefix))
            .map(|(key, value)| (key.as_str(), value.as_str()))
    }
}
