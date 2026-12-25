//! Two results side by side, without saying whose they are.
//!
//! Whoever knows which one is the new one sees it better than it is. So a reviewer gets numbered packets with a `one`
//! and a `two`, in an order that was drawn for each, and a sheet to fill. Which is which is in a key that stays with
//! whoever prepared it, and is only used when the sheet is full.
//!
//! Everybody judges by the same criteria, that were fixed before: those of the experiment, or [`CRITERIA`]. Reviews that
//! were prepared before there were criteria can still be opened, and say what they asked.

use crate::done::Of;
use crate::files;
use anyhow::{Context, Result, bail, ensure};
use lab_core::experiment::CRITERIA;
use lab_stats::{Bootstrap, Interval, Rng, wilson};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Results of the work can be larger than instructions.
const LARGEST: u64 = 64 << 20;

/// Which of the two in a packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Which {
    /// The first one.
    One,
    /// The second one.
    Two,
    /// Neither: they are as good.
    Same,
}

/// What a reviewer says about one packet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    /// The number of the packet.
    pub number: usize,
    /// Which one is better: `one`, `two` or `same`. Empty until somebody looks.
    #[serde(default)]
    pub better: String,
    /// Of which task it is, if the work came from a lab. Its `prompt.md` says what was asked.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub task: String,
    /// How good the first one is as a whole. Only sheets from before there were criteria can say it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score_one: Option<f64>,
    /// How good the second one is as a whole.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score_two: Option<f64>,
    /// Why.
    #[serde(default)]
    pub notes: String,
    /// How good each one is, by each criterion.
    #[serde(rename = "score", default)]
    pub scores: Vec<Score>,
}

/// How good the two of a packet are by one criterion, from 1 to 5. A zero is that nobody has said it yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Score {
    /// The criterion, as the experiment says it.
    pub criterion: String,
    /// The first one.
    pub one: f64,
    /// The second one.
    pub two: f64,
}

/// The fingerprint of some criteria. Reviews with the same one were judged by the same.
pub fn rubric(criteria: &[String]) -> String {
    lab_core::private::sha256(criteria.join("\n").as_bytes())
}

/// What a reviewer fills.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sheet {
    /// Which review it is of, so that nobody opens it with the key of another one.
    pub review: String,
    /// The fingerprint of the criteria: see [`rubric`]. Sheets from before there were any have none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub rubric: String,
    /// Who looked.
    #[serde(default)]
    pub reviewer: String,
    /// One for each packet.
    #[serde(rename = "packet")]
    pub packets: Vec<Row>,
}

/// Which is which.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Key {
    /// Which review it is of.
    pub review: String,
    /// What the order was drawn from.
    pub seed: u64,
    /// What the baseline is called.
    pub baseline: String,
    /// What the candidate is called.
    pub candidate: String,
    /// What everybody judges by. Keys from before there were criteria have none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub criteria: Vec<String>,
    /// Their fingerprint: see [`rubric`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub rubric: String,
    /// Results that were equal to the last byte. Nobody has to look at them, and they count as a draw.
    #[serde(default)]
    pub identical: Vec<String>,
    /// Of which runs the work is, if `collect` took it from a lab. Then the answer is kept there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<Of>,
    /// One for each packet.
    #[serde(rename = "packet", default)]
    pub packets: Vec<Hidden>,
}

impl Key {
    /// Whether it was made before there were criteria.
    fn is_old(&self) -> bool {
        self.criteria.is_empty() && self.rubric.is_empty()
    }
}

/// Which is which in one packet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hidden {
    /// The number of the packet.
    pub number: usize,
    /// What it is of: the name that both results had.
    pub name: String,
    /// Which one is of the candidate.
    pub candidate: Which,
}

/// One result, whole: its files by their name inside of it. A single file has no name, only its ending.
type Work = BTreeMap<PathBuf, Vec<u8>>;

/// The two results of the same thing, with the name that both had.
type Pair = (String, [Work; 2]);

/// An arm for a review: its name, and the folder with a file or a folder for each result.
#[derive(Debug, Clone, Copy)]
pub struct Side<'a> {
    /// The name that nobody may see.
    pub name: &'a str,
    /// Where its results are.
    pub folder: &'a Path,
}

fn works(folder: &Path) -> Result<BTreeMap<String, Work>> {
    let mut works = BTreeMap::<String, Work>::new();
    let mut bytes = 0;
    for path in files::all_in(folder)? {
        let mut parts = path.components();
        let first = parts.next().context("a file without a name")?;
        let rest = parts.as_path().to_owned();
        let name = first.as_os_str().to_string_lossy().into_owned();
        // The ending says how to open it. The name would say what it is of, and that is in the packet for both.
        let inside = if rest.as_os_str().is_empty() {
            PathBuf::from(path.extension().map_or(String::new(), |ending| format!(".{}", ending.to_string_lossy())))
        } else {
            rest
        };
        let content = files::read(&folder.join(&path), LARGEST)?;
        bytes += content.len() as u64;
        ensure!(bytes <= 16 * LARGEST, "{} has too much to put in packets", folder.display());
        works.entry(name).or_default().insert(inside, content);
    }
    Ok(works)
}

/// What was prepared, and what whoever prepared it has to know.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Prepared {
    /// Which review it is.
    pub review: String,
    /// How many packets there are.
    pub packets: usize,
    /// How many were equal, and have none.
    pub identical: usize,
    /// Signs that could say whose a result is.
    pub warnings: Vec<String>,
}

/// Writes the packets and the sheet in `out`, and which is which in `key`, which has to be somewhere else.
pub fn prepare(baseline: Side, candidate: Side, out: &Path, key: &Path, seed: u64) -> Result<Prepared> {
    ensure!(!baseline.name.is_empty() && baseline.name != candidate.name, "the two arms need different names");
    let [had, mut has] = [works(baseline.folder)?, works(candidate.folder)?];
    let only: Vec<_> = had
        .keys()
        .filter(|name| !has.contains_key(*name))
        .chain(has.keys().filter(|name| !had.contains_key(*name)))
        .cloned()
        .collect();
    if !only.is_empty() {
        // Leaving them out in silence would hide those where an arm did not deliver anything.
        bail!("only one arm has these, and a review needs both: {}", only.join(", "));
    }
    ensure!(!had.is_empty(), "there is nothing in {}", baseline.folder.display());
    let mut of = Of::beside(baseline.folder, candidate.folder)?;
    if let Some(of) = &mut of {
        ensure!(
            of.arms == [baseline.name, candidate.name],
            "this is the work of `{}` and `{}`, and somebody says that it is of `{}` and `{}`",
            of.arms[0],
            of.arms[1],
            baseline.name,
            candidate.name
        );
        of.runs.retain(|name, _| had.contains_key(name));
    }

    let mut identical = Vec::new();
    let mut pairs: Vec<Pair> = Vec::new();
    for (name, one) in had {
        let other = has.remove(&name).unwrap_or_default();
        if one == other { identical.push(name) } else { pairs.push((name, [one, other])) }
    }
    let mut rng = Rng::new(seed);
    rng.shuffle(&mut pairs);
    // Half of the packets have the candidate first, so that whoever likes the first one more favours nobody.
    let mut first: Vec<bool> = (0..pairs.len()).map(|place| place % 2 == 0).collect();
    if rng.below(2) == 1 {
        first.iter_mut().for_each(|one| *one = !*one);
    }
    rng.shuffle(&mut first);

    let mut warnings = Vec::new();
    let mut hidden = Vec::new();
    let criteria = of.as_ref().map(|of| of.criteria.clone()).filter(|criteria| !criteria.is_empty());
    let criteria = criteria.unwrap_or_else(|| CRITERIA.map(str::to_owned).into());
    let rubric = rubric(&criteria);
    // The same work by other criteria is another review.
    let mut fingerprint = rubric.clone();
    files::fresh_folder(out)?;
    let place = out.canonicalize().with_context(|| out.display().to_string())?;
    let beside = key.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(beside).with_context(|| beside.display().to_string())?;
    ensure!(!beside.canonicalize()?.starts_with(&place), "the key cannot be in the folder that the reviewer gets");
    ensure!(!key.exists(), "{} is there already, and nothing is written over", key.display());

    for (number, ((name, works), candidate_first)) in pairs.iter().zip(&first).enumerate() {
        let number = number + 1;
        let order = if *candidate_first { [1, 0] } else { [0, 1] };
        for (which, side) in ["one", "two"].iter().zip(order) {
            for (inside, content) in &works[side] {
                let single = !inside.as_os_str().is_empty()
                    && inside.to_string_lossy().starts_with('.')
                    && works[side].len() == 1
                    && inside.components().count() == 1;
                let folder = out.join(format!("packets/{number:03}"));
                let path = if single || inside.as_os_str().is_empty() {
                    folder.join(format!("{which}{}", inside.display()))
                } else {
                    folder.join(which).join(inside)
                };
                files::write_new(&path, content)?;
                fingerprint += &lab_core::private::sha256(content);
                for arm in [baseline.name, candidate.name] {
                    // A name like `A` is in every text.
                    if arm.len() > 2 && contains(content, arm) {
                        warnings
                            .push(format!("a file of packet {number:03} says `{arm}`, and that could say whose it is"));
                    }
                }
            }
        }
        let candidate = if *candidate_first { Which::One } else { Which::Two };
        hidden.push(Hidden { number, name: name.clone(), candidate });
    }
    warnings.sort();
    warnings.dedup();

    let review = lab_core::private::sha256(fingerprint.as_bytes())[..12].to_owned();
    let score = |criterion: &String| Score { criterion: criterion.clone(), one: 0.0, two: 0.0 };
    let task = |name: &String| of.as_ref().and_then(|of| of.tasks.get(name)).map(ToString::to_string);
    let row = |hidden: &Hidden| Row {
        number: hidden.number,
        better: String::new(),
        task: task(&hidden.name).unwrap_or_default(),
        score_one: None,
        score_two: None,
        notes: String::new(),
        scores: criteria.iter().map(score).collect(),
    };
    let sheet = Sheet {
        review: review.clone(),
        rubric: rubric.clone(),
        reviewer: String::new(),
        packets: hidden.iter().map(row).collect(),
    };
    let help = "# For each packet look at `one` and `two` in its folder, and write which one is better:\n\
                #   better = \"one\", \"two\" or \"same\"\n\
                # Then say how good each one is by each criterion, from 1 (bad) to 5 (good): one = 4, two = 2.5\n\
                # Do not change the criteria: everybody judges by the same ones.\n\
                # Nobody but whoever prepared this knows which is which. Do not ask until you have finished.\n\n";
    files::write_new(&out.join("sheet.toml"), format!("{help}{}", toml::to_string(&sheet)?).as_bytes())?;
    let made = Prepared { review: review.clone(), packets: pairs.len(), identical: identical.len(), warnings };
    let secret = Key {
        review,
        seed,
        baseline: baseline.name.to_owned(),
        candidate: candidate.name.to_owned(),
        criteria,
        rubric,
        identical,
        of,
        packets: hidden,
    };
    let mut file = lab_core::private::private_file(key).with_context(|| key.display().to_string())?;
    std::io::Write::write_all(&mut file, toml::to_string(&secret)?.as_bytes())?;
    Ok(made)
}

fn contains(content: &[u8], word: &str) -> bool {
    content.windows(word.len()).any(|here| here.eq_ignore_ascii_case(word.as_bytes()))
}

/// What the reviewers preferred, once everybody knows whose each one was.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Opened {
    /// The names, first the baseline.
    pub arms: [String; 2],
    /// How many packets went to the candidate, to the baseline and to nobody. Those that were identical are with the
    /// last ones.
    pub candidate_better: usize,
    /// How many went to the baseline.
    pub baseline_better: usize,
    /// How many went to nobody.
    pub draws: usize,
    /// How often the candidate was the better one, when one of them was. Over a half it wins. Nothing if there was
    /// never a better one.
    pub preferred: Option<Interval>,
    /// What came out by each criterion. Reviews from before there were criteria have none.
    #[serde(default)]
    pub criteria: Vec<Judged>,
    /// How much higher the scores of the candidate are as a whole. Only reviews from before there were criteria say it,
    /// if somebody gave them for two packets or more.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub score_difference: Option<Interval>,
    /// Why it does not count for an experiment that wants a review, if that is so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub does_not_count: Option<String>,
    /// How often the first one of a packet was the better one. Far from a half, the reviewers look at the place and not
    /// at the work.
    pub first_preferred: Option<Interval>,
    /// Of the packets that several reviewers looked at, how many had all of them agree.
    pub agreed: Option<(usize, usize)>,
    /// Task by task, with what most reviewers said.
    pub packets: Vec<(String, Which)>,
    /// The same packets: by each criterion, the score of the baseline and the one of the candidate.
    #[serde(default)]
    pub scores: Vec<Vec<[f64; 2]>>,
}

/// What came out by one criterion. The scores are from 1 to 5, and those that were identical have none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Judged {
    /// The criterion.
    pub criterion: String,
    /// The mean of the baseline.
    pub baseline: f64,
    /// The mean of the candidate.
    pub candidate: f64,
    /// How much higher the candidate is, if there are two packets or more.
    pub difference: Option<Interval>,
}

impl Judged {
    /// The word of the criterion, without what it means.
    pub fn word(&self) -> &str {
        self.criterion.split(':').next().unwrap_or_default().trim()
    }
}

/// Puts full sheets and their key together. Each packet counts once, with what most reviewers said of it.
pub fn open(key: &Key, sheets: &[Sheet], confidence: f64) -> Result<Opened> {
    ensure!(!sheets.is_empty(), "there is no sheet");
    ensure!(confidence > 0.0 && confidence < 1.0, "the confidence goes from 0 to 1");
    let mut votes: Vec<Vec<Which>> = vec![Vec::new(); key.packets.len()];
    // By packet, by reviewer and by criterion: the baseline and the candidate.
    let mut scores: Vec<Vec<Vec<[f64; 2]>>> = vec![Vec::new(); key.packets.len()];
    // How much higher the candidate is as a whole, as sheets said it before there were criteria.
    let mut whole: Vec<Vec<f64>> = vec![Vec::new(); key.packets.len()];
    ensure!(
        key.is_old() || rubric(&key.criteria) == key.rubric,
        "the criteria of this key were changed after it was made"
    );
    for sheet in sheets {
        let whose = if sheet.reviewer.is_empty() { "a sheet" } else { &sheet.reviewer };
        ensure!(sheet.rubric == key.rubric, "{whose} was filled in by other criteria than those of this review");
        ensure!(sheet.review == key.review, "{whose} is of the review {}, and the key of {}", sheet.review, key.review);
        let mut empty = Vec::new();
        for (place, hidden) in key.packets.iter().enumerate() {
            let mut rows = sheet.packets.iter().filter(|row| row.number == hidden.number);
            let row = rows.next().with_context(|| format!("{whose} has no packet {:03}", hidden.number))?;
            ensure!(rows.next().is_none(), "{whose} has packet {:03} twice", hidden.number);
            let vote = match row.better.trim().to_lowercase().as_str() {
                "one" | "1" => Which::One,
                "two" | "2" => Which::Two,
                "same" => Which::Same,
                "" => {
                    empty.push(format!("{:03}", hidden.number));
                    continue;
                }
                other => bail!("{whose} says `{other}` of packet {:03}: it is one, two or same", hidden.number),
            };
            ensure!(
                row.scores.iter().map(|score| &score.criterion).eq(&key.criteria),
                "{whose} has other criteria in packet {:03} than those of this review",
                hidden.number
            );
            if let (Some(one), Some(two)) = (row.score_one, row.score_two) {
                ensure!(key.is_old(), "{whose} has scores that say no criterion in packet {:03}", hidden.number);
                let good = [one, two].iter().all(|score| (1.0..=5.0).contains(score));
                ensure!(good, "scores go from 1 to 5: packet {:03}", hidden.number);
                whole[place].push(if hidden.candidate == Which::One { one - two } else { two - one });
            }
            let mut said = Vec::new();
            for Score { criterion, one, two } in &row.scores {
                if [one, two].contains(&&0.0) {
                    empty.push(format!("{:03} ({criterion})", hidden.number));
                    continue;
                }
                let good = [one, two].iter().all(|score| (1.0..=5.0).contains(*score));
                ensure!(good, "scores go from 1 to 5: packet {:03}", hidden.number);
                said.push(if hidden.candidate == Which::One { [*two, *one] } else { [*one, *two] });
            }
            votes[place].push(vote);
            scores[place].push(said);
        }
        // Once somebody knows which is which, what is left would not be blind any more.
        ensure!(empty.is_empty(), "{whose} is not full, and nothing is opened until it is: {}", empty.join(", "));
    }

    let count = |some: &[Which], which| some.iter().filter(|one| **one == which).count();
    let most = |some: &[Which]| match count(some, Which::One).cmp(&count(some, Which::Two)) {
        std::cmp::Ordering::Greater => Which::One,
        std::cmp::Ordering::Less => Which::Two,
        std::cmp::Ordering::Equal => Which::Same,
    };
    let decided: Vec<Which> = votes.iter().map(|votes| most(votes)).collect();
    let wins = key.packets.iter().zip(&decided).filter(|(hidden, which)| hidden.candidate == **which).count();
    let decisive = decided.iter().filter(|which| **which != Which::Same).count();
    let mean = |all: &mut dyn Iterator<Item = f64>| lab_stats::describe::mean(&all.collect::<Vec<_>>());
    // Each packet counts once here too, with the mean of its reviewers.
    let scores: Vec<Vec<[f64; 2]>> = scores
        .iter()
        .map(|each| {
            let of = |at: usize| [0, 1].map(|side| mean(&mut each.iter().map(|said| said[at][side])));
            (0..key.criteria.len()).map(of).collect()
        })
        .collect();
    let bootstrap = Bootstrap { confidence, seed: key.seed, ..Bootstrap::default() };
    let judged = |(at, criterion): (usize, &String)| Judged {
        criterion: criterion.clone(),
        baseline: mean(&mut scores.iter().map(|packet| packet[at][0])),
        candidate: mean(&mut scores.iter().map(|packet| packet[at][1])),
        difference: bootstrap.bca(scores.len(), |chosen| {
            let higher = |&one: &usize| scores[one][at][1] - scores[one][at][0];
            Some(chosen.iter().map(higher).sum::<f64>() / chosen.len() as f64)
        }),
    };
    let whole: Vec<f64> =
        whole.iter().filter(|some| !some.is_empty()).map(|some| mean(&mut some.iter().copied())).collect();
    let score_difference = bootstrap
        .bca(whole.len(), |chosen| Some(chosen.iter().map(|&one| whole[one]).sum::<f64>() / chosen.len() as f64));
    let does_not_count = (key.is_old() && key.of.is_some()).then(|| {
        "it was prepared before reviewers judged by criteria, so it says who is preferred and nothing by any criterion. An \
         experiment that wants a review needs a new one: begin with `cc-prompt review collect`"
            .to_owned()
    });
    // If all of them were identical, nobody judged anything.
    let criteria = key.criteria.iter().enumerate().filter(|_| !scores.is_empty()).map(judged).collect();
    let several = votes.iter().filter(|votes| votes.len() > 1);
    let agree = several.clone().filter(|votes| votes.iter().all(|vote| *vote == votes[0])).count();
    Ok(Opened {
        arms: [key.baseline.clone(), key.candidate.clone()],
        candidate_better: wins,
        baseline_better: decisive - wins,
        draws: decided.len() - decisive + key.identical.len(),
        preferred: wilson(wins as u64, decisive as u64, confidence),
        criteria,
        score_difference,
        does_not_count,
        first_preferred: wilson(count(&decided, Which::One) as u64, decisive as u64, confidence),
        agreed: (several.clone().count() > 0).then(|| (agree, several.count())),
        packets: key.packets.iter().zip(decided).map(|(hidden, which)| (hidden.name.clone(), which)).collect(),
        scores,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Home {
        folder: tempfile::TempDir,
    }

    impl Home {
        /// So many tasks where the candidate writes `good` and the baseline `bad`, one that is equal, and one that is a
        /// folder.
        fn new(tasks: usize) -> Self {
            let home = Self { folder: tempfile::tempdir().unwrap() };
            for (arm, text) in [("a", "bad"), ("c", "good")] {
                for task in 0..tasks {
                    files::write_new(&home.at(&format!("{arm}/EP-{task:02}.md")), format!("{text} {task}").as_bytes())
                        .unwrap();
                }
                files::write_new(&home.at(&format!("{arm}/equal.md")), b"x").unwrap();
                files::write_new(&home.at(&format!("{arm}/tree/src/main.rs")), text.as_bytes()).unwrap();
                files::write_new(&home.at(&format!("{arm}/tree/README.md")), b"x").unwrap();
            }
            home
        }

        fn at(&self, name: &str) -> PathBuf {
            self.folder.path().join(name)
        }

        fn prepare(&self, out: &str, key: &str, seed: u64) -> Result<Prepared> {
            let (a, c) = (self.at("a"), self.at("c"));
            let baseline = Side { name: "minimal", folder: &a };
            let candidate = Side { name: "proposal", folder: &c };
            prepare(baseline, candidate, &self.at(out), &self.at(key), seed)
        }

        fn key(&self, name: &str) -> Key {
            lab_core::read_toml(&self.at(name)).unwrap()
        }

        fn sheet(&self, out: &str) -> Sheet {
            lab_core::read_toml(&self.at(out).join("sheet.toml")).unwrap()
        }

        /// Fills the sheet by looking at the packets, as a reviewer who likes what is good.
        fn fill(&self, out: &str) -> Sheet {
            let mut sheet = self.sheet(out);
            for row in &mut sheet.packets {
                let one = self.at(out).join(format!("packets/{:03}/one", row.number));
                let path = if one.is_dir() { one.join("src/main.rs") } else { one.with_extension("md") };
                let good = std::fs::read_to_string(path).unwrap().starts_with("good");
                row.better = if good { "one" } else { "two" }.to_owned();
                // By the last criterion both are the same.
                let last = row.scores.len() - 1;
                for score in &mut row.scores[..last] {
                    (score.one, score.two) = if good { (4.0, 2.0) } else { (2.0, 4.0) };
                }
                (row.scores[last].one, row.scores[last].two) = (3.0, 3.0);
            }
            sheet
        }
    }

    #[test]
    fn who_prefers_the_good_one_prefers_the_candidate() {
        let home = Home::new(20);
        let made = home.prepare("out", "private/key.toml", 5).unwrap();
        assert_eq!((made.packets, made.identical, made.warnings.len()), (21, 1, 0));
        let opened = open(&home.key("private/key.toml"), &[home.fill("out")], 0.95).unwrap();
        assert_eq!((opened.candidate_better, opened.baseline_better, opened.draws), (21, 0, 1));
        assert!(opened.preferred.unwrap().low > 0.8);
        let scores = |one: &Judged| (one.baseline, one.candidate, one.difference.unwrap().estimate);
        assert_eq!(
            opened.criteria.iter().map(Judged::word).collect::<Vec<_>>(),
            ["correct", "complete", "clear", "no more"]
        );
        assert_eq!(opened.criteria.iter().map(scores).collect::<Vec<_>>()[2..], [(2.0, 4.0, 2.0), (3.0, 3.0, 0.0)]);
        // The place was drawn: half of the time each.
        assert!((opened.first_preferred.unwrap().estimate - 0.5).abs() < 0.03);
        assert_eq!(opened.agreed, None);
    }

    #[test]
    fn nothing_that_the_reviewer_gets_says_whose_it_is() {
        use std::os::unix::fs::PermissionsExt;
        let home = Home::new(6);
        home.prepare("out", "key.toml", 5).unwrap();
        for path in files::all_in(&home.at("out")).unwrap() {
            let name = path.to_string_lossy().into_owned();
            let text = std::fs::read_to_string(home.at("out").join(&path)).unwrap();
            for sign in ["minimal", "proposal", "EP-", "seed", "candidate"] {
                assert!(!name.contains(sign) && !text.contains(sign), "{name} says {sign}");
            }
        }
        assert_eq!(std::fs::metadata(home.at("key.toml")).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(home.prepare("other", "other/key.toml", 5).unwrap_err().to_string().contains("cannot be in"));
        // The same seed gives the same packets, and another one gives others.
        home.prepare("again", "again.toml", 5).unwrap();
        home.prepare("different", "different.toml", 6).unwrap();
        assert_eq!(home.key("again.toml"), home.key("key.toml"));
        assert_ne!(home.key("different.toml").packets, home.key("key.toml").packets);
    }

    #[test]
    fn a_result_that_says_whose_it_is_is_said() {
        let home = Home::new(2);
        std::fs::write(home.at("c/EP-00.md"), "Made with the Proposal.").unwrap();
        let made = home.prepare("out", "key.toml", 1).unwrap();
        assert_eq!(made.warnings.len(), 1);
        assert!(made.warnings[0].contains("`proposal`"));
    }

    #[test]
    fn what_one_arm_did_not_deliver_is_not_left_out_in_silence() {
        let home = Home::new(2);
        std::fs::remove_file(home.at("c/EP-01.md")).unwrap();
        assert!(home.prepare("out", "key.toml", 1).unwrap_err().to_string().contains("EP-01.md"));
        assert!(!home.at("out").exists());
    }

    #[test]
    fn nothing_opens_until_the_sheet_is_full() {
        let home = Home::new(3);
        home.prepare("out", "key.toml", 1).unwrap();
        let key = home.key("key.toml");
        let full = home.fill("out");
        let mut sheet = full.clone();
        sheet.packets[1].better.clear();
        assert!(open(&key, &[sheet.clone()], 0.95).unwrap_err().to_string().contains("not full"));
        let mut unsaid = full.clone();
        unsaid.packets[1].scores[2].two = 0.0;
        assert!(open(&key, &[unsaid.clone()], 0.95).unwrap_err().to_string().contains("002 (clear"));
        unsaid.packets[1].scores[2].two = 6.0;
        assert!(open(&key, &[unsaid], 0.95).unwrap_err().to_string().contains("from 1 to 5"));
        sheet.packets[1].better = "left".into();
        assert!(open(&key, &[sheet], 0.95).is_err());
        let other = Sheet { review: "another".into(), ..full.clone() };
        assert!(open(&key, &[other], 0.95).is_err());
        let missing = Sheet { packets: full.packets[1..].to_vec(), ..full };
        assert!(open(&key, &[missing], 0.95).is_err());
        assert!(open(&key, &[], 0.95).is_err());
    }

    #[test]
    fn a_sheet_by_other_criteria_is_refused() {
        let home = Home::new(3);
        home.prepare("out", "key.toml", 1).unwrap();
        let (key, full) = (home.key("key.toml"), home.fill("out"));
        let refused = |key: &Key, sheet: Sheet| open(key, &[sheet], 0.95).unwrap_err().to_string();
        let other = Sheet { rubric: rubric(&["short".into()]), ..full.clone() };
        assert!(refused(&key, other).contains("by other criteria"));
        let mut changed = full.clone();
        changed.packets[0].scores[0].criterion = "short".into();
        assert!(refused(&key, changed).contains("other criteria in packet 001"));
        let mut looser = key.clone();
        looser.criteria.pop();
        assert!(refused(&looser, full.clone()).contains("changed after it was made"));
        assert!(open(&key, &[full], 0.95).is_ok());
    }

    #[test]
    fn several_reviewers_count_once_for_each_packet() {
        let home = Home::new(9);
        home.prepare("out", "key.toml", 1).unwrap();
        let good = home.fill("out");
        let mut stubborn = good.clone();
        for row in &mut stubborn.packets {
            row.better = "one".into();
        }
        let opened = open(&home.key("key.toml"), &[good.clone(), good, stubborn], 0.95).unwrap();
        assert_eq!((opened.candidate_better, opened.agreed), (10, Some((5, 10))));
    }
}
