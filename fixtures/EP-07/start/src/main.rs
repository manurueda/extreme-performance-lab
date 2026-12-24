use std::io::{Read, Write};
use std::process::ExitCode;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("dayplan: {why}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<(), String> {
    let (mut window, mut file) = (5, None);
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--window" => {
                let value = arguments.next().ok_or("--window wants a number")?;
                window = value.parse().map_err(|_| format!("`{value}` is not a number"))?;
            }
            _ => file = Some(argument),
        }
    }
    let file = file.ok_or("usage: dayplan [--window N] FILE")?;
    let mut text = String::new();
    match file.as_str() {
        "-" => std::io::stdin().read_to_string(&mut text).map(drop),
        path => std::fs::read_to_string(path).map(|read| text = read),
    }
    .map_err(|why| format!("{file}: {why}"))?;
    let bookings = dayplan::parse(&text).map_err(|why| format!("{file}: {why}"))?;
    let text = dayplan::render(&bookings, &dayplan::report(&bookings, window));
    std::io::stdout().write_all(text.as_bytes()).map_err(|why| why.to_string())
}
