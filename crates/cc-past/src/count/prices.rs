//! What the requests cost, by a table of prices that somebody wrote.

use crate::answer::Cost;
use crate::facts::{Request, Tokens};
use crate::problem::Problem;
use serde::Deserialize;
use std::collections::BTreeMap;
use toml::Spanned;

/// For how many tokens a price is.
const MILLION: f64 = 1_000_000.0;

/// The most that a price can be, in dollars for a million tokens. With more, a sum could be too large for a number.
const MOST: f64 = 1e9;

/// What each model costs, by its exact name. The default knows no price.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prices(BTreeMap<String, Price>);

/// Dollars for a million tokens of each kind.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Price {
    input: f64,
    output: f64,
    cache_read: f64,
    cache_write_5m: f64,
    cache_write_1h: f64,
}

/// A price as it is in the file, with its place in it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    input: Spanned<f64>,
    output: Spanned<f64>,
    cache_read: Spanned<f64>,
    cache_write_5m: Spanned<f64>,
    cache_write_1h: Spanned<f64>,
}

impl Prices {
    /// The prices of a file in TOML. It is whole, or it is refused with [`Problem::Prices`], that says nothing of what
    /// is inside. One without any model is refused too: somebody has not finished it.
    pub fn parse(text: &str) -> Result<Self, Problem> {
        let wrong = |at: Option<usize>| {
            let before = at.map(|at| &text.as_bytes()[..at.min(text.len())]);
            Problem::Prices { line: before.map(|before| before.iter().filter(|&&byte| byte == b'\n').count() + 1) }
        };
        // What `toml` says has a piece of the file, so only the place gets out.
        let models: BTreeMap<String, Written> =
            toml::from_str(text).map_err(|error| wrong(error.span().map(|place| place.start)))?;
        if models.is_empty() {
            return Err(wrong(None));
        }
        let number = |written: &Spanned<f64>| {
            let price = *written.get_ref();
            // This is not true of what is not a number either.
            if (0.0..=MOST).contains(&price) { Ok(price) } else { Err(wrong(Some(written.span().start))) }
        };
        let price = |(model, written): (String, Written)| -> Result<(String, Price), Problem> {
            let price = Price {
                input: number(&written.input)?,
                output: number(&written.output)?,
                cache_read: number(&written.cache_read)?,
                cache_write_5m: number(&written.cache_write_5m)?,
                cache_write_1h: number(&written.cache_write_1h)?,
            };
            Ok((model, price))
        };
        models.into_iter().map(price).collect::<Result<_, _>>().map(Self)
    }
}

impl Price {
    fn of(self, tokens: Tokens) -> f64 {
        let each = [
            (tokens.input, self.input),
            (tokens.output, self.output),
            (tokens.cache_read, self.cache_read),
            (tokens.cache_write_5m, self.cache_write_5m),
            (tokens.cache_write_1h, self.cache_write_1h),
        ];
        each.into_iter().map(|(tokens, price)| tokens as f64 * price).sum::<f64>() / MILLION
    }
}

/// Some requests together, by model. The tokens are added up before they are money, so no cent is lost on the way.
#[derive(Debug, Default)]
pub(super) struct Bill<'a> {
    requests: i64,
    models: BTreeMap<&'a str, Tokens>,
}

impl<'a> Bill<'a> {
    pub(super) fn add(&mut self, request: &'a Request) {
        self.requests += 1;
        *self.models.entry(&request.model).or_default() += request.tokens;
    }

    pub(super) fn requests(&self) -> i64 {
        self.requests
    }

    pub(super) fn tokens(&self) -> Tokens {
        self.models.values().copied().sum()
    }

    /// Without any request it is zero, because that is known.
    pub(super) fn cost(&self, prices: &Prices) -> Cost {
        let (mut known, mut no_price) = (0.0, Vec::new());
        for (&model, &tokens) in &self.models {
            match prices.0.get(model) {
                Some(price) => known += price.of(tokens),
                None => no_price.push(model.to_owned()),
            }
        }
        Cost { cost_usd: no_price.is_empty().then_some(known), cost_known_usd: known, no_price }
    }
}
