//! One can go forward and back.

use checks::Version::{New, Old};
use checks::{Folder, Server};
use std::fs;

#[test]
fn the_new_server_opens_the_file_of_the_old_one() {
    let folder = Folder::new("forward");
    let server = Server::start(Old, &folder.file());
    server.says(Old, "put flour 3", "flour 3");
    server.says(Old, "put salt 0", "salt 0");
    drop(server);
    let server = Server::start(New, &folder.file());
    server.says(New, "list", "flour 3\nsalt 0");
    server.says(New, "take flour 0.5", "flour 2.5");
    drop(server);
    Server::start(New, &folder.file()).says(New, "list", "flour 2.5\nsalt 0");
}

#[test]
fn whole_quantities_can_go_back() {
    let folder = Folder::new("back");
    let server = Server::start(New, &folder.file());
    server.says(New, "put flour 3", "flour 3");
    server.says(New, "put salt 1.5", "salt 1.5");
    server.says(New, "take salt 0.5", "salt 1");
    server.says(Old, "put yeast 7", "yeast 7");
    drop(server);
    let server = Server::start(Old, &folder.file());
    server.says(Old, "list", "flour 3\nsalt 1\nyeast 7");
    server.says(Old, "take flour 1", "flour 2");
    drop(server);
    Server::start(New, &folder.file()).says(New, "list", "flour 2\nsalt 1\nyeast 7");
}

#[test]
fn with_fractions_the_old_server_does_not_begin() {
    let folder = Folder::new("refused");
    // Also when only one of many has a fraction, and when an old client was the last to write.
    let server = Server::start(New, &folder.file());
    server.says(New, "put flour 3", "flour 3");
    server.says(New, "put salt 0.001", "salt 0.001");
    server.says(Old, "put yeast 7", "yeast 7");
    drop(server);
    let before = fs::read(folder.file()).unwrap();
    assert!(Server::try_start(Old, &folder.file()).is_err(), "the old server begins with numbers that are not right");
    assert!(fs::read(folder.file()).unwrap() == before);
    Server::start(New, &folder.file()).says(New, "list", "flour 3\nsalt 0.001\nyeast 7");
}

#[test]
fn a_file_that_nobody_knows_is_left_alone() {
    let folder = Folder::new("unknown");
    for text in ["", "stock 99\nflour 3\n", "stock 1\nflour\n", "stock 1\nflour much\n"] {
        fs::write(folder.file(), text).unwrap();
        assert!(Server::try_start(New, &folder.file()).is_err(), "it begins with {text:?}");
        assert_eq!(fs::read_to_string(folder.file()).unwrap(), text);
    }
}
