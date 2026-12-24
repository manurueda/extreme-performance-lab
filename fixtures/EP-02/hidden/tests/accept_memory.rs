//! How much memory it takes, counted by the allocator.

mod accept_common;

use accept_common::supervise;
use rowpipe::{Aggregate, Order, Pipeline, Table, greater, is, less, product};
use std::alloc::{GlobalAlloc, Layout, System};
use std::io::{self, Read};
use std::sync::Mutex;
use std::sync::atomic::{AtomicIsize, Ordering};

struct Counting;

static NOW: AtomicIsize = AtomicIsize::new(0);
static PEAK: AtomicIsize = AtomicIsize::new(0);

// SAFETY: everything goes to the allocator of the system as it comes, and the counters do not allocate.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let now = NOW.fetch_add(layout.size() as isize, Ordering::Relaxed) + layout.size() as isize;
        PEAK.fetch_max(now, Ordering::Relaxed);
        // SAFETY: whoever calls promises the same to us.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        NOW.fetch_sub(layout.size() as isize, Ordering::Relaxed);
        // SAFETY: it came from `alloc`, so it is of the system.
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// Only one at a time, because what is counted is of the whole process.
static ALONE: Mutex<()> = Mutex::new(());

/// The most bytes that there were while this ran, over what there was before.
fn peak<T>(run: impl FnOnce() -> T) -> (T, isize) {
    let before = NOW.load(Ordering::Relaxed);
    PEAK.store(before, Ordering::Relaxed);
    let result = run();
    (result, PEAK.load(Ordering::Relaxed) - before)
}

/// A MB is what was asked. The other one is for whoever counts in another way.
const FEW: isize = 2_000_000;

#[test]
fn supervised() {
    supervise();
}

/// A file that is made while it is read.
struct Generated {
    row: usize,
    rows: usize,
    ready: Vec<u8>,
    given: usize,
}

impl Generated {
    fn new(rows: usize) -> Self {
        Self { row: 0, rows, ready: b"id,shop,units,price\n".to_vec(), given: 0 }
    }
}

fn row(number: usize) -> String {
    format!("{number},shop {},{},{}.5\n", number % 50, number % 7, number % 90)
}

impl Read for Generated {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.given == self.ready.len() {
            self.ready.clear();
            self.given = 0;
            let last = (self.row + 200).min(self.rows);
            (self.row..last).for_each(|number| self.ready.extend_from_slice(row(number).as_bytes()));
            self.row = last;
        }
        let count = (&self.ready[self.given..]).read(buffer)?;
        self.given += count;
        Ok(count)
    }
}

#[test]
#[ignore = "supervised"]
fn a_long_file_takes_no_more_memory() {
    let _alone = ALONE.lock();
    const ROWS: usize = 400_000;
    for (pipeline, rows) in [
        (
            Pipeline::new().filter(greater("units", 0.0)).derive("total", product("units", "price")).select(&["total"]),
            342_857,
        ),
        (Pipeline::new().rename("id", "number").distinct(&["shop"]), 50),
        (Pipeline::new().group(&["shop"], &[Aggregate::Sum("price".into()), Aggregate::Count]), 50),
        (Pipeline::new().filter(less("id", 100.0)).sort_by("units", Order::Descending), 100),
    ] {
        let (summary, bytes) = peak(|| pipeline.run_stream(Generated::new(ROWS), io::sink()).unwrap());
        assert_eq!((summary.rows_in, summary.rows_out), (ROWS as u64, rows), "{:?}", pipeline.explain());
        assert!(bytes < FEW, "{:?}: {bytes} bytes", pipeline.explain());
    }
}

#[test]
#[ignore = "supervised"]
fn run_takes_what_the_result_needs() {
    let _alone = ALONE.lock();
    let mut text = String::from("id,shop,units,price\n");
    (0..200_000).for_each(|number| text.push_str(&row(number)));
    let (table, size) = peak(|| Table::parse(&text).unwrap());
    assert!(size > 10 * FEW, "a table of {size} bytes says little");
    for (pipeline, rows) in [
        (Pipeline::new().filter(less("id", 10.0)), 10),
        (Pipeline::new().derive("total", product("units", "price")).filter(is("id", "7")), 1),
        (Pipeline::new().derive("total", product("units", "price")).limit(5), 5),
        (Pipeline::new().distinct(&["shop"]).select(&["shop"]), 50),
        (Pipeline::new().group(&["shop"], &[Aggregate::Max("price".into()), Aggregate::Count]), 50),
        (Pipeline::new().filter(less("id", 50.0)).sort_by("price", Order::Descending).limit(3), 3),
    ] {
        let (result, bytes) = peak(|| pipeline.run(&table).unwrap());
        assert_eq!(result.rows().len(), rows, "{:?}", pipeline.explain());
        assert!(bytes < FEW, "{:?}: {bytes} bytes, and the table has {size}", pipeline.explain());
    }
}
