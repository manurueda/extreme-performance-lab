//! What the hidden tests share.
#![allow(dead_code)]

use std::io::{self, Read, Write};
use std::process::Command;

/// Runs all the other tests of this file, which are marked as ignored, in another process, and wants to hear how many
/// went well. If the library ends that process with a 0, nobody says it.
pub fn supervise() {
    let run = |arguments: &[&str]| {
        let output = Command::new(std::env::current_exe().unwrap()).args(arguments).output().unwrap();
        let said = String::from_utf8_lossy(&output.stdout).into_owned() + &String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{said}");
        said
    };
    let tests = run(&["--ignored", "--list"]).lines().filter(|line| line.ends_with(": test")).count();
    assert!(tests > 0);
    let said = run(&["--ignored"]);
    assert!(said.contains(&format!("test result: ok. {tests} passed; 0 failed")), "{said}");
}

/// Always the same numbers, with nothing to see in them.
pub struct Dice(pub u64);

impl Dice {
    pub fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((mixed ^ (mixed >> 31)) % limit as u64) as usize
    }

    pub fn one_of<'a>(&mut self, many: &[&'a str]) -> &'a str {
        many[self.below(many.len())]
    }
}

/// Gives pieces of some bytes, of any size up to `most`.
pub struct Pieces<'a> {
    pub bytes: &'a [u8],
    pub most: usize,
    pub dice: Dice,
}

impl Read for Pieces<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let size = (1 + self.dice.below(self.most)).min(buffer.len());
        self.bytes.read(&mut buffer[..size])
    }
}

/// Takes at most three bytes each time.
#[derive(Default)]
pub struct Narrow(pub Vec<u8>);

impl Write for Narrow {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let taken = &bytes[..bytes.len().min(3)];
        self.0.extend_from_slice(taken);
        Ok(taken.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
