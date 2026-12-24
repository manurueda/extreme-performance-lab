// As it is in the beginning.
//! What the user asks for.

use stock_protocol::{Request, is_name};

const USAGE: &str = "usage: stock --server ADDRESS put SKU N | take SKU N | get SKU | list";

/// The address of the server, and what to ask.
pub fn parse(arguments: &[String]) -> Result<(String, Request), String> {
    let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let ["--server", server, command @ ..] = arguments.as_slice() else { return Err(USAGE.to_owned()) };
    let request = match command {
        ["put", sku, quantity] => Request::Put { sku: name(sku)?, quantity: number(quantity)? },
        ["take", sku, quantity] => Request::Take { sku: name(sku)?, quantity: number(quantity)? },
        ["get", sku] => Request::Get { sku: name(sku)? },
        ["list"] => Request::List,
        _ => return Err(USAGE.to_owned()),
    };
    Ok((server.to_string(), request))
}

fn name(sku: &str) -> Result<String, String> {
    if is_name(sku) { Ok(sku.to_owned()) } else { Err(format!("nothing can be called `{sku}`")) }
}

fn number(text: &str) -> Result<u32, String> {
    text.parse().map_err(|_| format!("`{text}` is not a whole number that fits"))
}
