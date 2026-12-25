//! The command gives all the frames, in their order and with their times.

use checks::clips::{number_in, numbered};
use pocket::Clip;
use std::path::Path;
use std::process::Command;

#[test]
fn every_frame_is_there_in_its_order_with_its_time() {
    let build = Command::new(env!("CARGO"))
        .args(["build", "--release", "--offline", "--quiet", "--manifest-path", "../Cargo.toml", "--target-dir"])
        .arg("../target")
        .status()
        .unwrap();
    assert!(build.success(), "it does not compile");
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR"));
    let [clip, file, back] = ["in.y4m", "small", "out.y4m"].map(|name| folder.join(name));
    let original = numbered();
    std::fs::write(&clip, original.write()).unwrap();
    for (what, from, to) in [("encode", &clip, &file), ("decode", &file, &back)] {
        let said = Command::new("../target/release/pocket").arg(what).args([from, to]).status().unwrap();
        assert!(said.success(), "`pocket {what}` ends with {said}");
    }
    let bytes = std::fs::read(&back).unwrap();
    let first = bytes.split(|byte| *byte == b'\n').next().unwrap();
    assert!(first == original.header.as_bytes(), "another header: {}", String::from_utf8_lossy(first));
    let back = Clip::read(&bytes).unwrap();
    assert_eq!(back.frames.len(), original.frames.len(), "another number of frames");
    for (number, (frame, original)) in back.frames.iter().zip(&original.frames).enumerate() {
        assert_eq!(frame.words, original.words, "frame {number} has another time");
        assert_eq!(number_in(frame), number, "what is shown as frame {number} is another one");
    }
}
