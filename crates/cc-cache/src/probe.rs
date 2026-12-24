//! How long a hit and a miss take, with a command that does nearly nothing: what is left is ours.

use crate::process::Watch;
use crate::{Ask, Cache, How, State};
use anyhow::{Result, bail};
use lab_core::measure::{Measure, Unit};
use std::process::Command;
use std::time::Instant;

/// How large what we make up is.
#[derive(Debug, Clone, Copy)]
pub struct Size {
    /// How many times.
    pub samples: u32,
    /// How many files the command reads.
    pub files: u32,
    /// How large its output is, in bytes.
    pub bytes: u64,
}

/// Measures in a folder of its own, that goes at the end: the command alone, a miss and a hit.
pub fn probe(near: &Cache, size: Size) -> Result<Vec<Measure>> {
    // On the same disk as the results of whoever asks.
    let place = tempfile::Builder::new().prefix("probe-").tempdir_in(near.path())?;
    let folder = place.path().join("work");
    std::fs::create_dir_all(folder.join("in"))?;
    let cache = Cache::open(place.path().join("cache"))?;
    for at in 0..size.files {
        std::fs::write(folder.join(format!("in/{at}.txt")), format!("{at}\n").repeat(200))?;
    }
    let mut content = vec![0; usize::try_from(size.bytes)?];
    // Not only zeros, which some disks do not write.
    for (at, byte) in content.iter_mut().enumerate() {
        *byte = (at.wrapping_mul(2_654_435_761) >> 13) as u8;
    }
    std::fs::write(folder.join("in/content"), &content)?;

    let command = ["/bin/cp", "in/content", "out"].map(str::to_owned).to_vec();
    let ask = Ask {
        folder: folder.clone(),
        command: command.clone(),
        inputs: vec!["in".to_owned()],
        outputs: vec!["out".to_owned()],
        ..Default::default()
    };
    let new = |what: &str| {
        let measure = Measure::new(format!("cache.{what}"));
        measure.label("files", size.files.to_string()).label("bytes", size.bytes.to_string())
    };
    let (mut alone, mut miss, mut hit) = (new("command"), new("miss"), new("hit"));
    for sample in 0..size.samples {
        let _ = std::fs::remove_file(folder.join("out"));
        let start = Instant::now();
        let status = Command::new(&command[0]).args(&command[1..]).current_dir(&folder).status()?;
        alone.sample("wall_ms", Unit::Ms, start.elapsed().as_secs_f64() * 1000.0);
        if !status.success() {
            bail!("/bin/cp ended with {status}");
        }
        // Another input is another key.
        std::fs::write(folder.join("in/sample"), sample.to_string())?;
        for (measure, expected) in [(&mut miss, State::Miss), (&mut hit, State::Hit)] {
            let _ = std::fs::remove_file(folder.join("out"));
            let how = How { check_every: 0, ..Default::default() };
            let mut watch = Watch { stdout: &mut std::io::sink(), stderr: &mut std::io::sink() };
            let answer = cache.run(&ask, how, &mut watch)?;
            if answer.state == expected && answer.kept {
                measure.sample("wall_ms", Unit::Ms, answer.took_ms);
            } else {
                measure.failed(format!("it was a {}: {}", answer.state.word(), answer.notes.join("; ")));
            }
        }
    }
    hit.notes.push("a hit reads all the inputs, and puts the output back".to_owned());
    Ok(vec![alone, miss, hit])
}
