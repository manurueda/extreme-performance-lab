// Version 2.0, as it is at the beginning, for the checks.

//! From the file to a clip.

use crate::block::{SIDE, Steps, add, corners, take_levels};
use crate::bytes::Reader;
use crate::chroma::double;
use crate::clip::{Clip, Frame, Plane};
use crate::number::Number;
use crate::range::widen;

/// What a file begins with.
pub(crate) const MAGIC: &[u8] = b"POCKET1\n";

/// What is on the screen before the first frame: grey, in whole blocks.
pub(crate) fn nothing(width: usize, height: usize) -> [Plane; 3] {
    let plane = |width: usize, height: usize| {
        Plane::new(width.next_multiple_of(SIDE), height.next_multiple_of(SIDE), |_, _| 128)
    };
    let colour = plane(width.div_ceil(2), height.div_ceil(2));
    [plane(width, height), colour.clone(), colour]
}

/// Reads the file, and gives a clip that is as large and as long as the one it was made from.
pub fn decode<N: Number>(file: &[u8]) -> Result<Clip, String> {
    let mut file = Reader(file.strip_prefix(MAGIC).ok_or("it is not one of our files")?);
    let mut clip = Clip { header: file.text()?, frames: Vec::new() };
    let (width, height) = clip.size()?;
    let coarse = file.number()?;
    if !(1..=64).contains(&coarse) {
        return Err(format!("steps of {coarse} sixteenths"));
    }
    let steps = Steps::new(coarse);
    let table = widen::<N>();
    let mut shown = nothing(width, height);
    for _ in 0..file.number()? {
        let words = file.text()?;
        if file.number()? == 1 {
            shown = nothing(width, height);
        }
        for plane in &mut shown {
            for corner in corners(plane) {
                if let Some(levels) = take_levels(&mut file)? {
                    add(plane, corner, &steps.difference::<N>(&levels));
                }
            }
        }
        let [light, blue, red] = &shown;
        let light = Plane::new(width, height, |x, y| light.at(x as isize, y as isize) as u8);
        let mut planes = [light, double::<N>(blue, width, height), double::<N>(red, width, height)];
        planes.iter_mut().for_each(|plane| table.apply(plane));
        clip.frames.push(Frame { words, planes });
    }
    if !file.0.is_empty() {
        return Err("there is something behind the last frame".to_owned());
    }
    Ok(clip)
}
