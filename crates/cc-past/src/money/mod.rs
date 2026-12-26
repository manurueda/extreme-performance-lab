//! What requests cost, by a table of prices that somebody wrote.
//!
//! ```toml
//! [claude-opus-5-6]
//! input = 4.0            # dollars for each million of tokens
//! output = 20.0
//! cache_read = 0.2
//! cache_write_5m = 5.0
//! cache_write_1h = 8.0
//! ```
//!
//! Some models have a second price, for the requests with a lot in front of the model. It goes in a table inside of
//! theirs, `[claude-haiku-5-5.long]`, with the same five and `over`: with more tokens than that in front, a request pays all
//! of it at the second price.

use crate::json::Cost;
use crate::model::{Request, Session, Tokens};
use crate::problem::{Problem, reason};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::File;
use std::io::{self, ErrorKind, Read};
use std::path::Path;

/// A table of prices is never larger than this.
const LARGEST: u64 = 1 << 20;
/// What a price has, in the order of [`Tokens`].
const FIELDS: [&str; 5] = ["input", "output", "cache_read", "cache_write_5m", "cache_write_1h"];

/// What each model costs, by its exact name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prices(BTreeMap<String, Price>);

/// What a model costs, in dollars for each million of tokens.
#[derive(Debug, Clone, PartialEq)]
struct Price {
    usual: [f64; 5],
    /// What a request costs with more tokens than so many in front of the model.
    long: Option<(u64, [f64; 5])>,
}

impl Prices {
    /// The table of a file that somebody said.
    pub fn read(file: &Path) -> Result<Self, Problem> {
        Self::of("the file of --prices", text(file))
    }

    /// The `prices.toml` of a lab. If there is none, nobody knows any price.
    pub fn of_the_lab(root: &Path) -> Result<Self, Problem> {
        match text(&root.join("prices.toml")) {
            Err(problem) if problem.kind() == ErrorKind::NotFound => Ok(Self::default()),
            text => Self::of("`prices.toml` of the lab", text),
        }
    }

    /// Whether nobody knows any price.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// What these requests cost together. It takes them one by one, and not their tokens added up, because what a token
    /// costs can depend on how long its own request is.
    pub fn cost<'a>(&self, requests: impl IntoIterator<Item = &'a Request>) -> Cost {
        // The tokens of each price go together before anybody multiplies, so the order of the requests changes nothing.
        let mut sums: BTreeMap<(&str, bool), Tokens> = BTreeMap::new();
        let mut no_price = BTreeSet::new();
        for one in requests {
            match self.0.get(&*one.model) {
                Some(price) => {
                    let long = price.long.is_some_and(|(over, _)| one.tokens.read() > over);
                    *sums.entry((&*one.model, long)).or_default() += one.tokens;
                }
                None => {
                    no_price.insert(one.model.to_string());
                }
            }
        }
        let known = |((model, long), tokens): (&(&str, bool), &Tokens)| {
            let price = &self.0[*model];
            let each = price.long.filter(|_| *long).map_or(price.usual, |(_, each)| each);
            let Tokens { input, output, cache_read, cache_write_5m, cache_write_1h } = *tokens;
            let used = [input, output, cache_read, cache_write_5m, cache_write_1h];
            used.iter().zip(each).fold(0.0, |sum, (tokens, usd)| sum + *tokens as f64 * usd) / 1_000_000.0
        };
        let cost_known_usd = sums.iter().map(known).fold(0.0, |sum, one| sum + one);
        let no_price: Vec<String> = no_price.into_iter().collect();
        Cost { cost_usd: no_price.is_empty().then_some(cost_known_usd), cost_known_usd, no_price }
    }

    fn of(whose: &'static str, text: io::Result<String>) -> Result<Self, Problem> {
        let text = text.map_err(|problem| reason(problem.kind()));
        text.and_then(|text| table(&text)).map(Self).map_err(|what| Problem::Prices { whose, what })
    }
}

fn text(file: &Path) -> io::Result<String> {
    let mut text = String::new();
    if File::open(file)?.take(LARGEST + 1).read_to_string(&mut text)? as u64 > LARGEST {
        return Err(ErrorKind::FileTooLarge.into());
    }
    Ok(text)
}

/// Reads a table, or says where it is wrong. Somebody can give us another file by mistake, so what it says is not repeated.
fn table(text: &str) -> Result<BTreeMap<String, Price>, String> {
    let table: toml::Table = text.parse().map_err(|problem: toml::de::Error| {
        let before = &text.as_bytes()[..problem.span().map_or(0, |at| at.start.min(text.len()))];
        format!("line {} is not TOML", before.iter().filter(|one| **one == b'\n').count() + 1)
    })?;
    let mut all = BTreeMap::new();
    for (model, said) in table {
        let who = called(&model);
        let said = said.as_table().ok_or_else(|| format!("{who} is not a table of prices"))?;
        let usual = five(&who, said)?;
        let long = match said.get("long") {
            None => None,
            Some(said) => {
                let who = format!("the price for long requests of {who}");
                let said = said.as_table().ok_or_else(|| format!("{who} is not a table"))?;
                let over = said.get("over").ok_or_else(|| format!("{who} has no `over`"))?.as_integer();
                let over = over.and_then(|over| u64::try_from(over).ok());
                Some((over.ok_or_else(|| format!("`over` in {who} is not a number of tokens"))?, five(&who, said)?))
            }
        };
        all.insert(model, Price { usual, long });
    }
    Ok(all)
}

fn five(who: &str, said: &toml::Table) -> Result<[f64; 5], String> {
    let mut all = [0.0; 5];
    for (each, field) in all.iter_mut().zip(FIELDS) {
        let said = said.get(field).ok_or_else(|| format!("{who} has no `{field}`"))?;
        let number = said.as_float().or_else(|| said.as_integer().map(|whole| whole as f64));
        *each = number
            .filter(|usd| usd.is_finite() && *usd >= 0.0)
            .ok_or_else(|| format!("`{field}` of {who} is not a price"))?;
    }
    Ok(all)
}

/// How a model is called in an error. What does not look like the name of one is not repeated.
fn called(model: &str) -> String {
    let letter = |one: char| one.is_ascii_alphanumeric() || matches!(one, '-' | '_' | '.' | ':' | '@' | '[' | ']');
    if model.len() <= 100 && model.chars().all(letter) { format!("`{model}`") } else { "one of them".to_owned() }
}

/// Each request of a session once, with the agent that it counts for: a place in [`Session::agents`]. One that is in the
/// files of two agents is of the first of them.
pub fn once(session: &Session) -> Vec<(usize, &Request)> {
    let mut seen: HashSet<&str> = HashSet::new();
    let mut all = Vec::new();
    for (agent, one) in session.agents.iter().enumerate() {
        all.extend(one.requests.iter().filter(|request| seen.insert(&request.id)).map(|request| (agent, request)));
    }
    all
}
