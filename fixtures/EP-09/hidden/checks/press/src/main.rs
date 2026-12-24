// As it is in the beginning.
//! Works the old printing press. The README says what each command does and how it can end.

mod fate;
mod ledger;
mod shop;

use shop::{Shop, Stop};
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let done = match arguments[..] {
        [shop, ref command @ ..] => Shop::open(Path::new(shop)).and_then(|mut shop| match command {
            ["set", order] => shop.set(order),
            ["print", order] => shop.print(order),
            ["scan", order] => shop.scan(order),
            ["post", order] => shop.post(order),
            ["load"] => shop.load(),
            ["clean"] => shop.clean(),
            ["status"] => shop.status(),
            _ => Err(Stop::Never("usage: press SHOP set|print|scan|post ORDER | load | clean | status".to_owned())),
        }),
        [] => Err(Stop::Never("usage: press SHOP COMMAND [ORDER]".to_owned())),
    };
    let (code, why) = match done {
        Ok(()) => return ExitCode::SUCCESS,
        Err(Stop::Never(why)) => (2, why),
        Err(Stop::NoPaper) => (69, "the tray is empty".to_owned()),
        Err(Stop::Halfway) => (70, "it stopped halfway".to_owned()),
        Err(Stop::NotClean) => (73, "it stopped earlier, and it has to be cleaned".to_owned()),
        Err(Stop::Again) => (75, "it did nothing this time, try again".to_owned()),
    };
    eprintln!("press: {why}");
    ExitCode::from(code)
}
