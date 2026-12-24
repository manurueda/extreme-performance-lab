//! What the library does, as somebody who uses it sees it.

use rowpipe::{Aggregate, Error, Order, Pipeline, Stage, Table, contains, greater, is, joined, less, product};

const SALES: &str = "\
shop,item,units,price
north,\"pears, green\",3,2.5
south,figs,0,9
north,figs,1,4
east,\"\"\"best\"\" nuts\",10,0.5
south,figs,2,9
";

fn run(pipeline: Pipeline) -> String {
    pipeline.run(&Table::parse(SALES).unwrap()).unwrap().to_csv()
}

#[test]
fn a_table_is_the_same_when_it_comes_back() {
    let table = Table::parse(SALES).unwrap();
    assert_eq!(table.to_csv(), SALES);
    assert_eq!(table.rows()[3][1], "\"best\" nuts");
    assert_eq!(Table::parse("a,b\r\n1,\"x\r\ny\"\r\n\r\n2,").unwrap().rows(), [["1", "x\r\ny"], ["2", ""]]);
}

#[test]
fn what_is_not_a_table() {
    for (text, error) in [
        ("\n\n", Error::Empty),
        ("a,b\n1,2\n\n3\n", Error::WrongWidth { line: 4, expected: 2, found: 1 }),
        ("a\n\"1\n2\"\n\"3", Error::UnclosedQuote { line: 4 }),
        ("a\n\"1\"2\n", Error::AfterQuote { line: 2 }),
    ] {
        assert_eq!(Table::parse(text), Err(error), "{text:?}");
    }
}

#[test]
fn row_by_row() {
    let pipeline = Pipeline::new()
        .filter(greater("units", 0.0).and(contains("item", "figs").negate().or(is("shop", "south"))))
        .derive("total", product("units", "price"))
        .derive("what", joined("shop", "/", "item"))
        .rename("total", "money")
        .select(&["what", "money"]);
    assert_eq!(run(pipeline), "what,money\n\"north/pears, green\",7.5\n\"east/\"\"best\"\" nuts\",5\nsouth/figs,18\n");
}

#[test]
fn many_rows_at_once() {
    let group = [Aggregate::Count, Aggregate::Sum("units".into()), Aggregate::Min("price".into())];
    let pipeline = Pipeline::new().group(&["shop"], &group).sort_by("sum_units", Order::Descending).limit(2);
    assert_eq!(run(pipeline), "shop,count,sum_units,min_price\neast,1,10,0.5\nnorth,2,4,2.5\n");
    assert_eq!(run(Pipeline::new().distinct(&["item"]).select(&["units"])), "units\n3\n0\n10\n");
}

#[test]
fn the_error_is_that_of_the_first_stage() {
    let table = Table::parse("a,b\nx,1\n1,y\n").unwrap();
    // The first stage fails in the second row, and the second one would in the first.
    let pipeline = Pipeline::new().filter(less("b", 9.0)).filter(less("a", 9.0));
    assert_eq!(pipeline.run(&table), Err(Error::NotANumber { column: "b".into(), value: "y".into() }));
}

#[test]
fn a_stage_of_ones_own() {
    struct Reverse;
    impl Stage for Reverse {
        fn name(&self) -> String {
            "reverse".into()
        }
        fn apply(&self, table: Table) -> Result<Table, Error> {
            Table::new(table.header().to_vec(), table.rows().iter().rev().cloned().collect())
        }
    }
    let pipeline = Pipeline::new().select(&["units"]).stage(Reverse).limit(2);
    assert_eq!(pipeline.explain(), ["select units", "reverse", "limit 2"]);
    assert_eq!(run(pipeline), "units\n2\n10\n");
}
