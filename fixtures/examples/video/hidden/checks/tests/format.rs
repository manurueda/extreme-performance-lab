//! The format is the same: files of 1.6 open here, ours open with 1.6, and neither looks worse for it.

use checks::{as_good_as_before, back, back_before, before, every_clip, there};

#[test]
fn files_of_1_6_look_as_they_did() {
    every_clip(|name, clip| {
        let file = before::encode(clip);
        as_good_as_before(name, clip, &back(&file), &back_before(&file, clip));
    });
}

#[test]
fn our_files_look_right_with_1_6() {
    every_clip(|name, clip| {
        let old = back_before(&before::encode(clip), clip);
        as_good_as_before(name, clip, &back_before(&there(clip), clip), &old);
    });
}
