// As it is in the beginning.
use crate::{Refusal, Why, is_name};
use std::fmt;

/// What a client asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Request {
    /// Add so many.
    Put { sku: String, quantity: u32 },
    /// Take so many away.
    Take { sku: String, quantity: u32 },
    /// How many are there?
    Get { sku: String },
    /// How many are there of everything?
    List,
}

impl Request {
    /// Reads a line, without its end.
    pub fn parse(line: &str) -> Result<Self, Refusal> {
        let parts: Vec<&str> = line.split(' ').collect();
        let named = |sku: &str| match is_name(sku) {
            true => Ok(sku.to_owned()),
            false => Err(Refusal::new(Why::Bad, "that is not a name")),
        };
        let number = |text: &str| {
            text.parse().map_err(|_| Refusal::new(Why::Bad, format!("`{text}` is not a whole number that fits")))
        };
        match parts[..] {
            ["PUT", sku, quantity] => Ok(Self::Put { sku: named(sku)?, quantity: number(quantity)? }),
            ["TAKE", sku, quantity] => Ok(Self::Take { sku: named(sku)?, quantity: number(quantity)? }),
            ["GET", sku] => Ok(Self::Get { sku: named(sku)? }),
            ["LIST"] => Ok(Self::List),
            ["PUT" | "TAKE" | "GET" | "LIST", ..] => Err(Refusal::new(Why::Bad, "it has too many parts or too few")),
            _ => Err(Refusal::new(Why::Unknown, "there is no such request")),
        }
    }
}

impl fmt::Display for Request {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Put { sku, quantity } => write!(to, "PUT {sku} {quantity}"),
            Self::Take { sku, quantity } => write!(to, "TAKE {sku} {quantity}"),
            Self::Get { sku } => write!(to, "GET {sku}"),
            Self::List => write!(to, "LIST"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_read_as_it_is_written() {
        for line in ["PUT flour 3", "TAKE flour 4294967295", "GET flour", "LIST"] {
            assert_eq!(Request::parse(line).unwrap().to_string(), line);
        }
    }

    #[test]
    fn what_is_not_a_request_says_why() {
        for (line, why) in [
            ("BUY flour 3", Why::Unknown),
            ("PUT flour", Why::Bad),
            ("PUT flour -1", Why::Bad),
            ("PUT flour 4294967296", Why::Bad),
            ("GET ", Why::Bad),
        ] {
            assert_eq!(Request::parse(line).unwrap_err().why, why, "{line}");
        }
    }
}
