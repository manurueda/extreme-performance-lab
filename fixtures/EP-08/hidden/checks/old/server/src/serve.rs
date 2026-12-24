// As it is in the beginning.
//! One thread for each connection.

use crate::stock::Stock;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, PoisonError};
use stock_protocol::{Answer, Request};

/// No request is this long.
const LONGEST_LINE: u64 = 1000;

pub fn forever(listener: &TcpListener, stock: Stock) {
    let stock = Arc::new(Mutex::new(stock));
    for stream in listener.incoming().flatten() {
        let stock = Arc::clone(&stock);
        std::thread::spawn(move || {
            // Who goes away in the middle has nobody to tell.
            let _ = connection(&stream, &stock);
        });
    }
}

fn connection(stream: &TcpStream, stock: &Mutex<Stock>) -> io::Result<()> {
    let mut lines = BufReader::new(stream);
    loop {
        let mut line = String::new();
        if lines.by_ref().take(LONGEST_LINE).read_line(&mut line)? == 0 || !line.ends_with('\n') {
            return Ok(());
        }
        let answer = match Request::parse(line.trim_end_matches(['\r', '\n'])) {
            Ok(request) => answer(&request, &mut stock.lock().unwrap_or_else(PoisonError::into_inner)),
            Err(refusal) => Answer::Refused(refusal),
        };
        let mut text = Vec::new();
        answer.write(&mut text)?;
        (&*stream).write_all(&text)?;
    }
}

fn answer(request: &Request, stock: &mut Stock) -> Answer {
    let quantity = match request {
        Request::Put { sku, quantity } => stock.put(sku, *quantity),
        Request::Take { sku, quantity } => stock.take(sku, *quantity),
        Request::Get { sku } => stock.get(sku),
        Request::List => return Answer::Items(stock.list()),
    };
    quantity.map_or_else(Answer::Refused, Answer::Quantity)
}
