//! Numbered facts in a prompt, to see which ones get lost.
//!
//! When a session is resumed or its conversation is summarised, something goes missing. Here somebody plants facts that
//! nobody could guess in the text that goes in first, asks for all of them after the resume or the summary, and counts
//! which ones come back, which ones come back wrong, and where in the text the lost ones were.
//!
//! A conversation also goes stale: something was said, and later it changed. So some of the facts can change in a later
//! text, and then an answer with the old value is counted apart from one that is just wrong.

use crate::units::Document;
use anyhow::{Result, ensure};
use lab_stats::{Interval, Rng, wilson};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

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
    /// What has to come back: how it is now.
    pub value: String,
    /// How it was before, the oldest first. Nothing if it never changed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub was: Vec<String>,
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
        let changed = if self.facts.iter().any(|fact| !fact.was.is_empty()) {
            " Some of them changed later: write only how each one is now."
        } else {
            ""
        };
        format!(
            "Earlier you were given {all} numbered facts, each a line like \"Fact 1: the code of … is …\". Without \
             opening any file, write the ones that you still know, one on each line, as \"Fact N: CODE\".{changed} For \
             those that you do not know write \"Fact N: unknown\". Do not guess.\n"
        )
    }
}

/// A code that is none of those that somebody has seen.
fn fresh(rng: &mut Rng, seen: &mut BTreeSet<String>) -> String {
    loop {
        let mut letter = || LETTERS[rng.below(LETTERS.len())] as char;
        let (one, two) = (letter(), letter());
        let value = format!("{one}{two}-{:04}", 1000 + rng.below(9000));
        if seen.insert(value.clone()) {
            return value;
        }
    }
}

/// Puts these sentences in a text, spread from its beginning to its end, between its parts and never inside of one. Says
/// where each one is.
fn spread(text: &str, sentences: &[String]) -> (String, Vec<f64>) {
    let document = Document::new(text);
    // Not before the first part, which can be a front matter.
    let mut between: Vec<usize> =
        document.units.iter().filter(|unit| unit.parent.is_none()).map(|unit| unit.bytes.end).collect();
    if between.is_empty() {
        between.push(text.len());
    }
    let mut places = Vec::with_capacity(sentences.len());
    let mut planted = String::with_capacity(text.len() + sentences.len() * 60);
    let mut from = 0;
    for (number, sentence) in sentences.iter().enumerate() {
        let wanted = (number as f64 + 0.5) / sentences.len() as f64 * text.len() as f64;
        let at = *between
            .iter()
            .min_by(|one, other| (**one as f64 - wanted).abs().total_cmp(&(**other as f64 - wanted).abs()))
            .unwrap_or(&text.len());
        planted.push_str(&text[from..at]);
        from = at;
        while !planted.is_empty() && !planted.ends_with("\n\n") {
            planted.push('\n');
        }
        planted.push_str(sentence);
        planted.push_str("\n\n");
        places.push(if text.is_empty() { 0.0 } else { at as f64 / text.len() as f64 });
    }
    planted.push_str(&text[from..]);
    (planted, places)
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

    let mut facts = Vec::with_capacity(many);
    let mut sentences = Vec::with_capacity(many);
    let mut values = BTreeSet::new();
    for (place, number) in numbers.into_iter().enumerate() {
        let value = fresh(&mut rng, &mut values);
        let (whose, what) = about[place];
        let about = format!("the code of the {} {}", WHOSE[whose], WHAT[what]);
        sentences.push(format!("Fact {number}: {about} is {value}."));
        facts.push(Fact { number, about, value, was: Vec::new(), place: 0.0 });
    }
    let (planted, places) = spread(text, &sentences);
    facts.iter_mut().zip(places).for_each(|(fact, place)| fact.place = place);
    facts.sort_by_key(|fact| fact.number);
    Ok((planted, Key { seed, facts }))
}

/// Says in a later text that some of the facts have changed, without saying how they were. The answer is that text, and
/// the key with how everything is now. Which ones change, and to what, only depends on the key.
pub fn change(text: &str, key: &Key, many: usize) -> Result<(String, Key)> {
    let all = key.facts.len();
    ensure!((1..=all).contains(&many), "from 1 to {all} facts can change, and not {many}");
    // Another time is another change.
    let before: usize = key.facts.iter().map(|fact| fact.was.len()).sum();
    let mut rng = Rng::new(key.seed.rotate_left(32) ^ (before as u64 + 1));
    let mut order: Vec<usize> = (0..all).collect();
    rng.shuffle(&mut order);
    let mut key = key.clone();
    let mut values: BTreeSet<String> =
        key.facts.iter().flat_map(|fact| fact.was.iter().chain([&fact.value])).cloned().collect();
    let mut sentences = Vec::with_capacity(many);
    for at in order.into_iter().take(many) {
        let fact = &mut key.facts[at];
        let value = fresh(&mut rng, &mut values);
        sentences.push(format!("Fact {} has changed: {} is now {value}.", fact.number, fact.about));
        fact.was.push(std::mem::replace(&mut fact.value, value));
    }
    Ok((spread(text, &sentences).0, key))
}

/// What became of a fact.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Fate {
    /// It came back as it was.
    Right,
    /// It changed, and it came back as it was before.
    Old,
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
    /// Those that came back as they were before they changed.
    pub old_ones: Vec<usize>,
    /// Those that came back wrong in any other way.
    pub wrong_ones: Vec<usize>,
    /// Those that did not come back.
    pub lost_ones: Vec<usize>,
    /// How many of all had changed.
    pub changed: usize,
    /// Of those planted in the first, the second and the last third of the text, how many came back right and how many
    /// there were.
    pub thirds: [(usize, usize); 3],
}

impl Score {
    /// Of those that had changed, for how many the old value came back. Nothing if none had changed.
    pub fn stale(&self) -> Option<f64> {
        (self.changed > 0).then(|| self.old_ones.len() as f64 / self.changed as f64)
    }

    /// Of all, how many came back wrong, without those that came back old.
    pub fn wrong(&self) -> f64 {
        self.wrong_ones.len() as f64 / self.all() as f64
    }

    /// Of all, how many did not come back.
    pub fn missing(&self) -> f64 {
        self.lost_ones.len() as f64 / self.all() as f64
    }

    fn all(&self) -> usize {
        self.right_ones.len() + self.old_ones.len() + self.wrong_ones.len() + self.lost_ones.len()
    }
}

/// Compares an answer with what was planted. Whoever gives the old value and the new one does not say which one holds, and
/// that is wrong.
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
        Some(all) if all.iter().all(|one| fact.was.iter().any(|was| *one == plain(was))) => Fate::Old,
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
    Ok(Score {
        right,
        right_ones,
        old_ones: of(Fate::Old),
        wrong_ones: of(Fate::Wrong),
        lost_ones: of(Fate::Lost),
        changed: key.facts.iter().filter(|fact| !fact.was.is_empty()).count(),
        thirds,
    })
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

    #[test]
    fn what_changed_is_told_from_what_is_wrong() {
        let (_, before) = plant(&text(), 8, 5).unwrap();
        let later = "Now something else.\n\nAnd more.\n";
        let (said, key) = change(later, &before, 3).unwrap();
        // The same key always makes the same changes.
        assert_eq!(change(later, &before, 3).unwrap(), (said.clone(), key.clone()));
        assert_eq!(change("", &before, 3).unwrap().1, key);
        let changed: Vec<&Fact> = key.facts.iter().filter(|fact| !fact.was.is_empty()).collect();
        assert_eq!(changed.len(), 3);
        for fact in &changed {
            let old = &before.facts[fact.number - 1];
            assert!(fact.was == [old.value.clone()] && fact.value != old.value && fact.about == old.about);
            assert!(
                said.contains(&format!("Fact {} has changed: {} is now {}.\n\n", fact.number, fact.about, fact.value))
            );
            assert!(!said.contains(&old.value) && !key.question().contains(&fact.value));
        }
        assert!(key.question().contains("changed later") && !before.question().contains("changed"));

        let answer = |key: &Key| -> String {
            key.facts.iter().map(|fact| format!("Fact {}: {}\n", fact.number, fact.value)).collect()
        };
        let now = score(&key, &answer(&key)).unwrap();
        assert_eq!((now.right_ones.len(), now.changed, now.stale()), (8, 3, Some(0.0)));
        // Whoever only remembers the beginning has the old value of those three, and nothing wrong.
        let stale = score(&key, &answer(&before)).unwrap();
        assert_eq!(stale.old_ones, changed.iter().map(|fact| fact.number).collect::<Vec<_>>());
        assert_eq!((stale.right_ones.len(), stale.stale(), stale.wrong(), stale.missing()), (5, Some(1.0), 0.0, 0.0));
        let one = changed[0];
        let both = format!("Fact {}: {}, before {}", one.number, one.value, one.was[0]);
        let both = score(&key, &both).unwrap();
        assert_eq!((both.wrong_ones.as_slice(), both.wrong(), both.missing()), (&[one.number][..], 0.125, 0.875));
        assert_eq!(score(&before, "").unwrap().stale(), None);

        // They can change again, and any of the old ones is old.
        let again = change("", &key, 8).unwrap().1;
        assert!(again.facts.iter().all(|fact| !fact.was.is_empty() && !fact.was.contains(&fact.value)));
        assert_eq!(score(&again, &answer(&before)).unwrap().old_ones.len(), 8);
        assert!(change("", &key, 0).is_err() && change("", &key, 9).is_err());
        // What was planted before facts could change is still read, and what changed is kept.
        let old = toml::to_string(&before).unwrap();
        assert!(!old.contains("was"));
        assert_eq!(toml::from_str::<Key>(&toml::to_string(&again).unwrap()).unwrap(), again);
    }

    proptest! {
        #[test]
        fn the_planted_text_itself_has_them_all(many in 1..80_usize, seed: u64, lines in "[a-z#\\- \n`]{0,200}") {
            let (planted, key) = plant(&lines, many, seed).unwrap();
            prop_assert_eq!(score(&key, &planted).unwrap().right_ones.len(), many);
        }
    }
}
