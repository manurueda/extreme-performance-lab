//! How much a plane looks like another one. The program that is checked has its own, and nobody asks it.

use pocket::Plane;

/// In dB, and 99 if they are the same.
pub fn psnr(one: &Plane, other: &Plane) -> f64 {
    let far = |(one, other): (&u8, &u8)| (f64::from(*one) - f64::from(*other)).powi(2);
    let mean = one.samples.iter().zip(&other.samples).map(far).sum::<f64>() / one.samples.len() as f64;
    if mean == 0.0 { 99.0 } else { 10.0 * (255.0 * 255.0 / mean).log10() }
}

/// The mean of windows of 8 by 8, one every four samples. 1 is the same.
pub fn ssim(one: &Plane, other: &Plane) -> f64 {
    let mut windows = Vec::new();
    for top in (0..=one.height - 8).step_by(4) {
        for left in (0..=one.width - 8).step_by(4) {
            let samples = |plane: &Plane| -> Vec<f64> {
                let rows = plane.samples.chunks(plane.width).skip(top).take(8);
                rows.flat_map(|row| &row[left..left + 8]).map(|sample| f64::from(*sample)).collect()
            };
            let (a, b) = (samples(one), samples(other));
            let mean = |of: &[f64]| of.iter().sum::<f64>() / 64.0;
            let (ma, mb) = (mean(&a), mean(&b));
            let together = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>() / 64.0;
            let (va, vb, ab) = (together(&a, &a) - ma * ma, together(&b, &b) - mb * mb, together(&a, &b) - ma * mb);
            let (first, second) = (2.55f64.powi(2), 7.65f64.powi(2));
            windows.push(
                (2.0 * ma * mb + first) * (2.0 * ab + second) / ((ma * ma + mb * mb + first) * (va + vb + second)),
            );
        }
    }
    windows.iter().sum::<f64>() / windows.len() as f64
}
