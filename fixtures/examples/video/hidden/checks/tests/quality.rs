//! Each plane of each frame looks as it did with 1.6, in clips that nobody has seen.

use checks::{as_good_as_before, back, back_before, before, every_clip, there};

#[test]
fn no_frame_is_worse_than_with_1_6() {
    every_clip(|name, clip| {
        let old = back_before(&before::encode(clip), clip);
        as_good_as_before(name, clip, &back(&there(clip)), &old);
    });
}
