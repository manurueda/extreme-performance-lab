//! Tokens, and what they cost.
//!
//! Prices change, so they are not in the program: they come from a file. What has no price has no cost, and that is said.
//! Tokens are added up first and multiplied afterwards, so the same tokens cost the same in whatever order they come.

use crate::line::Usage;
use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::{self, Read};
use std::ops::AddAssign;
use std::path::Path;

/// Some models cost more for a request with more tokens than this in front of them. What is in the cache is there too.
const LONG: u64 = 100_000;
/// The largest file with prices that we read. The one that comes with the lab is a hundred times smaller.
const MOST: u64 = 1 << 20;

/// Tokens, by what they cost. They do not overlap.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Tokens {
    /// In front of the model, and not from the cache.
    pub input: u64,
    /// Written by the model.
    pub output: u64,
    /// Read from the cache.
    pub cache_read: u64,
    /// Written in the cache, for five minutes.
    pub cache_write_5m: u64,
    /// The same, for an hour.
    pub cache_write_1h: u64,
}

impl Tokens {
    pub(crate) fn of(usage: &Usage<'_>) -> Self {
        let written = &usage.cache_creation.0;
        let hour = written.ephemeral_1h_input_tokens.number().unwrap_or(0);
        let short = written.ephemeral_5m_input_tokens.number().unwrap_or(0);
        // The whole is the sum of both. What it has and they have not is of five minutes, which is what there is by default.
        let whole = usage.cache_creation_input_tokens.number().unwrap_or(0);
        Self {
            input: usage.input_tokens.number().unwrap_or(0),
            output: usage.output_tokens.number().unwrap_or(0),
            cache_read: usage.cache_read_input_tokens.number().unwrap_or(0),
            cache_write_5m: short.max(whole.saturating_sub(hour)),
            cache_write_1h: hour,
        }
    }

    /// Each kind of them, in the order of its fields.
    pub fn each(&self) -> [u64; 5] {
        let Self { input, output, cache_read, cache_write_5m, cache_write_1h } = *self;
        [input, output, cache_read, cache_write_5m, cache_write_1h]
    }

    /// All of them.
    pub fn all(&self) -> u64 {
        self.each().into_iter().fold(0, u64::saturating_add)
    }

    /// Whether these are of a request with so much in front of the model that some models cost more.
    fn long(&self) -> bool {
        self.all().saturating_sub(self.output) > LONG
    }
}

impl AddAssign for Tokens {
    fn add_assign(&mut self, more: Self) {
        self.input = self.input.saturating_add(more.input);
        self.output = self.output.saturating_add(more.output);
        self.cache_read = self.cache_read.saturating_add(more.cache_read);
        self.cache_write_5m = self.cache_write_5m.saturating_add(more.cache_write_5m);
        self.cache_write_1h = self.cache_write_1h.saturating_add(more.cache_write_1h);
    }
}

/// Requests and their tokens, by model.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Spent(BTreeMap<String, Asked>);

/// What a model was asked.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Asked {
    requests: u64,
    /// The tokens of those that are not long, and of those that are.
    short: Tokens,
    long: Tokens,
}

impl AddAssign for Asked {
    fn add_assign(&mut self, more: Self) {
        self.requests += more.requests;
        self.short += more.short;
        self.long += more.long;
    }
}

impl Spent {
    /// One more request to this model.
    pub fn add(&mut self, model: &str, tokens: Tokens) {
        let none = Tokens::default();
        let (short, long) = if tokens.long() { (none, tokens) } else { (tokens, none) };
        let one = Asked { requests: 1, short, long };
        match self.0.get_mut(model) {
            Some(all) => *all += one,
            None => _ = self.0.insert(model.to_owned(), one),
        }
    }

    /// Puts these with others.
    pub fn join(&mut self, others: &Self) {
        for (model, asked) in &others.0 {
            *self.0.entry(model.clone()).or_default() += *asked;
        }
    }

    /// How many requests there were.
    pub fn requests(&self) -> u64 {
        self.0.values().map(|asked| asked.requests).sum()
    }

    /// The tokens of all of them.
    pub fn tokens(&self) -> Tokens {
        self.0.values().fold(Tokens::default(), |mut all, asked| {
            all += asked.short;
            all += asked.long;
            all
        })
    }
}

/// What a million tokens of a model cost, in dollars.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Price {
    input: f64,
    output: f64,
    cache_read: f64,
    cache_write_5m: f64,
    cache_write_1h: f64,
    /// The same for long requests, if they cost something else.
    long: Option<Box<Price>>,
}

impl Price {
    /// In the order of [`Tokens::each`].
    fn each(&self) -> [f64; 5] {
        [self.input, self.output, self.cache_read, self.cache_write_5m, self.cache_write_1h]
    }

    fn of(&self, asked: &Asked) -> f64 {
        let cost = |price: &Self, tokens: Tokens| {
            price.each().iter().zip(tokens.each()).map(|(price, tokens)| price * tokens as f64).sum::<f64>() / 1e6
        };
        cost(self, asked.short) + cost(self.long.as_deref().unwrap_or(self), asked.long)
    }

    fn right(&self) -> bool {
        self.each().iter().all(|price| price.is_finite() && *price >= 0.0)
            // One that is long is not longer still.
            && self.long.as_ref().is_none_or(|long| long.long.is_none() && long.right())
    }
}

/// What is in a file with prices. Reading a pipe could wait for ever.
fn text(path: &Path) -> io::Result<String> {
    let about = path.metadata()?;
    if about.is_dir() {
        return Err(io::ErrorKind::IsADirectory.into());
    }
    if !about.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let mut text = String::new();
    let read = std::fs::File::open(path)?.take(MOST + 1).read_to_string(&mut text)?;
    if read as u64 > MOST { Err(io::ErrorKind::FileTooLarge.into()) } else { Ok(text) }
}

/// What each model costs, by its exact name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prices(BTreeMap<String, Price>);

impl Prices {
    /// Reads them from a file of TOML, with a table for each model.
    pub fn read(path: &Path) -> Result<Self> {
        // Neither the path nor what is in the file goes into an error: somebody can have said another file.
        let text = text(path)
            .map_err(|problem| anyhow!("{}", problem.kind()))
            .context("the file with the prices cannot be read")?;
        Self::parse(&text)
    }

    fn parse(text: &str) -> Result<Self> {
        let how = "each model is a table with its exact name and five numbers: input, output, cache_read, \
                   cache_write_5m and cache_write_1h, in dollars for a million tokens";
        let all: BTreeMap<String, Price> = toml::from_str(text).map_err(|problem: toml::de::Error| {
            let line =
                problem.span().and_then(|span| text.get(..span.start)).map(|before| before.matches('\n').count());
            let place = line.map(|line| format!(" (line {})", line + 1)).unwrap_or_default();
            anyhow!("the prices are not right{place}: {how}")
        })?;
        if !all.values().all(Price::right) {
            bail!("the prices are not right: one of them is less than nothing, or no number");
        }
        Ok(Self(all))
    }

    /// Whether there is none.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// What these requests cost.
    pub fn cost(&self, spent: &Spent) -> Cost {
        let mut cost = Cost::default();
        for (model, asked) in &spent.0 {
            match self.0.get(model) {
                Some(price) => cost.cost_known_usd += price.of(asked),
                None => cost.no_price.push(model.clone()),
            }
        }
        cost.cost_known_usd = tidy(cost.cost_known_usd);
        cost.cost_usd = cost.no_price.is_empty().then_some(cost.cost_known_usd);
        cost
    }
}

/// A thousandth of a millionth of a dollar is less than any token costs. What is beyond is only how a computer adds up.
pub(crate) fn tidy(dollars: f64) -> f64 {
    let tidy = (dollars * 1e9).round() / 1e9;
    // Without this, nothing could be less than nothing.
    if tidy == 0.0 { 0.0 } else { tidy }
}

/// What something cost, as far as somebody knows.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Cost {
    /// In dollars. Nothing if a model has no price.
    pub cost_usd: Option<f64>,
    /// What is of the models that have a price.
    pub cost_known_usd: f64,
    /// The models that have none.
    pub no_price: Vec<String>,
}

impl Cost {
    /// The same, if this is `all` that there was. If something could not be read, nobody knows what the whole cost.
    pub(crate) fn of_all(mut self, all: bool) -> Self {
        self.cost_usd = self.cost_usd.filter(|_| all);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: &str = "[a]\ninput = 4\noutput = 20.0\ncache_read = 0.2\ncache_write_5m = 5.0\ncache_write_1h = 8.0\n";

    #[test]
    fn each_kind_of_token_has_its_price() {
        let prices = Prices::parse(ONE).unwrap();
        let mut spent = Spent::default();
        let tokens = Tokens { input: 1000, output: 100, cache_read: 10_000, cache_write_5m: 200, cache_write_1h: 300 };
        spent.add("a", tokens);
        spent.add("a", tokens);
        let cost = prices.cost(&spent);
        assert_eq!(cost, Cost { cost_usd: Some(0.0228), cost_known_usd: 0.0228, no_price: Vec::new() });
        assert_eq!((spent.requests(), spent.tokens().all()), (2, 23_200));
    }

    #[test]
    fn a_long_request_can_cost_more_and_a_long_session_of_short_ones_does_not() {
        let long = ONE.replace("[a]", "[a.long]").replace("= 4", "= 400");
        let (one, two) = (Prices::parse(ONE).unwrap(), Prices::parse(&format!("{ONE}{long}")).unwrap());
        let cost = |prices: &Prices, input: u64, cache_read: u64| {
            let mut spent = Spent::default();
            (0..3).for_each(|_| spent.add("a", Tokens { input, cache_read, output: 90_000, ..Tokens::default() }));
            prices.cost(&spent).cost_known_usd
        };
        // What the model writes does not count, and what comes from the cache does.
        assert_eq!((cost(&one, 60_000, 40_000), cost(&two, 60_000, 40_000)), (6.144, 6.144));
        assert_eq!((cost(&one, 60_000, 40_001), cost(&two, 60_000, 40_001)), (6.144_000_6, 77.424_000_6));
        let longer = long.replace("[a.long]", "[a.long.long]");
        for wrong in [long.replace("400", "-1"), format!("{long}{longer}")] {
            assert!(Prices::parse(&format!("{ONE}{wrong}")).is_err(), "{wrong}");
        }
    }

    #[test]
    fn what_has_no_price_is_never_for_nothing() {
        let prices = Prices::parse(ONE).unwrap();
        let mut spent = Spent::default();
        spent.add("a-20261201", Tokens::default());
        let cost = prices.cost(&spent);
        assert_eq!((cost.cost_usd, cost.no_price), (None, vec!["a-20261201".to_owned()]));
        assert_eq!(prices.cost(&Spent::default()).cost_usd, Some(0.0));
    }

    #[test]
    fn a_mistake_says_its_line_and_not_what_is_there() {
        for (text, line) in [
            (ONE.replace("0.2", "\"secret\""), "line 4"),
            (ONE.replace("cache_read", "secret"), "line 4"),
            (format!("{ONE}[b]\ninput = 1\n"), "line 7"),
            (format!("{ONE}secret"), "line 7"),
        ] {
            let said = format!("{:#}", Prices::parse(&text).unwrap_err());
            assert!(said.contains(line) && !said.contains("secret"), "{said}");
        }
        for wrong in ["-1.0", "nan", "inf"] {
            assert!(Prices::parse(&ONE.replace("0.2", wrong)).is_err(), "{wrong}");
        }
        assert!(Prices::parse("").unwrap().is_empty());
    }
}
