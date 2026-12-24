// As it is in the beginning.
//! When it fails. It looks like chance, and is the same every time for the same shop, order, command and try.

/// What happens this time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    Works,
    /// Nothing happens.
    Again,
    /// It stops before what cannot be repeated.
    StopsBefore,
    /// It stops after it.
    StopsAfter,
}

/// From the fourth try on it works.
const PATIENCE: u32 = 4;

pub fn fate(seed: &str, command: &str, order: &str, attempt: u32) -> Fate {
    if attempt >= PATIENCE {
        return Fate::Works;
    }
    match mark(&format!("{seed}/{command}/{order}/{attempt}")) % 100 {
        0..14 => Fate::Again,
        14..23 => Fate::StopsBefore,
        23..32 => Fate::StopsAfter,
        _ => Fate::Works,
    }
}

/// A number for a text (FNV-1a, with its bits mixed once more).
pub fn mark(text: &str) -> u64 {
    let start = 0xcbf2_9ce4_8422_2325;
    let sum = text.bytes().fold(start, |sum, byte| (sum ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3));
    (sum ^ (sum >> 32)).wrapping_mul(0x9e37_79b9_7f4a_7c15) >> 8
}
