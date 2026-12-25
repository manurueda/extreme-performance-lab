// Version 2.0, as it is at the beginning, for the checks.

//! From a clip to the file.

use crate::block::{Steps, add, corners, difference, put_levels};
use crate::bytes::{put, put_text};
use crate::chroma::halve;
use crate::clip::{Clip, Frame, Plane};
use crate::decode::{MAGIC, nothing};
use crate::number::Number;
use crate::range::{Table, narrow};

/// How coarse the steps are, in sixteenths.
const COARSE: u32 = 16;
/// Every so many frames there is one that needs no other: two seconds of most cameras.
const ALONE: usize = 48;
/// With no more than this in all its samples together, every level of a block is zero.
const QUIET: i32 = 16;

/// Makes the file.
pub fn encode<N: Number>(clip: &Clip) -> Result<Vec<u8>, String> {
    let (width, height) = clip.size()?;
    let mut file = MAGIC.to_vec();
    put_text(&mut file, &clip.header);
    put(&mut file, COARSE);
    put(&mut file, clip.frames.len() as u32);
    let steps = Steps::new(COARSE);
    let tables = narrow::<N>();
    // What there is on the other side, and the frame before.
    let mut shown = nothing(width, height);
    let mut before = nothing(width, height);
    for (number, frame) in clip.frames.iter().enumerate() {
        let alone = number % ALONE == 0;
        put_text(&mut file, &frame.words);
        put(&mut file, u32::from(alone));
        if alone {
            shown = nothing(width, height);
        }
        let now = picture::<N>(frame, &tables);
        for ((now, before), shown) in now.iter().zip(&before).zip(&mut shown) {
            for corner in corners(now) {
                // Most of a picture is as it was, and there is nothing to work out.
                if !alone && quiet(now, before, corner) {
                    put(&mut file, 0);
                    continue;
                }
                let levels = steps.levels::<N>(&difference(now, shown, corner));
                put_levels(&mut file, &levels);
                if levels.iter().any(|level| *level != 0) {
                    add(shown, corner, &steps.difference::<N>(&levels));
                }
            }
        }
        before = now;
    }
    Ok(file)
}

/// The planes of a frame as they are in the file, with whole blocks.
fn picture<N: Number>(frame: &Frame, tables: &[Table; 3]) -> [Plane; 3] {
    let [light, blue, red] = &frame.planes;
    let mut planes = [light.clone(), halve::<N>(blue), halve::<N>(red)];
    for (plane, table) in planes.iter_mut().zip(tables) {
        table.apply(plane);
        let whole = |size: usize| size.next_multiple_of(crate::block::SIDE);
        *plane = Plane::new(whole(plane.width), whole(plane.height), |x, y| plane.at(x as isize, y as isize) as u8);
    }
    planes
}

/// Whether nothing would be left of the difference.
fn quiet(new: &Plane, old: &Plane, corner: (usize, usize)) -> bool {
    difference(new, old, corner).iter().map(|more| more.abs()).sum::<i32>() <= QUIET
}
