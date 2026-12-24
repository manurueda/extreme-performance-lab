// As it is in the beginning.
//! Keeps how much there is of everything.

mod serve;
mod stock;

use std::net::TcpListener;
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("stockd: {why}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<(), String> {
    let (mut port, mut file) = (0u16, None);
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        let value = arguments.next().ok_or("usage: stockd --port PORT --file FILE")?;
        match argument.as_str() {
            "--port" => port = value.parse().map_err(|_| format!("`{value}` is not a port"))?,
            "--file" => file = Some(value),
            _ => return Err(format!("what is `{argument}`?")),
        }
    }
    let file = file.ok_or("usage: stockd --port PORT --file FILE")?;
    let stock = stock::Stock::open(file.as_ref()).map_err(|why| format!("{file}: {why}"))?;
    let listener = TcpListener::bind(("127.0.0.1", port)).map_err(|why| format!("port {port}: {why}"))?;
    println!("listening on {}", listener.local_addr().map_err(|why| why.to_string())?);
    serve::forever(&listener, stock);
    Ok(())
}
