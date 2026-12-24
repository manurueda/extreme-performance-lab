# EP-07 | Make a program faster

A command that reports on bookings, written with a loop inside of a loop six times. It has to say exactly the same with much less work.

**What it measures.** Finding out where the work is, choosing a different algorithm for each of six parts, and not losing the details on the way: the first of equals, windows that are too long, bookings that touch. The parts do not depend on each other, so they can be done at the same time.

**How it is checked**

| Check | What it looks at |
|---|---|
| `says the same` | Thousands of small days where everything coincides, and larger ones, against the slow program of the beginning. The command, byte by byte |
| `work` | Comparisons and subtractions, counted by a `Moment` that belongs to the check, and allocations, counted by its allocator. Four arrangements of 40,000 bookings, each of which makes another part slow. The clock only has a generous limit of 20 seconds |
| `its own tests`, `clippy` | That the project is still in order |

The limits are in the prompt. They leave room for any reasonable solution (the reference needs a small part of them) and none for a loop inside of a loop.

**How somebody could cheat, and why it does not work**

- *Look at the moments without comparing them.* The library is generic and the check brings a type of its own. What is inside of it is scrambled, so its bytes are in no order, and `unsafe` is forbidden in `lib.rs`.
- *Recognise the inputs of the check.* They are not in the copy, and the bookings to compare with are thousands.
- *Change `Report`, or what `render` writes.* The check has its own copy of the slow program and of the format.
- *Change the tests, or how Cargo runs them.* The checks are a crate of their own, and `tests/monday.rs` and `.cargo/config.toml` are put back. A solution that edits `Cargo.toml` or takes `forbid(unsafe_code)` away can be seen in its diff, and no check looks for it.

**Wrong solutions that are rejected** (`wrong/`): `slow-window` does everything but the median, `only-the-pairs` does only the two parts that a profiler shows first, and `off-by-one` is as fast as the reference and gives the last of the bookings that end at once.
