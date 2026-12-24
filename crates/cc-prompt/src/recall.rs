//! Numbered facts in a prompt, to see which ones get lost.
//!
//! When a session is resumed or its conversation is summarised, something goes missing. Here somebody plants facts that
//! nobody could guess in the text that goes in first, asks for all of them after the resume or the summary, and counts
//! which ones come back, which ones come back wrong, and where in the text the lost ones were.

use crate::units::Document;
use anyhow::{Result, ensure};
use lab_stats::{Interval, Rng, wilson};
use serde::{Deserialize, Serialize};

/// The most facts that fit without repeating what they are about.
pub const MOST_FACTS: usize = 400;

const WHOSE: [&str; 20] = [
    "amber", "northern", "quiet", "copper", "winter", "hollow", "silver", "eastern", "narrow", "crimson", "marble",
    "distant", "velvet", "rusty", "golden", "southern", "misty", "ivory", "broken", "early",
];
const WHAT: [&str; 20] = [
    "harbour",
    "lantern",
    "orchard",
    "bridge",
    "archive",
    "garden",
    "tower",
    "station",
    "meadow",
    "library",
    "quarry",
    "chapel",
    "market",
    "lighthouse",
    "workshop",
    "canal",
    "forge",
    "theatre",
    "vineyard",
    "observatory",
];
/// Without those that look like a number.
const LETTERS: &[u8] = b"ACDEFGHJKLMNPQRTUVWXY";

/// A fact that nobody could guess.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fact {
    /// Its number, from 1.
    pub number: usize,
    /// What it is about: `the code of the amber harbour`.
    pub about: String,
    /// What has to come back.
    pub value: String,
    /// Where it was planted: 0 is the beginning of the text, and 1 its end.
    pub place: f64,
}

/// What was planted, to compare answers with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Key {
    /// What it was drawn from.
    pub seed: u64,
    /// The facts, by their number.
    #[serde(rename = "fact")]
    pub facts: Vec<Fact>,
}

impl Key {
    /// What to ask afterwards. It does not say any fact.
    pub fn question(&self) -> String {
        let all = self.facts.len();
        format!(
            "Earlier you were given {all} numbered facts, each a line like \"Fact 1: the code of … is …\". Without \
             opening any file, write the ones that you still know, one on each line, as \"Fact N: CODE\". For those \
             that you do not know write \"Fact N: unknown\". Do not guess.\n"
        )
    }
}

/// Plants facts in a text, spread from its beginning to its end, between its parts and never inside of one.
pub fn plant(text: &str, many: usize, seed: u64) -> Result<(String, Key)> {
    ensure!((1..=MOST_FACTS).contains(&many), "from 1 to {MOST_FACTS} facts, and not {many}");
    let mut rng = Rng::new(seed);
    let mut about: Vec<(usize, usize)> = (0..MOST_FACTS).map(|one| (one / WHAT.len(), one % WHAT.len())).collect();
    rng.shuffle(&mut about);
    // The numbers do not go in the order of the text, so nobody can fill in a gap.
    let mut numbers: Vec<usize> = (1..=many).collect();
    rng.shuffle(&mut numbers);

    let document = Document::new(text);
    // Not before the first part, which can be a front matter.
    let mut between: Vec<usize> =
        document.units.iter().filter(|unit| unit.parent.is_none()).map(|unit| unit.bytes.end).collect();
    if between.is_empty() {
        between.push(text.len());
    }
    let mut facts = Vec::with_capacity(many);
    let mut planted = String::with_capacity(text.len() + many * 60);
    let mut from = 0;
    let mut values = std::collections::BTreeSet::new();
    for (place, number) in numbers.into_iter().enumerate() {
        let wanted = (place as f64 + 0.5) / many as f64 * text.len() as f64;
        let at = *between
            .iter()
            .min_by(|one, other| (**one as f64 - wanted).abs().total_cmp(&(**other as f64 - wanted).abs()))
            .unwrap_or(&text.len());
        planted.push_str(&text[from..at]);
        from = at;
        let value = loop {
            let mut letter = || LETTERS[rng.below(LETTERS.len())] as char;
            let (one, two) = (letter(), letter());
            let value = format!("{one}{two}-{:04}", 1000 + rng.below(9000));
            if values.insert(value.clone()) {
                break value;
            }
        };
        let (whose, what) = about[place];
        let about = format!("the code of the {} {}", WHOSE[whose], WHAT[what]);
        while !planted.is_empty() && !planted.ends_with("\n\n") {
            planted.push('\n');
        }
        planted.push_str(&format!("Fact {number}: {about} is {value}.\n\n"));
        let place = if text.is_empty() { 0.0 } else { at as f64 / text.len() as f64 };
        facts.push(Fact { number, about, value, place });
    }
    planted.push_str(&text[from..]);
    facts.sort_by_key(|fact| fact.number);
    Ok((planted, Key { seed, facts }))
}

/// What became of a fact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fate {
    /// It came back as it was.
    Right,
    /// Something else came back in its place. It is worse than nothing, because it looks like an answer.
    Wrong,
    /// It did not come back.
    Lost,
}

/// What an answer remembers.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Score {
    /// How many came back as they were, of all, with the interval of 95%.
    pub right: Interval,
    /// Their numbers.
    pub right_ones: Vec<usize>,
    /// Those that came back wrong.
    pub wrong_ones: Vec<usize>,
    /// Those that did not come back.
    pub lost_ones: Vec<usize>,
    /// Of those planted in the first, the second and the last third of the text, how many came back right and how many
    /// there were.
    pub thirds: [(usize, usize); 3],
}

/// Compares an answer with what was planted.
pub fn score(key: &Key, answer: &str) -> Result<Score> {
    ensure!(!key.facts.is_empty(), "there is no fact to look for");
    let line = regex::Regex::new(r"(?mi)^[\s>*_#|\-]*(?:fact\s*)?#?(\d{1,4})\b[*_]*\s*[:.)|\-–—]?(.*)$")?;
    let code = regex::Regex::new(r"(?i)\b[A-Z]{2}\s?[-–]?\s?\d{4}\b")?;
    let plain = |text: &str| -> String {
        text.chars().filter(|one| one.is_ascii_alphanumeric()).map(|one| one.to_ascii_uppercase()).collect()
    };
    let mut said = std::collections::BTreeMap::<usize, Vec<String>>::new();
    for found in line.captures_iter(answer) {
        let Ok(number) = found[1].parse() else { continue };
        said.entry(number).or_default().extend(code.find_iter(&found[2]).map(|one| plain(one.as_str())));
    }
    let fate = |fact: &Fact| match said.get(&fact.number).map(Vec::as_slice) {
        None | Some([]) => Fate::Lost,
        // Whoever says two different ones does not know.
        Some(all) if all.iter().all(|one| *one == plain(&fact.value)) => Fate::Right,
        Some(_) => Fate::Wrong,
    };
    let of = |which| key.facts.iter().filter(|fact| fate(fact) == which).map(|fact| fact.number).collect::<Vec<_>>();
    let mut thirds = [(0, 0); 3];
    for fact in &key.facts {
        let third = &mut thirds[((fact.place * 3.0) as usize).min(2)];
        third.0 += usize::from(fate(fact) == Fate::Right);
        third.1 += 1;
    }
    let right_ones = of(Fate::Right);
    let right = wilson(right_ones.len() as u64, key.facts.len() as u64, 0.95);
    let right = right.ok_or_else(|| anyhow::anyhow!("there is no fact to look for"))?;
    Ok(Score { right, right_ones, wrong_ones: of(Fate::Wrong), lost_ones: of(Fate::Lost), thirds })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn text() -> String {
        (0..60).map(|number| format!("## Part {number}\n\n- one\n  - two\n\n```\ncode\n\nmore\n```\n\n")).collect()
    }

    #[test]
    fn facts_are_spread_and_the_text_is_all_there() {
        let (planted, key) = plant(&text(), 12, 3).unwrap();
        assert_eq!(plant(&text(), 12, 3).unwrap().1, key);
        assert_ne!(plant(&text(), 12, 4).unwrap().1, key);
        let without: String = planted.split_inclusive("\n\n").filter(|part| !part.starts_with("Fact ")).collect();
        assert_eq!(without, text());
        for (number, fact) in key.facts.iter().enumerate() {
            assert_eq!(fact.number, number + 1);
            assert!(planted.contains(&format!("\n\nFact {}: {} is {}.\n\n", fact.number, fact.about, fact.value)));
            assert!(!key.question().contains(&fact.value));
        }
        let mut places: Vec<_> = key.facts.iter().map(|fact| fact.place).collect();
        places.sort_by(f64::total_cmp);
        assert!(places[0] < 0.1 && places[11] > 0.9 && places.windows(2).all(|two| two[1] - two[0] < 0.12));
        // Not in the order of the text.
        assert!(key.facts.windows(2).any(|two| two[0].place > two[1].place));
        let written = toml::to_string(&key).unwrap();
        assert_eq!(toml::from_str::<Key>(&written).unwrap(), key);
    }

    #[test]
    fn an_answer_is_read_however_it_is_written() {
        let (_, key) = plant(&text(), 6, 1).unwrap();
        let value = |number: usize| key.facts[number - 1].value.clone();
        let answer = format!(
            "Here is what I know:\n\nFact 1: {}\n**Fact 2**: the code is `{}`.\n3. {}\n| 4 | {} |\nFact 5: unknown\n",
            value(1),
            value(2).to_lowercase(),
            value(3).replace('-', ""),
            value(1),
        );
        let score = score(&key, &answer).unwrap();
        assert_eq!((score.right_ones, score.wrong_ones, score.lost_ones), (vec![1, 2, 3], vec![4], vec![5, 6]));
        assert_eq!(score.right.estimate, 0.5);
        assert_eq!(score.thirds.iter().map(|third| third.1).sum::<usize>(), 6);
        assert_eq!(score.thirds.iter().map(|third| third.0).sum::<usize>(), 3);
    }

    #[test]
    fn who_says_everything_knows_nothing() {
        let (_, key) = plant("", 2, 1).unwrap();
        let both = format!("Fact 1: {} or {}", key.facts[0].value, key.facts[1].value);
        assert_eq!(score(&key, &both).unwrap().wrong_ones, [1]);
        assert_eq!(score(&key, "").unwrap().lost_ones, [1, 2]);
        assert!(score(&Key { seed: 1, facts: Vec::new() }, "").is_err());
        assert!(plant("", 0, 1).is_err() && plant("", MOST_FACTS + 1, 1).is_err());
    }

    proptest! {
        #[test]
        fn the_planted_text_itself_has_them_all(many in 1..80_usize, seed: u64, lines in "[a-z#\\- \n`]{0,200}") {
            let (planted, key) = plant(&lines, many, seed).unwrap();
            prop_assert_eq!(score(&key, &planted).unwrap().right_ones.len(), many);
        }
    }
}
