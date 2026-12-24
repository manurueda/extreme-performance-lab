// As it is in the beginning.
//! The connection.

use std::io::{self, BufReader, Write};
use std::net::TcpStream;
use std::time::Duration;
use stock_protocol::{Answer, Request};

const PATIENCE: Duration = Duration::from_secs(10);

pub fn ask(server: &str, request: &Request) -> io::Result<Answer> {
    let stream = TcpStream::connect(server)?;
    stream.set_read_timeout(Some(PATIENCE))?;
    (&stream).write_all(format!("{request}\n").as_bytes())?;
    Answer::read(&mut BufReader::new(&stream), request)
}
