// As it is in the beginning.
//! How much there is, and the file where it is kept.

use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use stock_protocol::{Refusal, Why, is_name};

const HEADER: &str = "stock 1";

pub struct Stock {
    file: PathBuf,
    items: BTreeMap<String, u32>,
}

impl Stock {
    pub fn open(file: &Path) -> Result<Self, String> {
        let items = match fs::read_to_string(file) {
            Ok(text) => parse(&text)?,
            Err(why) if why.kind() == io::ErrorKind::NotFound => BTreeMap::new(),
            Err(why) => return Err(why.to_string()),
        };
        Ok(Self { file: file.to_owned(), items })
    }

    pub fn put(&mut self, sku: &str, quantity: u32) -> Result<u32, Refusal> {
        let now = self.items.get(sku).copied().unwrap_or(0);
        let more = now.checked_add(quantity).ok_or_else(|| Refusal::new(Why::Bad, "that would be too much"))?;
        self.set(sku, more)
    }

    pub fn take(&mut self, sku: &str, quantity: u32) -> Result<u32, Refusal> {
        let now = self.get(sku)?;
        let left = now
            .checked_sub(quantity)
            .ok_or_else(|| Refusal::new(Why::Short, format!("there is only {now} of {sku}")))?;
        self.set(sku, left)
    }

    pub fn get(&self, sku: &str) -> Result<u32, Refusal> {
        self.items.get(sku).copied().ok_or_else(|| Refusal::new(Why::Missing, format!("there is no {sku}")))
    }

    pub fn list(&self) -> Vec<(String, u32)> {
        self.items.iter().map(|(sku, quantity)| (sku.clone(), *quantity)).collect()
    }

    /// If it cannot be written down, it has not happened.
    fn set(&mut self, sku: &str, quantity: u32) -> Result<u32, Refusal> {
        let before = self.items.insert(sku.to_owned(), quantity);
        if let Err(why) = self.save() {
            match before {
                Some(before) => self.items.insert(sku.to_owned(), before),
                None => self.items.remove(sku),
            };
            return Err(Refusal::new(Why::Bad, format!("it cannot be written down: {why}")));
        }
        Ok(quantity)
    }

    fn save(&self) -> io::Result<()> {
        let mut text = format!("{HEADER}\n");
        for (sku, quantity) in &self.items {
            // Writing to a String does not fail.
            let _ = writeln!(text, "{sku} {quantity}");
        }
        let new = self.file.with_extension("new");
        fs::write(&new, text)?;
        fs::rename(&new, &self.file)
    }
}

fn parse(text: &str) -> Result<BTreeMap<String, u32>, String> {
    let mut lines = text.lines();
    match lines.next() {
        Some(HEADER) => {}
        other => return Err(format!("it begins with `{}` and not with `{HEADER}`", other.unwrap_or_default())),
    }
    let mut items = BTreeMap::new();
    for line in lines {
        let item = line.split_once(' ').filter(|(sku, _)| is_name(sku));
        let item = item.and_then(|(sku, quantity)| Some((sku.to_owned(), quantity.parse().ok()?)));
        let (sku, quantity) = item.ok_or_else(|| format!("`{line}` is not a name and a quantity"))?;
        items.insert(sku, quantity);
    }
    Ok(items)
}
