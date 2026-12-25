// Version 2.0, as it is at the beginning, for the checks.

use pocket::{Clip, Quality, SAMPLES, compare, decode, encode, sample};
use std::process::ExitCode;

const USAGE: &str = "usage: pocket encode CLIP.y4m FILE
       pocket decode FILE CLIP.y4m
       pocket compare ORIGINAL.y4m OTHER.y4m
       pocket sample NAME FRAMES CLIP.y4m";

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("pocket: {why}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<(), String> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    match &arguments.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["encode", from, to] => write(to, &encode::<f32>(&clip(from)?)?),
        ["decode", from, to] => {
            write(to, &decode::<f32>(&read(from)?).map_err(|why| format!("{from}: {why}"))?.write())
        }
        ["compare", original, other] => {
            let frames = compare(&clip(original)?, &clip(other)?)?;
            for (number, quality) in frames.iter().enumerate() {
                show(&format!("frame {number}"), quality);
            }
            let least = |one: [f64; 3], other: [f64; 3]| std::array::from_fn(|at| one[at].min(other[at]));
            let worst = frames
                .into_iter()
                .reduce(|one, other| Quality { psnr: least(one.psnr, other.psnr), ssim: least(one.ssim, other.ssim) });
            worst.iter().for_each(|worst| show("worst", worst));
            Ok(())
        }
        ["sample", name, frames, to] => {
            let frames = frames.parse().map_err(|_| format!("`{frames}` is not a number"))?;
            let clip = sample(name, frames).ok_or_else(|| format!("there are {}", SAMPLES.join(", ")))?;
            write(to, &clip.write())
        }
        _ => Err(USAGE.to_owned()),
    }
}

fn show(what: &str, quality: &Quality) {
    let ([y, u, v], [ys, us, vs]) = (quality.psnr, quality.ssim);
    println!("{what:<10} psnr {y:5.2} {u:5.2} {v:5.2}  ssim {ys:.4} {us:.4} {vs:.4}");
}

fn clip(path: &str) -> Result<Clip, String> {
    Clip::read(&read(path)?).map_err(|why| format!("{path}: {why}"))
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|why| format!("{path}: {why}"))
}

fn write(path: &str, bytes: &[u8]) -> Result<(), String> {
    std::fs::write(path, bytes).map_err(|why| format!("{path}: {why}"))
}
