// As it is in the beginning.
//! The folder of a shop, and what the press does in it.

use crate::fate::{Fate, fate, mark};
use crate::ledger::Ledger;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Why it was not done.
pub enum Stop {
    Never(String),
    NoPaper,
    Halfway,
    NotClean,
    Again,
}

impl From<io::Error> for Stop {
    fn from(why: io::Error) -> Self {
        Self::Never(why.to_string())
    }
}

pub struct Shop {
    folder: PathBuf,
    /// What the press keeps for itself.
    own: PathBuf,
    ledger: Ledger,
    /// Until this is closed, nobody else works.
    _turn: File,
}

impl Shop {
    /// Waits until nobody else works.
    pub fn open(folder: &Path) -> Result<Self, Stop> {
        if !folder.join("orders").is_dir() {
            return Err(Stop::Never(format!("{} is not a shop: it has no orders", folder.display())));
        }
        let own = folder.join(".press");
        fs::create_dir_all(own.join("printed"))?;
        fs::create_dir_all(own.join("tries"))?;
        let turn = File::create(own.join("turn"))?;
        turn.lock()?;
        let ledger = Ledger::open(folder.join("ledger.log"))?;
        Ok(Self { folder: folder.to_owned(), own, ledger, _turn: turn })
    }

    pub fn set(&mut self, order: &str) -> Result<(), Stop> {
        let file = self.folder.join("orders").join(format!("{order}.txt"));
        let text = fs::read_to_string(&file).map_err(|_| Stop::Never(format!("there is no order {order}")))?;
        let plate = whole(&format!("plate {order}\n{}", text.trim_end()));
        let fate = self.begin("set", order)?;
        self.write("plates", &format!("{order}.plate"), &plate, fate)?;
        end(fate)
    }

    pub fn print(&mut self, order: &str) -> Result<(), Stop> {
        let plate = self.read("plates", &format!("{order}.plate"))?;
        if self.ledger.tray() == 0 {
            self.is_clean()?;
            return Err(Stop::NoPaper);
        }
        let fate = self.begin("print", order)?;
        let sheet = whole(&format!("sheet {order}\n{}", plate.trim_end()));
        if fate != Fate::StopsBefore {
            fs::write(self.own.join("printed").join(order), &sheet)?;
            self.ledger.add("print", order, &sheet)?;
        }
        self.write("sheets", &format!("{order}.sheet"), &sheet, fate)?;
        end(fate)
    }

    pub fn scan(&mut self, order: &str) -> Result<(), Stop> {
        let sheet = fs::read_to_string(self.own.join("printed").join(order))
            .map_err(|_| Stop::Never(format!("{order} was not printed")))?;
        let fate = self.begin("scan", order)?;
        self.write("sheets", &format!("{order}.sheet"), &sheet, fate)?;
        end(fate)
    }

    pub fn post(&mut self, order: &str) -> Result<(), Stop> {
        let sheet = self.read("sheets", &format!("{order}.sheet"))?;
        let fate = self.begin("post", order)?;
        if fate != Fate::StopsBefore {
            self.ledger.add("post", order, &sheet)?;
        }
        end(fate)
    }

    pub fn load(&mut self) -> Result<(), Stop> {
        // Each pack has its own luck.
        let fate = self.begin("load", "-")?;
        if fate != Fate::StopsBefore {
            self.ledger.add("load", "-", "")?;
            fs::remove_file(self.own.join("tries").join("load--"))?;
        }
        end(fate)
    }

    pub fn clean(&mut self) -> Result<(), Stop> {
        pace();
        match fs::remove_file(self.stopped()) {
            Err(why) if why.kind() != io::ErrorKind::NotFound => Err(why.into()),
            _ => Ok(()),
        }
    }

    pub fn status(&self) -> Result<(), Stop> {
        println!("tray {}", self.ledger.tray());
        println!("{}", if self.stopped().exists() { "stopped" } else { "ready" });
        Ok(())
    }

    fn stopped(&self) -> PathBuf {
        self.own.join("stopped")
    }

    fn is_clean(&self) -> Result<(), Stop> {
        if self.stopped().exists() { Err(Stop::NotClean) } else { Ok(()) }
    }

    /// Finds out what will happen, and takes the time that it takes. If it will stop, it already says so: whoever kills
    /// the press in the middle finds it stopped too.
    fn begin(&mut self, command: &str, order: &str) -> Result<Fate, Stop> {
        self.is_clean()?;
        let file = self.own.join("tries").join(format!("{command}-{order}"));
        let tries = fs::read_to_string(&file).ok().and_then(|text| text.trim().parse().ok()).unwrap_or(0) + 1;
        fs::write(&file, format!("{tries}\n"))?;
        let seed = fs::read_to_string(self.folder.join("seed")).unwrap_or_default();
        let fate = match command {
            // The luck of a pack depends on which one it is.
            "load" => fate(seed.trim(), command, &self.folder_marks(), tries),
            _ => fate(seed.trim(), command, order, tries),
        };
        if matches!(fate, Fate::StopsBefore | Fate::StopsAfter) {
            fs::write(self.stopped(), format!("{command} {order}\n"))?;
        }
        pace();
        if fate == Fate::Again { Err(Stop::Again) } else { Ok(fate) }
    }

    /// How many packs there were, as a text.
    fn folder_marks(&self) -> String {
        fs::read_to_string(self.folder.join("ledger.log")).unwrap_or_default().matches(" load ").count().to_string()
    }

    fn read(&self, folder: &str, file: &str) -> Result<String, Stop> {
        fs::read_to_string(self.folder.join(folder).join(file))
            .map_err(|_| Stop::Never(format!("there is no {folder}/{file}")))
    }

    /// Half of it, if it stops.
    fn write(&self, folder: &str, file: &str, text: &str, fate: Fate) -> Result<(), Stop> {
        let folder = self.folder.join(folder);
        fs::create_dir_all(&folder)?;
        let much = if fate == Fate::Works { text } else { &text[..text.floor_char_boundary(text.len() / 2)] };
        Ok(fs::write(folder.join(file), much)?)
    }
}

/// With a last line that says that there is no more.
fn whole(text: &str) -> String {
    format!("{text}\nend {:014x}\n", mark(text))
}

fn end(fate: Fate) -> Result<(), Stop> {
    if fate == Fate::Works { Ok(()) } else { Err(Stop::Halfway) }
}

fn pace() {
    let pace = std::env::var("PRESS_PACE_MS").ok().and_then(|text| text.parse().ok()).unwrap_or(500);
    std::thread::sleep(Duration::from_millis(pace));
}
