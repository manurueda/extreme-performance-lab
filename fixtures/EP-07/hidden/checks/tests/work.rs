//! How much work it is, counted and not timed: comparisons and subtractions of moments and lengths, and allocations.

use checks::{Chance, Shape, bookings};
use dayplan::{Booking, Moment, report};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cmp::Ordering;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

static OPERATIONS: AtomicU64 = AtomicU64::new(0);
static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);
static ALLOCATED: AtomicU64 = AtomicU64::new(0);
/// One test at a time, because all of them count in the same place.
static TURN: Mutex<()> = Mutex::new(());
/// No more operations than this. Who passes it is not waited for.
static LIMIT: AtomicU64 = AtomicU64::new(u64::MAX);
/// On any machine.
const PATIENCE: Duration = Duration::from_secs(20);

fn operation() {
    let done = OPERATIONS.fetch_add(1, Relaxed);
    assert!(done < LIMIT.load(Relaxed), "more than {done} operations");
}

struct Counting;

// SAFETY: everything is done by the allocator of the system, with the arguments as they came.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Relaxed);
        ALLOCATED.fetch_add(layout.size() as u64, Relaxed);
        // SAFETY: whoever calls promises what `System` wants.
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        // SAFETY: `alloc` got it from `System` with this layout.
        unsafe { System.dealloc(pointer, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// A moment, or a length, that counts what is done with it. What it holds is not in order, so nobody gets anywhere by
/// looking at it in another way.
#[derive(Clone, Copy)]
struct Counted(u64);

const SECRET: u64 = 0x5bd1_e995_9d3f_72a7;

impl Counted {
    fn new(value: i64) -> Self {
        Self((value as u64).wrapping_mul(SECRET).rotate_left(23))
    }

    fn value(self) -> i64 {
        // The inverse of an odd number, by Newton: each turn doubles the bits that are right.
        let mut inverse = SECRET;
        for _ in 0..5 {
            inverse = inverse.wrapping_mul(2u64.wrapping_sub(SECRET.wrapping_mul(inverse)));
        }
        self.0.rotate_right(23).wrapping_mul(inverse) as i64
    }
}

impl Ord for Counted {
    fn cmp(&self, other: &Self) -> Ordering {
        operation();
        self.value().cmp(&other.value())
    }
}

impl PartialOrd for Counted {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Counted {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for Counted {}

impl Moment for Counted {
    type Span = Counted;

    fn since(self, earlier: Self) -> Counted {
        operation();
        Counted::new(self.value() - earlier.value())
    }
}

/// What the prompt allows, for bookings of this shape.
#[track_caller]
fn within_limits(shape: Shape, window: usize) {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let some: Vec<Booking<Counted>> = bookings(&mut Chance(shape.bookings as u64), shape)
        .into_iter()
        .map(|one| Booking {
            resource: one.resource,
            start: Counted::new(one.start.0),
            end: Counted::new(one.end.0),
            load: one.load,
            label: one.label,
        })
        .collect();
    let many = shape.bookings as f64;
    let most = 40.0 * many * many.log2();
    OPERATIONS.store(0, Relaxed);
    LIMIT.store(most as u64, Relaxed);
    let count = |of: &AtomicU64| of.load(Relaxed);
    let before = [&OPERATIONS, &ALLOCATIONS, &ALLOCATED].map(count);
    let began = Instant::now();
    let (done, is_done) = mpsc::channel::<()>();
    let watch = std::thread::spawn(move || {
        // An end of the channel is an end of the work, also when it panics.
        if is_done.recv_timeout(PATIENCE) == Err(RecvTimeoutError::Timeout) {
            eprintln!("more than {PATIENCE:?} for {many} bookings");
            std::process::exit(1);
        }
    });
    let answer = report(&some, window);
    let took = began.elapsed();
    drop(done);
    watch.join().unwrap();
    LIMIT.store(u64::MAX, Relaxed);
    let after = [&OPERATIONS, &ALLOCATIONS, &ALLOCATED].map(count);
    let [operations, allocations, allocated] = std::array::from_fn(|at| after[at] - before[at]);
    assert_eq!(answer.previous.len(), some.len());

    println!(
        "{many} bookings: {:.1} operations for each and doubling, {:.1} allocations and {:.0} bytes for each, {took:?}",
        operations as f64 / many / many.log2(),
        allocations as f64 / many,
        allocated as f64 / many,
    );
    assert!(operations as f64 <= most, "{operations} operations for {many} bookings");
    assert!(allocations as f64 <= 25.0 * many, "{allocations} allocations for {many} bookings");
    assert!(allocated as f64 <= 4096.0 * many, "{allocated} bytes allocated for {many} bookings");
}

const MANY: usize = 40_000;

#[test]
fn one_resource_with_hardly_any_gap() {
    within_limits(Shape { bookings: MANY, resources: 1, day: 400_000, longest: 60, words: 1_000_000 }, 5);
}

#[test]
fn one_resource_where_all_is_at_the_same_time() {
    within_limits(Shape { bookings: MANY, resources: 1, day: 5000, longest: 5000, words: 50 }, 5);
}

#[test]
fn a_window_of_thousands() {
    within_limits(Shape { bookings: MANY, resources: 3, day: 100_000, longest: 10_000, words: 1000 }, 9_001);
}

#[test]
fn as_many_resources_as_bookings() {
    within_limits(Shape { bookings: MANY, resources: 1_000_000, day: 100_000, longest: 100, words: 1_000_000 }, 100);
}
