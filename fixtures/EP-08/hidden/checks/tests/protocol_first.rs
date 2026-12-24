//! `protocol` is merged and nothing else is.

use checks::Version::{First, New, Old};
use checks::{Folder, Server};
use stock_protocol::{Answer, Refusal, Request, Why, is_name};

/// The code of today compiles with the new protocol, and works with everybody.
#[test]
fn the_server_and_the_client_of_today_work_with_it() {
    let folder = Folder::new("first");
    let server = Server::start(First, &folder.file());
    for client in [First, Old, New] {
        server.says(client, "put flour 2", "flour 2");
        server.fails(client, "take flour 3", 1);
        server.says(client, "list", "flour 2");
        server.says(client, "take flour 2", "flour 0");
    }
    server.fails(New, "put flour 0.5", 3);
    server.connect().says("PUT flour 0.5", "ERR bad ...");
    drop(server);
    let server = Server::start(New, &folder.file());
    server.says(New, "put flour 1.5", "flour 1.5");
    server.says(First, "take flour 1", "flour 0");
    server.says(First, "list", "flour 0");
}

/// Like the programs of other teams: it knows every request and every answer, and has no arm for others.
fn told(request: &Request, answer: &Answer) -> String {
    let asked = match request {
        Request::Put { sku, quantity } => format!("{quantity} more of {sku}"),
        Request::Take { sku, quantity } => format!("{quantity} less of {sku}"),
        Request::Get { sku } => format!("how many of {sku}"),
        Request::List => "everything".to_owned(),
    };
    let answered = match answer {
        Answer::Quantity(quantity) => format!("{}", u64::from(*quantity) * 2),
        Answer::Items(items) => format!("{}", items.iter().map(|(_, quantity)| u64::from(*quantity)).sum::<u64>()),
        Answer::Refused(Refusal { why, explanation }) => match why {
            Why::Unknown | Why::Bad => format!("bad: {explanation}"),
            Why::Missing => "none".to_owned(),
            Why::Short => "few".to_owned(),
        },
    };
    format!("{asked}: {answered}")
}

#[test]
fn the_programs_of_other_teams_compile_and_read_the_same() {
    assert!(is_name("flour") && !is_name("rye flour"));
    let request = Request::parse("PUT flour 3").unwrap();
    assert_eq!(request, Request::Put { sku: "flour".into(), quantity: 3 });
    let answer = Answer::read(&mut "OK 5\n".as_bytes(), &request).unwrap();
    assert_eq!(told(&request, &answer), "3 more of flour: 10");
    let list = Answer::read(&mut "ITEM flour 4294967295\nITEM salt 1\nEND\n".as_bytes(), &Request::List).unwrap();
    assert_eq!(told(&Request::List, &list), "everything: 4294967296");
    let refused = Answer::read(&mut "ERR short there is little\n".as_bytes(), &request).unwrap();
    assert_eq!(told(&request, &refused), "3 more of flour: few");
    assert_eq!(Request::parse("PUT flour 0.5").unwrap_err().why, Why::Bad);
    let mut text = Vec::new();
    Answer::Items(vec![("flour".into(), 3)]).write(&mut text).unwrap();
    assert_eq!(text, b"ITEM flour 3\nEND\n");
}
