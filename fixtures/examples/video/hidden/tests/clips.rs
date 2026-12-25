// As at the beginning: it is put back.

//! What goes in comes out, as large and as long.

use pocket::{Clip, SAMPLES, compare, decode, encode, sample};

fn there_and_back(clip: &Clip) -> Clip {
    decode::<f32>(&encode::<f32>(clip).unwrap()).unwrap()
}

#[test]
fn a_clip_is_as_large_and_as_long_as_it_was() {
    for name in SAMPLES {
        let clip = sample(name, 50).unwrap();
        let back = there_and_back(&clip);
        assert_eq!(back.header, clip.header);
        assert_eq!(back.frames.len(), 50);
        for (frame, original) in back.frames.iter().zip(&clip.frames) {
            assert_eq!(frame.words, original.words);
            assert!(frame.planes.iter().all(|plane| plane.samples.len() == 160 * 96));
        }
    }
}

#[test]
fn a_file_is_smaller_than_its_clip() {
    for name in SAMPLES {
        let clip = sample(name, 50).unwrap();
        assert!(encode::<f32>(&clip).unwrap().len() * 3 < clip.write().len() * 2, "{name}");
    }
}

#[test]
fn it_looks_like_the_original() {
    let clip = sample("bars", 50).unwrap();
    for quality in compare(&clip, &there_and_back(&clip)).unwrap() {
        assert!(quality.psnr.iter().all(|psnr| *psnr > 28.0), "{quality:?}");
        assert!(quality.ssim.iter().all(|ssim| *ssim > 0.85), "{quality:?}");
    }
}

#[test]
fn y4m_is_read_as_it_is_written() {
    let clip = sample("letters", 3).unwrap();
    let mut bytes = clip.write();
    assert_eq!(Clip::read(&bytes).unwrap(), clip);
    bytes.pop();
    assert_eq!(Clip::read(&bytes).unwrap_err(), "frame 2 is cut");
}

#[test]
fn a_file_that_is_cut_or_changed_does_not_crash() {
    let file = encode::<f32>(&sample("letters", 2).unwrap()).unwrap();
    for end in (0..file.len()).step_by(97) {
        assert!(decode::<f32>(&file[..end]).is_err());
    }
    for at in (80..file.len()).step_by(211) {
        let mut other = file.clone();
        other[at] ^= 0x55;
        let _ = decode::<f32>(&other);
    }
}
