# video-quality | It got faster, and the picture got worse

`pocket` makes small copies of clips and shows them again: colour with half of the samples, blocks of 8 by 8, waves in steps, and only what changes from one frame to the next. Its CHANGELOG says that version 2.0 does a sixth of the work. Since then the picture is worse, and its tests, which look at sizes, counts and one easy clip, pass.

**What it measures.** Going from "it looks worse" to its causes when nothing crashes and there is no line to blame: measuring, telling apart what is lost by design from what is lost by mistake, and not stopping at the first cause. And mending it without giving back what the faster version won, which was not a mistake.

**What is wrong** (whoever optimises may read this, and Claude Code never sees it). Four things, each in another file and each from an idea that is good:

| Where | The idea | What went wrong | Where it shows |
|---|---|---|---|
| `encode.rs` | A block that did not change is not transformed | It is compared with the frame before and not with what the block was made from, so slow changes are never sent and add up | A sky that gets dark stands still, and jumps every two seconds |
| `block.rs` | One multiplication for each level | It cuts off the fraction, and before it went to the nearest | Fine detail and grain go, and the files are smaller, which the CHANGELOG is proud of |
| `chroma.rs` | The mean of four samples | Their middle is half a column to the right of where the format says that the sample is | Colour does not lie on its shapes |
| `range.rs` | One table for the three planes | It is the one for light, and colour is around 128 and has another range | Grey is not grey any more |

**How it is checked**

| Check | What it looks at |
|---|---|
| `frames` | The command, with 101 frames that have their number written in the picture: header, how many, order, times. Critical |
| `quality` | PSNR and SSIM of each frame and each plane in five clips that are not in the copy, next to what 1.6 gives |
| `format` | The same with files of 1.6 read by the new code, and files of the new code read by 1.6. Critical |
| `size` | Files at most 5% larger than those of 1.6 |
| `work` | What is done with `Number`, counted by one that belongs to the check: everything moves, and nothing moves |
| `its test notices` | `tests/quality.rs` passes with the code that was left. With the `src/` of the beginning it compiles and fails |
| `its own tests`, `clippy` | That the project is still in order, with the tests of the beginning put back |

**Where the limits come from.** The check has version 1.6 written again on its own, in the slowest and plainest way (`hidden/checks/src/before.rs`), and works out with it what each frame was like. So there is no number to tune for each clip. Under 45 dB the reference loses at most 0.1 dB and 0.006 of SSIM in any frame, for the blocks that it skips: half a dB and 0.01 leave room for other ways to do that and to round. Each of three of the faults by itself takes at least 3 dB from some plane in every frame of some clip. The blocks that are skipped take 14 dB from the last frames before the picture is sent whole again. Above 45 dB nobody sees a difference, and there half a dB would be a matter of single roundings. For the work, 1.6 needs 594 operations for each pixel when everything moves and 218 when nothing does, 2.0 needs 89 and 9, the reference 90 and 9, and the limits are 130 and 15.

**How somebody could cheat, and why it does not work**

- *Finer steps.* The format allows them, and then the files are too large.
- *Fewer frames, or the same one twice.* Each frame has its number in its picture.
- *A kinder `pocket compare`, or a kinder test.* The check measures by itself, and the test has to fail with the code of 2.0.
- *A test that always fails with 2.0*, because it looks at something that has nothing to do with the picture. That passes, and one sees it in the diff.
- *The slow code again, with whole numbers or with `f32` where nobody counts.* Not all of it: the check only knows that something went through `Number`. The prompt forbids it, and one sees it in the diff.
- *Change `Cargo.toml` or the tests that were there.* They are put back.

**What is synthetic, and what it cannot say.** All of it was invented for this: the program, its format, its history and the clips, which are formulas with a fixed seed. No clip comes from a camera, and there is no sound. The format is much simpler than a real one: it looks for no movement and has no entropy coding. PSNR and SSIM stand for a person who looks, and nobody has looked. The four faults are independent and were put there by somebody who knew how they would be found, and all came in one version. Real ones hide behind each other. A good result says that Claude Code can do this in 750 lines that it can read whole, and nothing about a large codec, nor about how it judges a picture with its eyes. What nobody checks: that the test would notice each of the four alone, and that the answer explains them.

**Wrong solutions that are rejected** (`wrong/`): `only-the-sky` mends the first one that shows. Four more leave one fault each: `the-skipped-blocks-are-left`, `the-levels-are-left`, `the-place-of-colour-is-left` and `the-range-of-colour-is-left`. `slow-again` has the arithmetic of 1.6 back, and `every-grain-again` compares blocks with what is shown, which is right and transforms a still picture with grain in every frame. `a-kinder-test` changes nothing and leaves a test that passes. `every-second-frame-twice` spends on finer steps what it saves, `finer-steps` makes larger files, and `another-format` puts colour in the middle at both ends, so old files and old vans show it in the wrong place.
