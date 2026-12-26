//! What each model costs, from a table that somebody writes, in dollars for a million tokens:
//!
//! ```toml
//! [claude-opus-5-6]
//! input = 4.0
//! output = 20.0
//! cache_read = 0.2
//! cache_write_5m = 5.0
//! cache_write_1h = 8.0
//! ```
//!
//! Nobody ships one, because prices change. Without the price of a model its cost is not known, and it is never a zero.

use crate::Trouble;
use crate::answer::Tokens;
use crate::read::why;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::Read as _;
use std::path::Path;

/// A table is a few lines. Whoever gives something larger has given something else.
const LARGEST: u64 = 1 << 20;

/// The prices of some models. Without a table, nobody has one.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Prices {
    models: BTreeMap<String, Price>,
}

/// The price of each kind of token, for those that have one.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Price {
    input: Option<Dollars>,
    output: Option<Dollars>,
    cache_read: Option<Dollars>,
    cache_write_5m: Option<Dollars>,
    cache_write_1h: Option<Dollars>,
}

/// So many dollars, and not less than none.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(try_from = "f64")]
struct Dollars(f64);

impl TryFrom<f64> for Dollars {
    type Error = &'static str;

    fn try_from(value: f64) -> Result<Self, Self::Error> {
        if value.is_finite() && !value.is_sign_negative() { Ok(Self(value)) } else { Err("not a price") }
    }
}

impl Prices {
    /// Reads a table. What is wrong with it is said without quoting it: it could be any other file, given by mistake.
    pub fn read(path: &Path) -> Result<Self, Trouble> {
        let mut bytes = Vec::new();
        File::open(path)
            .and_then(|file| file.take(LARGEST + 1).read_to_end(&mut bytes))
            .map_err(|problem| Trouble::Prices(why(&problem).to_owned()))?;
        if bytes.len() as u64 > LARGEST {
            return Err(Trouble::Prices("it is too large to be one".to_owned()));
        }
        let text = String::from_utf8(bytes).map_err(|_| Trouble::Prices("it is not text".to_owned()))?;
        let models = toml::from_str(&text).map_err(|problem| {
            let line = problem.span().map(|at| {
                let before = text.bytes().take(at.start).filter(|letter| *letter == b'\n').count();
                format!(" (line {})", before + 1)
            });
            Trouble::Prices(format!(
                "each model has input, output, cache_read, cache_write_5m or cache_write_1h, and each of them is a \
                 number of dollars that is not negative{}",
                line.unwrap_or_default()
            ))
        })?;
        Ok(Self { models })
    }

    /// What these tokens cost with this model, in dollars. Nothing if the table does not have exactly this model, or no
    /// price for a kind of token that is here. No tokens cost nothing, whoever has a price.
    pub fn of(&self, model: &str, tokens: &Tokens) -> Option<f64> {
        if tokens.total() == 0 {
            return Some(0.0);
        }
        let price = self.models.get(model)?;
        let kinds = [
            (tokens.input, price.input),
            (tokens.output, price.output),
            (tokens.cache_read, price.cache_read),
            (tokens.cache_write_5m, price.cache_write_5m),
            (tokens.cache_write_1h, price.cache_write_1h),
        ];
        let mut all = 0.0;
        for (count, price) in kinds.into_iter().filter(|(count, _)| *count > 0) {
            all += count as f64 * price?.0;
        }
        Some(all / 1e6)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &[u8]) -> Result<Prices, String> {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("prices.toml");
        std::fs::write(&path, text).unwrap();
        Prices::read(&path).map_err(|trouble| trouble.to_string())
    }

    const OPUS: &str =
        "[claude-opus-5-6]\ninput = 4\noutput = 20.0\ncache_read = 0.5\ncache_write_5m = 5.0\ncache_write_1h = 8.0\n";

    #[test]
    fn each_kind_of_token_has_its_price() {
        let prices = read(OPUS.as_bytes()).unwrap();
        let million = |place: usize| {
            let mut counts = [0; 5];
            counts[place] = 1_000_000;
            let [input, output, cache_read, cache_write_5m, cache_write_1h] = counts;
            Tokens { input, output, cache_read, cache_write_5m, cache_write_1h }
        };
        for (place, dollars) in [4.0, 20.0, 0.5, 5.0, 8.0].into_iter().enumerate() {
            assert_eq!(prices.of("claude-opus-5-6", &million(place)), Some(dollars), "{place}");
        }
        assert_eq!(prices.of("claude-opus-5", &million(0)), None);
        assert_eq!(prices.of("claude-opus-5-6[1m]", &million(0)), None);
    }

    #[test]
    fn a_price_that_is_missing_matters_only_if_somebody_used_it() {
        let prices = read(b"[m]\ninput = 2.0\n").unwrap();
        assert_eq!(prices.of("m", &Tokens { input: 500_000, ..Tokens::default() }), Some(1.0));
        assert_eq!(prices.of("m", &Tokens { input: 1, output: 1, ..Tokens::default() }), None);
        assert_eq!(prices.of("m", &Tokens::default()), Some(0.0));
        assert_eq!(Prices::default().of("m", &Tokens::default()), Some(0.0));
        assert_eq!(Prices::default().of("m", &Tokens { output: 1, ..Tokens::default() }), None);
    }

    #[test]
    fn what_is_wrong_with_a_table_is_said_without_quoting_it() {
        for (text, line) in [
            ("[m]\ninput = 1.0\nSECRET = 2.0\n", 3),
            ("[m]\ninput = -1.0\n", 2),
            ("[m]\ninput = nan\n", 2),
            ("[m]\ninput = inf\n", 2),
            ("[m]\noutput = 1.0\ninput = \"SECRET\"\n", 3),
            ("SECRET = 4.0\n", 1),
            ("{\"type\":\"user\",\"message\":\"SECRET\"}\n", 1),
        ] {
            let trouble = read(text.as_bytes()).unwrap_err();
            assert!(!trouble.contains("SECRET"), "{trouble}");
            assert!(trouble.ends_with(&format!("(line {line})")), "{text}: {trouble}");
        }
        assert!(read(b"\xff\xfe").unwrap_err().ends_with("it is not text"));
        assert!(read(&b"# \n".repeat(400_000)).unwrap_err().ends_with("it is too large to be one"));
        assert_eq!(read(b""), Ok(Prices::default()));
        let gone = Prices::read(Path::new("/no/such/SECRET.toml")).unwrap_err().to_string();
        assert!(gone.ends_with("it is not there") && !gone.contains("SECRET"), "{gone}");
    }
}
