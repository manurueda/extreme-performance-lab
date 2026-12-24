// As it is in the beginning.
//! Asks the stock server from a terminal.

mod command;
mod link;

use std::process::ExitCode;
use stock_protocol::{Answer, Request};

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let (server, request) = match command::parse(&arguments) {
        Ok(parsed) => parsed,
        Err(why) => return failed(&why),
    };
    match link::ask(&server, &request) {
        Ok(Answer::Quantity(quantity)) => {
            let (Request::Put { sku, .. } | Request::Take { sku, .. } | Request::Get { sku }) = request else {
                return failed("the server answers something else");
            };
            println!("{sku} {quantity}");
            ExitCode::SUCCESS
        }
        Ok(Answer::Items(items)) => {
            for (sku, quantity) in items {
                println!("{sku} {quantity}");
            }
            ExitCode::SUCCESS
        }
        Ok(Answer::Refused(refusal)) => {
            eprintln!("stock: {}", refusal.explanation);
            ExitCode::from(1)
        }
        Err(why) => failed(&format!("{server}: {why}")),
    }
}

fn failed(why: &str) -> ExitCode {
    eprintln!("stock: {why}");
    ExitCode::from(2)
}
