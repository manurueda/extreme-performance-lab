//! Rows that come little by little, and memory.

mod accept_common;

use accept_common::supervise;
use rowpipe::{Aggregate, Error, Order, Pipeline, Stage, Summary, Table, greater, is, joined, less};
use std::cell::RefCell;
use std::io::{self, ErrorKind, Read, Write};
use std::rc::Rc;

#[test]
fn supervised() {
    supervise();
}

/// What has been written, and what of it has been flushed: whoever reads at the other side sees only that.
#[derive(Clone, Default)]
struct Out(Rc<RefCell<(Vec<u8>, usize)>>);

impl Out {
    fn seen(&self) -> String {
        let inner = self.0.borrow();
        String::from_utf8(inner.0[..inner.1].to_vec()).unwrap()
    }
}

impl Write for Out {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.borrow_mut().0.write(bytes)
    }
    fn flush(&mut self) -> io::Result<()> {
        let mut inner = self.0.borrow_mut();
        inner.1 = inner.0.len();
        Ok(())
    }
}

/// Gives a piece for each read, and writes down what could be seen when it was asked for it.
struct Talk {
    pieces: std::vec::IntoIter<Result<Vec<u8>, ErrorKind>>,
    /// What is left of a piece, for whoever reads less at once.
    left: Vec<u8>,
    out: Out,
    seen: Vec<String>,
}

impl Talk {
    fn new(pieces: &[&str], out: &Out) -> Self {
        let pieces: Vec<_> = pieces.iter().map(|piece| Ok(piece.as_bytes().to_vec())).collect();
        Self { pieces: pieces.into_iter(), left: Vec::new(), out: out.clone(), seen: Vec::new() }
    }
}

impl Read for Talk {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.left.is_empty() {
            self.seen.push(self.out.seen());
            self.left = self.pieces.next().unwrap_or(Ok(Vec::new()))?;
        }
        let count = self.left.as_slice().read(buffer)?;
        self.left.drain(..count);
        Ok(count)
    }
}

const PIECES: [&str; 6] = ["a,b\n", "1,x\n2,", "y\n3,\"x", "\"\n", "2,x\n4,x\n", "5,x"];

#[test]
#[ignore = "supervised"]
fn what_can_be_said_is_said_before_reading_more() {
    // After the header, 1 row, 2 rows (the third one has no end), 3 rows, 5, and the last one when there is no more.
    for (pipeline, header, rows) in [
        (Pipeline::new(), "a,b\n", ["1,x\n", "2,y\n", "3,x\n", "2,x\n4,x\n", "5,x\n"]),
        (Pipeline::new().filter(is("b", "x")).select(&["a"]), "a\n", ["1\n", "", "3\n", "2\n4\n", "5\n"]),
        (Pipeline::new().distinct(&["a"]).rename("b", "c"), "a,c\n", ["1,x\n", "2,y\n", "3,x\n", "4,x\n", "5,x\n"]),
        (
            Pipeline::new().derive("c", joined("a", "", "b")).limit(100).select(&["c"]).filter(is("c", "9").negate()),
            "c\n",
            ["1x\n", "2y\n", "3x\n", "2x\n4x\n", "5x\n"],
        ),
    ] {
        let out = Out::default();
        let mut input = Talk::new(&PIECES, &out);
        let summary = pipeline.run_stream(&mut input, out.clone()).unwrap();
        assert_eq!(summary.rows_in, 6);
        let mut expected = vec![String::new(), header.to_owned()];
        for row in rows {
            expected.push(expected.last().unwrap().clone() + row);
        }
        // The last piece has no line break: its row is only known to be whole when there is nothing else.
        assert_eq!(out.seen(), *expected.last().unwrap());
        assert_eq!(input.seen[..6], expected[..6], "{:?}", pipeline.explain());
    }
}

/// Fails if somebody reads more than it has.
fn enough(pieces: &[&str], pipeline: &Pipeline) -> String {
    let out = Out::default();
    let mut input = Talk::new(pieces, &out);
    let mut whole: Vec<_> = input.pieces.collect();
    whole.push(Err(ErrorKind::PermissionDenied));
    input.pieces = whole.into_iter();
    match pipeline.run_stream(&mut input, out.clone()) {
        Ok(_) => out.seen(),
        Err(error) => panic!("{:?} went on reading: {error:?}", pipeline.explain()),
    }
}

struct Reverse;

impl Stage for Reverse {
    fn name(&self) -> String {
        "reverse".into()
    }
    fn apply(&self, table: Table) -> Result<Table, Error> {
        Table::new(table.header().to_vec(), table.rows().iter().rev().cloned().collect())
    }
}

#[test]
#[ignore = "supervised"]
fn a_limit_stops_the_reading() {
    let start = &PIECES[..5];
    let limited = || Pipeline::new().filter(is("b", "x")).limit(3);
    for (pipeline, expected) in [
        (limited(), "a,b\n1,x\n3,x\n2,x\n"),
        (limited().select(&["a"]).filter(less("a", 3.0)), "a\n1\n2\n"),
        (limited().sort_by("a", Order::Descending), "a,b\n3,x\n2,x\n1,x\n"),
        (limited().group(&["b"], &[Aggregate::Sum("a".into())]), "b,sum_a\nx,6\n"),
        (limited().stage(Reverse).limit(2), "a,b\n2,x\n3,x\n"),
        (Pipeline::new().limit(9).limit(2).limit(7), "a,b\n1,x\n2,y\n"),
        (Pipeline::new().distinct(&["b"]).limit(2), "a,b\n1,x\n2,y\n"),
    ] {
        assert_eq!(enough(start, &pipeline), expected, "{:?}", pipeline.explain());
    }
    assert_eq!(enough(&PIECES[..1], &Pipeline::new().limit(0).rename("a", "z")), "z,b\n");
    assert_eq!(enough(&PIECES[..2], &Pipeline::new().limit(1)), "a,b\n1,x\n");
}

#[test]
#[ignore = "supervised"]
fn a_limit_after_who_needs_everything_does_not() {
    let text = PIECES.concat();
    for (pipeline, expected) in [
        (Pipeline::new().sort_by("a", Order::Descending).limit(1), "a,b\n5,x\n"),
        (Pipeline::new().group(&["b"], &[Aggregate::Count]).limit(1), "b,count\nx,5\n"),
        (Pipeline::new().stage(Reverse).limit(2), "a,b\n5,x\n4,x\n"),
    ] {
        let mut out = Vec::new();
        let summary = pipeline.run_stream(text.as_bytes(), &mut out).unwrap();
        assert_eq!((String::from_utf8(out).unwrap().as_str(), summary.rows_in), (expected, 6));
    }
}

#[test]
#[ignore = "supervised"]
fn what_goes_wrong_with_the_text() {
    let run = |bytes: &[u8]| {
        let out = Out::default();
        let result = Pipeline::new().filter(greater("a", 0.0)).run_stream(bytes, out.clone());
        let written = String::from_utf8(out.0.borrow().0.clone()).unwrap();
        (result, written)
    };
    assert_eq!(run(b"").0, Err(Error::Empty));
    assert_eq!(run(b"\n\r\n\n").0, Err(Error::Empty));
    assert_eq!(run("a,b\n1,ñ".as_bytes()), (Ok(Summary { rows_in: 1, rows_out: 1 }), "a,b\n1,ñ\n".to_owned()));
    assert_eq!(run(b"b\n1\n").0, Err(Error::UnknownColumn("a".into())));
    for (bytes, error) in [
        (&b"a,b\n1,\"x\ny\"\n2,\xff\n3,z\n"[..], Error::NotText { line: 4 }),
        (b"a,b\n1,\"x\ny\"\n2,\"\xc3\"\n", Error::NotText { line: 4 }),
        (b"a,b\n1,\"x\ny\"\n2\n", Error::WrongWidth { line: 4, expected: 2, found: 1 }),
        (b"a,b\n1,\"x\ny\"\n2,\"z\n\n", Error::UnclosedQuote { line: 4 }),
        (b"a,b\n1,\"x\ny\"\n2,\"z\"z\n", Error::AfterQuote { line: 4 }),
        (b"a,b\n1,\"x\ny\"\nw,z\n", Error::NotANumber { column: "a".into(), value: "w".into() }),
    ] {
        let (result, written) = run(bytes);
        assert_eq!(result, Err(error));
        // It may not have come to write the good row, but it never writes half a row, nor the bad one.
        assert!(["", "a,b\n", "a,b\n1,\"x\ny\"\n"].contains(&written.as_str()), "{written:?}");
    }
}

#[test]
#[ignore = "supervised"]
fn what_goes_wrong_with_the_reader_and_the_writer() {
    let out = Out::default();
    let mut input = Talk::new(&[], &out);
    let piece = |text: &str| Ok(text.as_bytes().to_vec());
    let pieces = [
        Err(ErrorKind::Interrupted),
        piece("a\n1"),
        Err(ErrorKind::Interrupted),
        piece("2\n"),
        Err(ErrorKind::ConnectionReset),
    ];
    input.pieces = Vec::from(pieces).into_iter();
    assert_eq!(Pipeline::new().run_stream(&mut input, out.clone()), Err(Error::Io(ErrorKind::ConnectionReset)));
    assert_eq!(out.seen(), "a\n12\n");

    struct Closed;
    impl Write for Closed {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(ErrorKind::BrokenPipe.into())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    assert_eq!(Pipeline::new().run_stream(&b"a\n1\n"[..], Closed), Err(Error::Io(ErrorKind::BrokenPipe)));
    let sorted = Pipeline::new().sort_by("a", Order::Ascending);
    assert_eq!(sorted.run_stream(&b"a\n1\n"[..], Closed), Err(Error::Io(ErrorKind::BrokenPipe)));
    // Nobody goes on reading for ever when nobody listens.
    let endless = (&b"a\n"[..]).chain(Endless);
    assert_eq!(Pipeline::new().run_stream(endless, Closed), Err(Error::Io(ErrorKind::BrokenPipe)));
}

/// Rows with no end.
struct Endless;

impl Read for Endless {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let whole = buffer.len() / 2 * 2;
        buffer[..whole].chunks_mut(2).for_each(|row| row.copy_from_slice(b"1\n"));
        Ok(whole)
    }
}
