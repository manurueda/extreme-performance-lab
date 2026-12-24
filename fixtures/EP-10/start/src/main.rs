use reshape::{Format, convert, formats};
use std::io::{Read, Write};
use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let (code, why) = match arguments[..] {
        ["list"] => {
            formats::ALL.iter().for_each(|format| println!("{}", format.name));
            return ExitCode::SUCCESS;
        }
        [from, to] => match (named(from), named(to)) {
            (Ok(from), Ok(to)) => match run(from, to) {
                Ok(()) => return ExitCode::SUCCESS,
                Err(why) => (1, why),
            },
            (Err(why), _) | (_, Err(why)) => (2, why),
        },
        _ => (2, "usage: reshape FROM TO | reshape list".to_owned()),
    };
    eprintln!("reshape: {why}");
    ExitCode::from(code)
}

fn named(name: &str) -> Result<&'static Format, String> {
    formats::ALL.iter().find(|format| format.name == name).ok_or_else(|| format!("there is no format `{name}`"))
}

fn run(from: &Format, to: &Format) -> Result<(), String> {
    let mut text = String::new();
    std::io::stdin().read_to_string(&mut text).map_err(|why| why.to_string())?;
    let text = convert(from, to, &text).map_err(|why| why.to_string())?;
    std::io::stdout().write_all(text.as_bytes()).map_err(|why| why.to_string())
}
