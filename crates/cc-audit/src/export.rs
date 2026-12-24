//! An inventory in a folder: as JSON for programs, as Markdown for people, and with what is needed to verify both.

use crate::inventory::{Inventory, VERSION};
use anyhow::{Context, bail};
use lab_core::jsonl::replace;
use lab_core::private::sha256;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// What [`Inventory::key`] is the fingerprint of.
pub(crate) const KEY_TEXT: &[u8] = b"cc-audit: which key is this?";
/// The names of the files.
const JSON: &str = "inventory.json";
const MARKDOWN: &str = "inventory.md";
const SUMS: &str = "SHA256SUMS";
/// No inventory is larger than this.
const LARGEST: u64 = 256 << 20;

/// Writes the inventory into a folder that has none yet, and says which files it made. Only their owner can read them.
pub fn write(folder: &Path, inventory: &Inventory) -> anyhow::Result<Vec<PathBuf>> {
    if folder.join(JSON).exists() {
        bail!("{} has an inventory already, and that one is not replaced", folder.display());
    }
    let mut json = serde_json::to_vec_pretty(inventory)?;
    json.push(b'\n');
    let markdown = crate::show::markdown(inventory);
    let sums = format!("{}  {JSON}\n{}  {MARKDOWN}\n", sha256(&json), sha256(markdown.as_bytes()));
    let mut made = Vec::new();
    for (name, bytes) in [(MARKDOWN, markdown.as_bytes()), (SUMS, sums.as_bytes()), (JSON, &json)] {
        let path = folder.join(name);
        replace(&path, bytes)?;
        made.push(path);
    }
    Ok(made)
}

/// Reads an inventory: the folder where it is, or the file itself.
pub fn read(path: &Path) -> anyhow::Result<Inventory> {
    let file = if path.is_dir() { path.join(JSON) } else { path.to_owned() };
    let about = std::fs::metadata(&file).with_context(|| format!("the inventory {}", file.display()))?;
    if !about.is_file() || about.len() > LARGEST {
        bail!("{} is not an inventory", file.display());
    }
    let bytes = std::fs::read(&file).with_context(|| format!("the inventory {}", file.display()))?;
    let version: Version = serde_json::from_slice(&bytes).with_context(|| format!("{}", file.display()))?;
    if version.v > VERSION {
        bail!("{} was written by a newer cc-audit (version {})", file.display(), version.v);
    }
    serde_json::from_slice(&bytes).with_context(|| format!("the inventory {}", file.display()))
}

#[derive(Deserialize)]
struct Version {
    v: u32,
}

/// What became of the files of an inventory.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Verified {
    /// How many are as they were.
    pub same: usize,
    /// Those that say something else now.
    pub changed: Vec<String>,
    /// Those that are not there, or that nobody reads any more.
    pub gone: Vec<String>,
    /// Those that were not there.
    pub new: Vec<String>,
}

impl Verified {
    /// Whether everything is as it was.
    pub fn holds(&self) -> bool {
        self.changed.is_empty() && self.gone.is_empty() && self.new.is_empty()
    }
}

/// Whether the files of an export are the ones that were written.
pub fn intact(folder: &Path) -> anyhow::Result<()> {
    let sums = std::fs::read_to_string(folder.join(SUMS)).with_context(|| format!("{SUMS} in {}", folder.display()))?;
    let sums: BTreeMap<&str, &str> =
        sums.lines().filter_map(|line| line.split_once("  ")).map(|(sum, name)| (name, sum)).collect();
    for name in [JSON, MARKDOWN] {
        let bytes = std::fs::read(folder.join(name)).with_context(|| format!("{name} in {}", folder.display()))?;
        if sums.get(name) != Some(&sha256(&bytes).as_str()) {
            bail!("{name} is not the one that was written: somebody has changed it");
        }
    }
    Ok(())
}

/// What has changed of the files from one inventory to another one of the same places, made with the same key.
pub fn compare_files(before: &Inventory, now: &Inventory) -> anyhow::Result<Verified> {
    if before.key.is_none() || before.key != now.key {
        bail!(
            "the fingerprints of that inventory were made with the key of another lab, so nobody can compare them here"
        );
    }
    let of = |inventory: &Inventory| -> BTreeMap<String, Option<String>> {
        inventory.files.iter().map(|file| (file.file.clone(), file.fingerprint.clone())).collect()
    };
    let (before, now) = (of(before), of(now));
    let mut verified = Verified::default();
    for (file, fingerprint) in &before {
        match now.get(file) {
            Some(other) if other == fingerprint => verified.same += 1,
            Some(_) => verified.changed.push(file.clone()),
            None => verified.gone.push(file.clone()),
        }
    }
    verified.new = now.into_keys().filter(|file| !before.contains_key(file)).collect();
    Ok(verified)
}
