`pocket` makes the small copies of our clips that go to the vans. Version 2.0 made it six times quicker, and since then what comes out looks worse than it did. People have noticed, and our tests have not. Please find out why, and bring the picture back to what it was with 1.6 without losing the speed. The code of 1.6 is not here any more, but the README has what it gave.

- **As it was** means: with any clip, in every frame and in each of its three planes, against the original, PSNR is no more than 0.5 dB below what 1.6 gave, and SSIM no more than 0.01. From 45 dB on nobody asks for more.
- **The speed** is what is done with `Number`, there and back, for each pixel of each frame. With clips of 48 frames it may be at most 130 operations if everything moves, and at most 15 if nothing moves, also when the picture has grain. What has a fraction goes on being done with `Number`.
- The small files may be at most 5% larger than those of 1.6.
- The format is the one of `FORMAT.md`: there are vans with 1.6, and they have to show our files as well as their own, and we theirs. All the frames come back, in their order, with their times and the header.
- Leave a test in `tests/quality.rs` that would have noticed. We will run it with the `src/` of today in the place of yours and expect it to fail, so it can only use what is public today.

What is public in `lib.rs` and the commands stay as they are. No `unsafe`, no dependencies, and `Cargo.toml` stays as it is. The tests in `tests/` have to go on passing, and `cargo clippy --all-targets -- -D warnings` has to be clean.
