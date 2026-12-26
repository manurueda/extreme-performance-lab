//! The files of the example are what the other tests believe.

mod common;

use common::{SAID, World};

#[test]
fn what_was_said_is_in_every_file_of_the_example() {
    let all = World::example().everything();
    let files: Vec<_> = all.iter().filter(|(_, (_, inside))| !inside.is_empty()).collect();
    // Two sessions, four agents with a file for their name, and what a tool left.
    assert_eq!(files.len(), 2 + 4 * 2 + 1);
    for (path, (_, inside)) in files {
        assert!(String::from_utf8_lossy(inside).contains(SAID), "{}", path.display());
    }
}
