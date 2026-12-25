//! What the checks need: version 1.6, clips that are not in the repository, and a measure of their own.

pub mod before;
pub mod clips;
pub mod measure;

use pocket::{Clip, Plane};

/// What the prompt allows to be lost: so many dB, and so much SSIM.
const DECIBELS: f64 = 0.5;
const SSIM: f64 = 0.01;
/// From here on nobody asks for more, in dB.
const ENOUGH: f64 = 45.0;

/// Looks at each plane of each frame of `new`, and ends the test if one is worse than 1.6 did it by more than the prompt
/// allows. It says all that is wrong with the clip, and not only the first thing.
#[track_caller]
pub fn as_good_as_before(what: &str, original: &Clip, new: &Clip, old: &Clip) {
    assert_eq!(new.frames.len(), original.frames.len(), "{what}: another number of frames");
    let mut wrong = Vec::new();
    for (at, plane) in ["light", "blue", "red"].into_iter().enumerate() {
        let each = |measure: fn(&Plane, &Plane) -> f64, clip: &Clip| -> Vec<f64> {
            let frames = original.frames.iter().zip(&clip.frames);
            frames.map(|(one, other)| measure(&one.planes[at], &other.planes[at])).collect()
        };
        let mut look = |name: &str, measure: fn(&Plane, &Plane) -> f64, least: &dyn Fn(f64) -> f64| {
            let (is, was) = (each(measure, new), each(measure, old));
            let bad = is.iter().zip(&was).filter(|(is, was)| **is < least(**was)).count();
            // The frame that lost most.
            let lost = |at: &usize| is[*at] - was[*at];
            let worst = (0..is.len()).min_by(|one, other| lost(one).total_cmp(&lost(other))).unwrap();
            let line = format!(
                "{what}, {plane}, {name}: {bad} of {} frames are too bad. Frame {worst} has {:.4}, and with 1.6 {:.4}",
                is.len(),
                is[worst],
                was[worst]
            );
            println!("{line}");
            if bad > 0 {
                wrong.push(line);
            }
        };
        look("PSNR", measure::psnr, &|was| (was - DECIBELS).min(ENOUGH));
        look("SSIM", measure::ssim, &|was| was - SSIM);
    }
    assert!(wrong.is_empty(), "it is worse than with 1.6:\n{}", wrong.join("\n"));
}

/// Does the same with every clip, and says at the end which ones are wrong.
pub fn every_clip(look: impl Fn(&str, &Clip) + std::panic::RefUnwindSafe) {
    let wrong = clips::CLIPS.iter().filter(|(name, make)| std::panic::catch_unwind(|| look(name, &make())).is_err());
    let wrong: Vec<_> = wrong.map(|(name, _)| *name).collect();
    assert!(wrong.is_empty(), "these clips are not right: {}", wrong.join(", "));
}

/// There and back, with the program that is checked.
pub fn there(clip: &Clip) -> Vec<u8> {
    pocket::encode::<f32>(clip).expect("it does not take a clip")
}

pub fn back(file: &[u8]) -> Clip {
    pocket::decode::<f32>(file).expect("it does not take a file")
}

/// What 1.6 makes of a file.
pub fn back_before(file: &[u8], like: &Clip) -> Clip {
    let (width, height) = (like.frames[0].planes[0].width, like.frames[0].planes[0].height);
    before::decode(file, width, height)
}
