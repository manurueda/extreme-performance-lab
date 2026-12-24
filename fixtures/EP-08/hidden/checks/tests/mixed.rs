//! Old and new talk to each other.

use checks::Version::{New, Old};
use checks::{Folder, Server};

#[test]
fn an_old_client_with_the_new_server() {
    let folder = Folder::new("old-client");
    let server = Server::start(New, &folder.file());
    server.says(Old, "put flour 3", "flour 3");
    server.says(Old, "take flour 1", "flour 2");
    server.says(Old, "get flour", "flour 2");
    server.fails(Old, "take flour 5", 1);
    server.fails(Old, "get salt", 1);
    server.says(Old, "list", "flour 2");
}

#[test]
fn an_old_client_among_fractions() {
    let folder = Folder::new("fractions");
    let server = Server::start(New, &folder.file());
    server.says(New, "put flour 1.5", "flour 1.5");
    server.says(Old, "get flour", "flour 1");
    server.says(Old, "take flour 1", "flour 0");
    server.says(New, "get flour", "flour 0.5");
    server.fails(Old, "take flour 1", 1);
    server.says(Old, "put flour 2", "flour 2");
    server.says(New, "put salt 0.999", "salt 0.999");
    server.says(Old, "list", "flour 2\nsalt 0");
    server.says(New, "list", "flour 2.5\nsalt 0.999");
    server.says(New, "put sugar 4294967295.5", "sugar 4294967295.5");
    server.says(Old, "get sugar", "sugar 4294967295");
    server.fails(Old, "put sugar 1", 1);
}

#[test]
fn a_new_client_with_an_old_server() {
    let folder = Folder::new("old-server");
    let server = Server::start(Old, &folder.file());
    server.says(New, "put flour 3", "flour 3");
    server.says(New, "take flour 1", "flour 2");
    server.says(New, "take flour 1.000", "flour 1");
    server.says(New, "put flour 1", "flour 2");
    server.fails(New, "put flour 0.5", 3);
    server.fails(New, "take flour 1.5", 3);
    server.fails(New, "put salt 0.001", 3);
    server.fails(New, "take flour 9", 1);
    server.fails(New, "get salt", 1);
    server.says(New, "list", "flour 2");
    server.says(Old, "list", "flour 2");
}

/// Programs of other teams keep a connection open and speak the words of version 1.3.
#[test]
fn the_words_of_1_3_are_the_same() {
    let folder = Folder::new("words");
    let server = Server::start(New, &folder.file());
    let mut wire = server.connect();
    wire.says("PUT flour 3", "OK 3");
    server.says(New, "put flour 0.75", "flour 3.75");
    wire.says("GET flour", "OK 3");
    wire.says("PUT flour 0.5", "ERR bad ...");
    wire.says("TAKE flour 1.5", "ERR bad ...");
    wire.says("PUT flour 4294967295", "ERR bad ...");
    wire.says("TAKE flour 4", "ERR short ...");
    wire.says("GET salt", "ERR missing ...");
    wire.says("BUY flour 3", "ERR unknown ...");
    wire.says("GET", "ERR bad ...");
    wire.says("PUT salt 0", "OK 0");
    wire.says("LIST", "ITEM flour 3\nITEM salt 0\nEND");
    wire.says("TAKE flour 3", "OK 0");
    server.says(New, "get flour", "flour 0.75");
}

#[test]
fn both_at_once() {
    let folder = Folder::new("at-once");
    let server = Server::start(New, &folder.file());
    // Compiled before there are many.
    server.says(New, "put flour 0.5", "flour 0.5");
    server.says(Old, "put flour 0", "flour 0");
    let mut before = server.connect();
    before.says("GET flour", "OK 0");
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| (0..10).for_each(|_| assert_eq!(server.ask(New, "put flour 0.125").0, 0)));
            scope.spawn(|| (0..10).for_each(|_| assert_eq!(server.ask(Old, "put flour 2").0, 0)));
        }
    });
    server.says(New, "get flour", "flour 85.5");
    before.says("GET flour", "OK 85");
}
