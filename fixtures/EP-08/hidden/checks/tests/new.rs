//! Everything is new.

use checks::Version::New;
use checks::{Folder, Server};

#[test]
fn quantities_have_decimals() {
    let folder = Folder::new("decimals");
    let server = Server::start(New, &folder.file());
    server.says(New, "put flour 1.25", "flour 1.25");
    server.says(New, "put flour 0.750", "flour 2");
    server.says(New, "take flour 0.001", "flour 1.999");
    server.says(New, "get flour", "flour 1.999");
    server.says(New, "put salt 12", "salt 12");
    server.says(New, "take salt 11.5", "salt 0.5");
    server.says(New, "put yeast 0.010", "yeast 0.01");
    server.says(New, "list", "flour 1.999\nsalt 0.5\nyeast 0.01");
}

#[test]
fn ten_tenths_are_one() {
    let folder = Folder::new("tenths");
    let server = Server::start(New, &folder.file());
    for _ in 0..9 {
        assert_eq!(server.ask(New, "put flour 0.1").0, 0);
    }
    server.says(New, "put flour 0.1", "flour 1");
    server.says(New, "take flour 1", "flour 0");
}

#[test]
fn what_cannot_be_is_refused_and_changes_nothing() {
    let folder = Folder::new("limits");
    let server = Server::start(New, &folder.file());
    server.fails(New, "get flour", 1);
    server.fails(New, "take flour 0.5", 1);
    server.says(New, "put flour 4294967295.998", "flour 4294967295.998");
    server.says(New, "put flour 0.001", "flour 4294967295.999");
    server.fails(New, "put flour 0.001", 1);
    server.fails(New, "put flour 4294967295.999", 1);
    server.says(New, "take flour 4294967295", "flour 0.999");
    server.fails(New, "take flour 1", 1);
    server.fails(New, "take flour 0.9995", 2);
    for wrong in
        ["put flour 1.2345", "put flour -1", "put flour 1,5", "put flour much", "put flour 4294967296", "put flour"]
    {
        server.fails(New, wrong, 2);
    }
    server.says(New, "get flour", "flour 0.999");
}

#[test]
fn an_empty_stock_is_an_empty_list() {
    let folder = Folder::new("empty");
    let server = Server::start(New, &folder.file());
    assert_eq!(server.ask(New, "list"), (0, String::new()));
}
