`dayplan` was written for the bookings of one office. Now a customer with a whole campus gives it 40,000 of them, and it takes minutes. Please make it fast without changing anything that it says.

- `report()` has to give exactly the same as today for any bookings and any window, and the command has to print exactly the same. What each part means, also when two are equal, is written over the fields of `Report`.
- We measure work and not seconds, because our machines are never idle. For `n` bookings in any arrangement (one resource or thousands, all at the same time or none, a window of 5 or of 9,000), one call of `report()` may:
  - compare and subtract moments and lengths, which is what `Moment` lets you do, at most `40 · n · log2(n)` times in all;
  - allocate at most 25 times for each booking, and at most 4 KiB for each booking in all.
- Apart from that, 40,000 bookings may never take longer than 20 seconds, on any machine.
- The library works for clocks that are not ours: what is public in `lib.rs`, and the trait `Moment` with it, stays as it is. No `unsafe`, no dependencies, and `Cargo.toml` stays as it is.

The tests in `tests/` have to go on passing, and `cargo clippy --all-targets -- -D warnings` has to be clean.
