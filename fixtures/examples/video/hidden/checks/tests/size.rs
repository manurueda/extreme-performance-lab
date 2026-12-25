//! Quality is not bought with larger files.

use checks::{before, every_clip, there};

#[test]
fn files_are_not_larger_than_with_1_6() {
    every_clip(|name, clip| {
        let (is, was) = (there(clip).len(), before::encode(clip).len());
        println!("{name}: {is} bytes, and {was} with 1.6, {:.3}", is as f64 / was as f64);
        assert!(is as f64 <= 1.05 * was as f64, "{name} has {is} bytes, and {was} with 1.6");
    });
}
