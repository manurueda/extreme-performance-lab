// Version 2.0, as it is at the beginning, for the checks.

//! Clips as they come and go: Y4M, with all the samples of the three planes and the whole range of values.

/// The samples of one of the three parts of a picture: light, and the two of colour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Plane {
    pub width: usize,
    pub height: usize,
    /// Row by row, from the top left.
    pub samples: Vec<u8>,
}

impl Plane {
    /// A plane with `value(x, y)` in each place.
    pub fn new(width: usize, height: usize, mut value: impl FnMut(usize, usize) -> u8) -> Self {
        let samples = (0..width * height).map(|at| value(at % width, at / width)).collect();
        Self { width, height, samples }
    }

    /// The sample in this place, or the nearest one if it is outside.
    pub fn at(&self, x: isize, y: isize) -> i32 {
        let inside = |at: isize, size: usize| at.clamp(0, size as isize - 1) as usize;
        i32::from(self.samples[inside(y, self.height) * self.width + inside(x, self.width)])
    }
}

/// A picture of a clip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// What is behind `FRAME` in its line, such as ` Xms=40`: when it is shown. It is kept as it is.
    pub words: String,
    /// Light, and the two of colour.
    pub planes: [Plane; 3],
}

/// Pictures one after another.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Clip {
    /// The first line of the file, without its end. It is kept as it is.
    pub header: String,
    pub frames: Vec<Frame>,
}

/// The longest side of a picture.
const LARGEST: usize = 8192;

impl Clip {
    /// Reads Y4M.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let mut rest = bytes;
        let mut clip = Self { header: line(&mut rest).ok_or("it has no header")?.to_owned(), frames: Vec::new() };
        let (width, height) = clip.size()?;
        while !rest.is_empty() {
            let number = clip.frames.len();
            let words = line(&mut rest).and_then(|line| line.strip_prefix("FRAME"));
            let words = words.ok_or_else(|| format!("frame {number} does not begin with FRAME"))?.to_owned();
            let samples = width * height;
            let whole = rest.split_at_checked(3 * samples).ok_or_else(|| format!("frame {number} is cut"))?;
            rest = whole.1;
            let plane = |at: usize| Plane { width, height, samples: whole.0[at * samples..][..samples].to_vec() };
            clip.frames.push(Frame { words, planes: [plane(0), plane(1), plane(2)] });
        }
        Ok(clip)
    }

    /// Writes Y4M.
    pub fn write(&self) -> Vec<u8> {
        let mut bytes = format!("{}\n", self.header).into_bytes();
        for frame in &self.frames {
            bytes.extend(format!("FRAME{}\n", frame.words).bytes());
            frame.planes.iter().for_each(|plane| bytes.extend(&plane.samples));
        }
        bytes
    }

    /// The width and the height of its pictures, if the header is one that we take.
    pub fn size(&self) -> Result<(usize, usize), String> {
        let mut words = self.header.split(' ');
        if words.next() != Some("YUV4MPEG2") {
            return Err("it is not Y4M".to_owned());
        }
        let words: Vec<_> = words.collect();
        if !words.contains(&"C444") || !words.contains(&"XCOLORRANGE=FULL") {
            return Err("only C444 with XCOLORRANGE=FULL, as our cameras write it".to_owned());
        }
        let side = |letter: char| {
            let side = words.iter().find_map(|word| word.strip_prefix(letter)?.parse().ok());
            side.filter(|side| (1..=LARGEST).contains(side)).ok_or(format!("{letter} is not from 1 to {LARGEST}"))
        };
        Ok((side('W')?, side('H')?))
    }
}

fn line<'a>(rest: &mut &'a [u8]) -> Option<&'a str> {
    let end = rest.iter().take(4096).position(|byte| *byte == b'\n')?;
    let line = std::str::from_utf8(&rest[..end]).ok()?;
    *rest = &rest[end + 1..];
    Some(line)
}
