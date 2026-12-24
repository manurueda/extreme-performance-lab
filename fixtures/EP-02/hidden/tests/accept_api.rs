//! Whoever used 1.6.2 finds the same.

mod accept_common;

use accept_common::{Dice, Narrow, Pieces, supervise};
use rowpipe::{
    Aggregate, Condition, Error, Formula, Order, Pipeline, Stage, Table, contains, difference, greater, is, joined,
    less, product, sum,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[test]
fn supervised() {
    supervise();
}

/// What can be asked of a pipeline, as data, to ask it of two versions.
#[derive(Debug, Clone)]
enum Ask {
    Greater(String, f64),
    Either(String, String, String),
    Neither(String, String),
    Select(Vec<String>),
    Rename(String, String),
    Derive(String, usize, String, String),
    Distinct(Vec<String>),
    Sort(String, bool),
    Group(Vec<String>, Vec<(usize, String)>),
    Limit(usize),
    Reverse,
}

macro_rules! version {
    ($name:ident, $library:ident) => {
        mod $name {
            use super::Ask;
            use $library::{Aggregate, Error, Order, Pipeline, Stage, Table};

            struct Reverse;
            impl Stage for Reverse {
                fn name(&self) -> String {
                    "reverse".to_owned()
                }
                fn apply(&self, table: Table) -> Result<Table, Error> {
                    if table.rows().len() == 5 {
                        return Err(Error::Stage { name: self.name(), reason: "five".to_owned() });
                    }
                    Table::new(table.header().to_vec(), table.rows().iter().rev().cloned().collect())
                }
            }

            pub fn pipeline(asks: &[Ask]) -> Pipeline {
                fn all(names: &[String]) -> Vec<&str> {
                    names.iter().map(String::as_str).collect()
                }
                asks.iter().fold(Pipeline::new(), |pipeline, ask| match ask {
                    Ask::Greater(column, than) => pipeline.filter($library::greater(column, *than)),
                    Ask::Either(a, value, b) => pipeline.filter($library::is(a, value).or($library::less(b, 3.0))),
                    Ask::Neither(a, b) => {
                        let both = $library::contains(a, "1").and($library::greater(b, 0.0));
                        pipeline.filter(both.negate())
                    }
                    Ask::Select(columns) => pipeline.select(&all(columns)),
                    Ask::Rename(from, to) => pipeline.rename(from, to),
                    Ask::Derive(name, how, a, b) => pipeline.derive(
                        name,
                        match how {
                            0 => $library::sum(a, b),
                            1 => $library::difference(a, b),
                            2 => $library::product(a, b),
                            _ => $library::joined(a, ",", b),
                        },
                    ),
                    Ask::Distinct(columns) => pipeline.distinct(&all(columns)),
                    Ask::Sort(column, up) => {
                        pipeline.sort_by(column, if *up { Order::Ascending } else { Order::Descending })
                    }
                    Ask::Group(by, aggregates) => {
                        let aggregates: Vec<_> = aggregates
                            .iter()
                            .map(|(what, column)| match what {
                                0 => Aggregate::Count,
                                1 => Aggregate::Sum(column.clone()),
                                2 => Aggregate::Min(column.clone()),
                                _ => Aggregate::Max(column.clone()),
                            })
                            .collect();
                        pipeline.group(&all(by), &aggregates)
                    }
                    Ask::Limit(rows) => pipeline.limit(*rows),
                    Ask::Reverse => pipeline.stage(Reverse),
                })
            }
        }
    };
}

version!(before, rowpipe_old);
version!(now, rowpipe);

const COLUMNS: [&str; 5] = ["a", "b", "c", "d", "sum_b"];

fn text(dice: &mut Dice) -> String {
    let mut text = String::from("a,b,c");
    // Most tables are only numbers in `a` and `b`, so that not everything ends in an error.
    let clean = dice.below(4) > 0;
    for _ in 0..dice.below(12) {
        text.push_str(dice.one_of(&["\n", "\r\n", "\n", "\n\n"]));
        for column in 0..3 {
            if column > 0 {
                text.push(',');
            }
            text.push_str(if clean && column < 2 {
                dice.one_of(&["1", "2", "0.5", " 3", "-7", "\"11\"", "1e2"])
            } else {
                dice.one_of(&["1", "", "x", "ñu", "\"q\"\"q\"", "\"1\r\n,\"", "NaN", "a\"b", "10", "9", "z\rz"])
            });
        }
    }
    text.push_str(
        dice.one_of(&["", "\n", "\r\n", "\n1", "\n1,2,\"3", "\n\"1\"2,3,4\n", "\n1,2,\r", "\n,,"])
            .repeat(dice.below(5) / 2)
            .as_str(),
    );
    text
}

fn asks(dice: &mut Dice) -> Vec<Ask> {
    // Seldom a column that is not there: those errors are the simple ones.
    let column = |dice: &mut Dice| {
        let most = if dice.below(8) == 0 { 5 } else { 3 };
        COLUMNS[dice.below(most)].to_owned()
    };
    let columns = |dice: &mut Dice| (0..=dice.below(3)).map(|_| column(dice)).collect();
    (0..dice.below(6))
        .map(|_| match dice.below(12) {
            0 => Ask::Greater(column(dice), 0.0),
            1 => Ask::Either(column(dice), "1".to_owned(), column(dice)),
            2 => Ask::Neither(column(dice), column(dice)),
            3 => Ask::Select(["a", "b", "c"][dice.below(2)..].iter().rev().map(|&name| name.to_owned()).collect()),
            4 => Ask::Rename(column(dice), dice.one_of(&["d", "e", "a"]).to_owned()),
            5 | 6 => Ask::Derive(dice.one_of(&["d", "e", "f"]).to_owned(), dice.below(4), column(dice), column(dice)),
            7 => Ask::Distinct(columns(dice)),
            8 => Ask::Sort(column(dice), dice.below(2) == 0),
            9 => Ask::Group(columns(dice), (0..dice.below(3)).map(|_| (dice.below(4), column(dice))).collect()),
            10 => Ask::Limit(dice.below(6)),
            _ => Ask::Reverse,
        })
        .collect()
}

/// Many tables and many pipelines: the version of before, `run` and `run_stream` say the same.
#[test]
#[ignore = "supervised"]
fn the_same_as_before_for_many_pipelines() {
    let mut dice = Dice(20_260_301);
    let (mut good, mut bad, mut rows) = (0, 0, 0);
    for case in 0..6_000 {
        let text = text(&mut dice);
        let asks = asks(&mut dice);
        let what = || format!("case {case}: {asks:?} of {text:?}");
        let (old, new) = (rowpipe_old::Table::parse(&text), Table::parse(&text));
        let (before, now) = (before::pipeline(&asks), now::pipeline(&asks));
        assert_eq!(before.explain(), now.explain());

        let expected = old.as_ref().map(|table| before.run(table).map(|table| table.to_csv()));
        let found = new.as_ref().map(|table| now.run(table).map(|table| table.to_csv()));
        // Two versions of the same type, so they are compared as they are written.
        assert_eq!(format!("{expected:?}"), format!("{found:?}"), "{}", what());
        if let Ok(table) = &new {
            assert_eq!(table.to_csv(), old.as_ref().unwrap().to_csv(), "{}", what());
        }

        let mut out = Narrow::default();
        let input = Pieces { bytes: text.as_bytes(), most: 1 + case % 40, dice: Dice(case as u64) };
        let streamed = now.run_stream(input, &mut out);
        match expected {
            Ok(Ok(expected)) => {
                let summary = streamed.unwrap_or_else(|error| panic!("{error:?} in {}", what()));
                assert_eq!(String::from_utf8(out.0).unwrap(), expected, "{}", what());
                let lines = rowpipe_old::Table::parse(&expected).unwrap().rows().len();
                assert_eq!(summary.rows_out, lines as u64, "{}", what());
                good += 1;
                rows += lines;
            }
            // With a limit it may never come to the mistake.
            _ if asks.iter().any(|ask| matches!(ask, Ask::Limit(_))) => {}
            _ => {
                assert!(streamed.is_err(), "{}", what());
                bad += 1;
            }
        }
    }
    assert!(good > 1_000 && bad > 300 && rows > 1_000, "{good} good, {bad} bad, {rows} rows: this says little");
}

#[test]
#[ignore = "supervised"]
fn the_first_stage_that_fails_says_the_error() {
    let table = Table::parse("a,b,c\n1,1,x\n2,y,1\nz,1,1\n").unwrap();
    let bad = |column: &str, value: &str| Err(Error::NotANumber { column: column.into(), value: value.into() });
    let filter = |column| Pipeline::new().filter(greater(column, 0.0));
    assert_eq!(filter("a").filter(greater("b", 0.0)).filter(greater("c", 0.0)).run(&table), bad("a", "z"));
    assert_eq!(filter("b").limit(1).run(&table), bad("b", "y"));
    assert_eq!(filter("b").limit(0).select(&["nobody"]).run(&table), bad("b", "y"));
    assert_eq!(filter("b").sort_by("a", Order::Ascending).filter(greater("c", 0.0)).run(&table), bad("b", "y"));
    assert_eq!(Pipeline::new().limit(1).filter(greater("b", 0.0)).run(&table).unwrap().rows().len(), 1);
    let group = Pipeline::new().group(&["c"], &[Aggregate::Sum("a".into())]).select(&["nobody"]);
    assert_eq!(group.run(&table), bad("a", "z"));
}

/// Counts how often it is called, and with how many rows.
struct Count(Arc<AtomicUsize>, Arc<AtomicUsize>);

impl Stage for Count {
    fn name(&self) -> String {
        "count".into()
    }
    fn apply(&self, table: Table) -> Result<Table, Error> {
        self.0.fetch_add(1, Ordering::SeqCst);
        self.1.fetch_add(table.rows().len(), Ordering::SeqCst);
        // It gives another table altogether.
        Table::new(vec!["rows".into()], vec![vec![table.rows().len().to_string()], vec!["end".into()]])
    }
}

#[test]
#[ignore = "supervised"]
fn stages_of_others_get_the_whole_table_once() {
    let text = "a,b\n1,x\n2,y\n3,z\n";
    let table = Table::parse(text).unwrap();
    let counters = || (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let said = |(calls, rows): &(Arc<AtomicUsize>, Arc<AtomicUsize>)| {
        (calls.swap(0, Ordering::SeqCst), rows.swap(0, Ordering::SeqCst))
    };

    let count = counters();
    let pipeline = Pipeline::new()
        .filter(greater("a", 1.0))
        .stage(Count(count.0.clone(), count.1.clone()))
        .derive("twice", joined("rows", "+", "rows"))
        .limit(1);
    let expected = "rows,twice\n2,2+2\n";
    assert_eq!(pipeline.run(&table).unwrap().to_csv(), expected);
    assert_eq!(said(&count), (1, 2));
    let mut out = Vec::new();
    let summary = pipeline.run_stream(text.as_bytes(), &mut out).unwrap();
    assert_eq!((String::from_utf8(out).unwrap().as_str(), summary.rows_in, summary.rows_out), (expected, 3, 1));
    assert_eq!(said(&count), (1, 2));

    // Nobody calls it if something before it went wrong, and a limit after it does not take rows away from it.
    let count = counters();
    let after = Pipeline::new().filter(greater("b", 1.0)).stage(Count(count.0.clone(), count.1.clone()));
    assert!(after.run(&table).is_err() && after.run_stream(text.as_bytes(), std::io::sink()).is_err());
    assert!(
        Pipeline::new()
            .stage(Count(count.0.clone(), count.1.clone()))
            .run_stream(&b"a\n1\n1,2"[..], std::io::sink())
            .is_err()
    );
    assert_eq!(said(&count), (0, 0));
    let before = Pipeline::new().stage(Count(count.0.clone(), count.1.clone())).limit(0);
    assert_eq!(before.run(&table).unwrap().to_csv(), "rows\n");
    assert_eq!(said(&count), (1, 3));
    let mut out = Vec::new();
    before.run_stream(text.as_bytes(), &mut out).unwrap();
    assert_eq!((out.as_slice(), said(&count)), (&b"rows\n"[..], (1, 3)));
}

#[test]
#[ignore = "supervised"]
fn one_pipeline_in_several_threads() {
    let pipeline = Pipeline::new()
        .distinct(&["a"])
        .derive("c", sum("a", "a"))
        .group(&["b"], &[Aggregate::Count, Aggregate::Sum("c".into())])
        .limit(3);
    std::thread::scope(|scope| {
        for thread in 0..8 {
            let pipeline = &pipeline;
            scope.spawn(move || {
                let mut text = String::from("a,b\n");
                (0..500).for_each(|row| text.push_str(&format!("{},{thread}\n", row % (100 + thread))));
                let distinct = 100 + thread;
                let expected = format!("b,count,sum_c\n{thread},{distinct},{}\n", distinct * (distinct - 1));
                for _ in 0..5 {
                    assert_eq!(pipeline.run(&Table::parse(&text).unwrap()).unwrap().to_csv(), expected);
                    let mut out = Vec::new();
                    pipeline.run_stream(text.as_bytes(), &mut out).unwrap();
                    assert_eq!(String::from_utf8(out).unwrap(), expected);
                }
            });
        }
    });
}

/// It says nothing when it runs. It is that all of this still compiles.
#[test]
#[ignore = "supervised"]
fn everything_public_is_there() {
    fn everywhere<T: Send + Sync>() {}
    everywhere::<Pipeline>();
    everywhere::<Table>();
    everywhere::<Error>();
    fn is_an_error<T: std::error::Error + Clone + PartialEq + Eq + 'static>() {}
    is_an_error::<Error>();
    let conditions: [Condition; 4] = [
        Condition::Is { column: "a".into(), value: "b".into() },
        Condition::Contains { column: "a".into(), text: "b".into() },
        Condition::Less { column: "a".into(), than: 1.0 },
        Condition::Greater { column: "a".into(), than: 1.0 },
    ];
    assert_eq!(conditions, [is("a", "b"), contains("a", "b"), less("a", 1.0), greater("a", 1.0)]);
    assert_eq!(Condition::Not(Box::new(is("a", "b"))), is("a", "b").negate());
    assert_eq!(Condition::And(Box::new(is("a", "b")), Box::new(is("c", "d"))), is("a", "b").and(is("c", "d")));
    assert_eq!(Condition::Or(Box::new(is("a", "b")), Box::new(is("c", "d"))), is("a", "b").or(is("c", "d")));
    assert_eq!(Formula::Sum("a".into(), "b".into()), sum("a", "b"));
    assert_eq!(Formula::Difference("a".into(), "b".into()), difference("a", "b"));
    assert_eq!(Formula::Product("a".into(), "b".into()), product("a", "b"));
    assert_eq!(Formula::Joined("a".into(), "-".into(), "b".into()), joined("a", "-", "b"));
    let table = Table::new(vec!["a".into()], vec![vec!["1".into()]]).unwrap();
    assert_eq!((table.header().len(), table.rows().len(), table.column("a")), (1, 1, Ok(0)));
    assert_eq!(Table::new(vec![], vec![]), Err(Error::Empty));
    let wide = Table::new(vec!["a".into()], vec![vec![], vec![]]);
    assert_eq!(wide, Err(Error::WrongWidth { line: 2, expected: 1, found: 0 }));
    assert_eq!(Error::DuplicateColumn("a".into()).to_string(), "there is a column `a` already");
    let boxed: Box<dyn Stage> = Box::new(Count(Arc::default(), Arc::default()));
    assert_eq!(boxed.name(), "count");
    assert!(Pipeline::default().explain().is_empty());
}
