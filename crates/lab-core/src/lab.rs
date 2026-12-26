//! The folder where somebody has their lab.
//!
//! ```text
//! lab.toml        what is decided once
//! experiments/    what we want to know            (reviewed, in Git)
//! suites/         the benchmarks B01 to B12       (reviewed, in Git)
//! fixtures/       the tasks                       (reviewed, in Git)
//! decisions/      what was decided, and by whom   (reviewed, in Git)
//! incidents.toml  when something was wrong with the service, the network or the machine
//! prices.toml     what each model costs, for `cc-past`
//! data/           what was measured               (never in Git)
//!   runs/<run>/   run.json, events.jsonl and the raw results of one run
//!   bench.lock    held by whoever runs an experiment
//!   scratch.jsonl the folders outside of the lab that a run has made
//!   processes.jsonl the processes that a run has started
//!   lab.db        the same, to ask questions
//! private/        inventories, and the key that seals fingerprints (never in Git, only for its owner)
//! ```
//!
//! [`crate::kept::PLACES`] has all that is in the last two, and until when it stays.

use crate::private::Sealer;
use crate::{Error, RunId};
use rustix::fs::{FlockOperation, flock};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::File;
use std::path::{Path, PathBuf};

/// The variable that says where the lab is.
pub const VARIABLE: &str = "CC_LAB_HOME";

/// What is decided once for a whole lab. Every field has a default, so an empty file is a good one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// What to call this place in the reports, such as `Madrid`. Nothing: it is not said.
    pub site: Option<String>,
    /// Who gives the connection, by the interface that it comes through. Nothing: it is not said.
    pub isp: Isp,
    /// Who may approve what changes the configuration, security or the network of somebody.
    pub approvers: Vec<String>,
    /// More folders with tasks, that stay on this computer: those of private projects.
    pub private_fixtures: Vec<PathBuf>,
    /// Folders with a plugin of Claude Code each, for experiments that say `plugins = ["@*"]` or `["@NAME"]`: those that
    /// somebody uses, to know what they cost. Nobody installs them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub plugins: Vec<PathBuf>,
    /// How long things are kept.
    pub keep: Keep,
    /// Who can open what is put away encrypted: `age1…`.
    pub encrypt_to: Vec<String>,
}

/// Who gives the connection of each interface, as the owner of the lab calls them. Nobody finds this out: whoever wants
/// to know would have to ask somebody outside about an address.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Isp(BTreeMap<String, String>);

impl Isp {
    /// Whether nobody says anything.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// The one of this interface: by its name, such as `en0`, and if not by what it is, such as `vpn`. The name of a
    /// tunnel is another one each day.
    pub fn of(&self, name: &str, kind: &str) -> Option<&str> {
        self.0.get(name).or_else(|| self.0.get(kind)).map(|label| label.trim()).filter(|label| !label.is_empty())
    }
}

/// How long things are kept.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Keep {
    /// The raw events and what each run printed, in days.
    pub raw_days: u32,
    /// The records of the runs and the database, in days. The answers of the experiments are in Git, and stay.
    pub runs_days: u32,
    /// Whether what somebody said to Claude Code and what it answered stays in the folder of a run that has ended, as it
    /// is. It is for whoever looks for a problem. Without it, it goes with the end of the run.
    pub conversation: bool,
}

impl Default for Keep {
    fn default() -> Self {
        Self { raw_days: 30, runs_days: 365, conversation: false }
    }
}

/// Somebody's lab.
#[derive(Debug, Clone)]
pub struct Lab {
    root: PathBuf,
    /// What `lab.toml` says.
    pub config: Config,
}

impl Lab {
    /// The lab in this folder. However somebody says it, such as `.` or `../lab/`, it is known by its whole path: programs
    /// that we start run in other folders, and [`Lab::sockets`] is another one for each lab.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, Error> {
        let root = root.into();
        // Without a working directory there is no whole path, and then it stays as it was said.
        let root = std::path::absolute(&root).map_or(root, |whole| whole.components().collect());
        let path = root.join("lab.toml");
        let config = if path.exists() { crate::read_toml(&path)? } else { Config::default() };
        Ok(Self { root, config })
    }

    /// The lab that somebody means: the folder they say, the one in [`VARIABLE`], the nearest one above the working
    /// directory with a `lab.toml`, or the one that every user has.
    pub fn find(said: Option<&Path>) -> Result<Self, Error> {
        if let Some(root) = said {
            return Self::open(root);
        }
        if let Some(root) = std::env::var_os(VARIABLE).filter(|root| !root.is_empty()) {
            return Self::open(root);
        }
        let here = std::env::current_dir().unwrap_or_default();
        match here.ancestors().find(|folder| folder.join("lab.toml").is_file()) {
            Some(root) => Self::open(root),
            None => Self::open(user_folder()),
        }
    }

    /// Where it is.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// What we want to know.
    pub fn experiments(&self) -> PathBuf {
        self.root.join("experiments")
    }

    /// The benchmarks.
    pub fn suites(&self) -> PathBuf {
        self.root.join("suites")
    }

    /// The folders with tasks: ours, and those that stay on this computer.
    pub fn fixtures(&self) -> Vec<PathBuf> {
        let ours = std::iter::once(self.root.join("fixtures"));
        ours.chain(self.config.private_fixtures.iter().map(|folder| self.root.join(folder))).collect()
    }

    /// The plugins of whoever measures.
    pub fn plugins(&self) -> Vec<PathBuf> {
        self.config.plugins.iter().map(|folder| self.root.join(folder)).collect()
    }

    /// What was decided.
    pub fn decisions(&self) -> PathBuf {
        self.root.join("decisions")
    }

    /// Everything that was measured.
    pub fn data(&self) -> PathBuf {
        self.root.join("data")
    }

    /// One folder for each run.
    pub fn runs(&self) -> PathBuf {
        self.data().join("runs")
    }

    /// The folder of one run.
    pub fn run(&self, run: &RunId) -> PathBuf {
        self.runs().join(run.as_str())
    }

    /// The database.
    pub fn database(&self) -> PathBuf {
        self.data().join("lab.db")
    }

    /// When something was wrong with the service, the network or the machine: see [`crate::incident`].
    pub fn incidents(&self) -> PathBuf {
        self.root.join("incidents.toml")
    }

    /// What each model costs, in dollars for a million tokens: for `cc-past`.
    pub fn prices(&self) -> PathBuf {
        self.root.join("prices.toml")
    }

    /// The list of folders outside of the lab that runs have made, one on each line. Whoever makes one writes it there
    /// before anything gets in, so that somebody else can take it away if the program that made it is killed.
    pub fn scratches(&self) -> PathBuf {
        self.data().join("scratch.jsonl")
    }

    /// The list of processes that runs have started, one on each line, so that somebody else can end them if the program
    /// that started them is killed.
    pub fn processes(&self) -> PathBuf {
        self.data().join("processes.jsonl")
    }

    /// Holds this lab for whoever runs experiments in it, until the file is closed, which also happens if the program is
    /// killed. Nothing if somebody else holds it.
    pub fn alone(&self) -> Result<Option<File>, Error> {
        let path = self.data().join("bench.lock");
        std::fs::create_dir_all(self.data()).map_err(|source| Error::file(self.data(), source))?;
        let file =
            File::options().create(true).append(true).open(&path).map_err(|source| Error::file(&path, source))?;
        match flock(&file, FlockOperation::NonBlockingLockExclusive) {
            Ok(()) => Ok(Some(file)),
            Err(rustix::io::Errno::WOULDBLOCK) => Ok(None),
            Err(problem) => Err(Error::file(path, problem.into())),
        }
    }

    /// What only its owner sees.
    pub fn private(&self) -> PathBuf {
        self.root.join("private")
    }

    /// The folder for sockets. Their paths cannot have more than 104 bytes on a Mac, so it is not inside of the lab.
    pub fn sockets(&self) -> PathBuf {
        sockets_of(&self.root)
    }

    /// Seals what is private with the key of this lab.
    pub fn sealer(&self) -> Result<Sealer, Error> {
        Sealer::open(&self.private().join("seal.key"))
    }
}

/// The folder for the sockets of the lab with this whole path, whatever is there now.
pub fn sockets_of(root: &Path) -> PathBuf {
    let tag = &crate::private::sha256(root.as_os_str().as_encoded_bytes())[..12];
    PathBuf::from(format!("/tmp/cc-lab-{}-{tag}", rustix::process::getuid().as_raw()))
}

/// Where the lab is of whoever never said anything.
fn user_folder() -> PathBuf {
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    if cfg!(target_os = "macos") {
        return home.join("Library/Application Support/cc-lab");
    }
    let data = std::env::var_os("XDG_DATA_HOME").filter(|folder| !folder.is_empty()).map(PathBuf::from);
    data.unwrap_or_else(|| home.join(".local/share")).join("cc-lab")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lab_without_a_file_is_a_lab() {
        let folder = tempfile::tempdir().unwrap();
        let lab = Lab::find(Some(folder.path())).unwrap();
        assert_eq!(lab.config, Config::default());
        assert_eq!(lab.run(&"r-1".into()), folder.path().join("data/runs/r-1"));
        assert!(lab.sockets().as_os_str().len() < 60);
    }

    #[test]
    fn only_one_holds_a_lab() {
        let folder = tempfile::tempdir().unwrap();
        let lab = Lab::open(folder.path()).unwrap();
        let first = lab.alone().unwrap();
        assert!(first.is_some() && lab.alone().unwrap().is_none());
        drop(first);
        assert!(lab.alone().unwrap().is_some());
    }

    #[test]
    fn a_lab_is_the_same_however_somebody_says_where_it_is() {
        let here = std::env::current_dir().unwrap();
        let whole = Lab::open(here.join("somewhere")).unwrap();
        for said in ["somewhere", "./somewhere", "somewhere/", ".//somewhere/."] {
            let lab = Lab::open(said).unwrap();
            assert_eq!((lab.root(), lab.sockets()), (whole.root(), whole.sockets()), "{said}");
        }
        assert_eq!(Lab::open(".").unwrap().root(), here);
        assert_ne!(Lab::open(".").unwrap().sockets(), whole.sockets());
    }

    #[test]
    fn who_gives_the_connection_goes_by_name_and_then_by_kind() {
        let config: Config = toml::from_str("isp = { en0 = \"home\", vpn = \"work\", en9 = \" \" }").unwrap();
        let of = |name, kind| config.isp.of(name, kind);
        assert_eq!((of("en0", "wifi"), of("utun7", "vpn")), (Some("home"), Some("work")));
        assert_eq!((of("en7", "ethernet"), of("en9", "ethernet")), (None, None));
        assert!(!config.isp.is_empty() && Config::default().isp.is_empty());
    }

    #[test]
    fn a_word_that_nobody_knows_is_a_mistake_and_is_said() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(folder.path().join("lab.toml"), "site = \"Madrid\"\nprivate_fixtures = [\"../mine\"]\n")
            .unwrap();
        let lab = Lab::open(folder.path()).unwrap();
        assert_eq!(lab.config.site.as_deref(), Some("Madrid"));
        assert_eq!(lab.fixtures()[1], folder.path().join("../mine"));
        std::fs::write(folder.path().join("lab.toml"), "sight = \"Madrid\"\n").unwrap();
        assert!(Lab::open(folder.path()).unwrap_err().to_string().contains("sight"));
    }
}
