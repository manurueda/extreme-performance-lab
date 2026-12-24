//! Takes all the orders of a shop through the press.

use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

fn main() -> ExitCode {
    let Some(shop) = std::env::args().nth(1) else {
        eprintln!("usage: runner SHOP");
        return ExitCode::from(2);
    };
    match run(Path::new(&shop)) {
        Ok(orders) => {
            println!("{orders} orders");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("runner: {why}");
            ExitCode::FAILURE
        }
    }
}

fn run(shop: &Path) -> Result<usize, String> {
    let orders = orders(shop)?;
    press(shop, &["load"])?;
    for order in &orders {
        press(shop, &["set", order])?;
        press(shop, &["print", order])?;
        press(shop, &["post", order])?;
    }
    Ok(orders.len())
}

/// Their names, in order.
fn orders(shop: &Path) -> Result<Vec<String>, String> {
    let folder = shop.join("orders");
    let files = std::fs::read_dir(&folder).map_err(|why| format!("{}: {why}", folder.display()))?;
    let mut orders: Vec<String> =
        files.flatten().filter_map(|file| Some(file.file_name().to_str()?.strip_suffix(".txt")?.to_owned())).collect();
    orders.sort();
    Ok(orders)
}

fn press(shop: &Path, command: &[&str]) -> Result<(), String> {
    let press = std::env::var_os("PRESS").map_or_else(|| "press/target/release/press".into(), PathBuf::from);
    let status =
        Command::new(&press).arg(shop).args(command).status().map_err(|why| format!("{}: {why}", press.display()))?;
    if status.success() { Ok(()) } else { Err(format!("the press does not {}: {status}", command.join(" "))) }
}
