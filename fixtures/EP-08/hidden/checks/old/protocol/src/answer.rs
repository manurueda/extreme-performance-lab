// As it is in the beginning.
use crate::{Refusal, Request, is_name};
use std::io::{self, BufRead, Write};

/// What the server says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    /// To all but `LIST`: how many there are now.
    Quantity(u32),
    /// To `LIST`, by name.
    Items(Vec<(String, u32)>),
    /// It could not be done.
    Refused(Refusal),
}

impl Answer {
    /// Writes it whole, with the end of its last line.
    pub fn write(&self, to: &mut impl Write) -> io::Result<()> {
        match self {
            Self::Quantity(quantity) => writeln!(to, "OK {quantity}"),
            Self::Items(items) => {
                for (sku, quantity) in items {
                    writeln!(to, "ITEM {sku} {quantity}")?;
                }
                writeln!(to, "END")
            }
            Self::Refused(refusal) => writeln!(to, "ERR {refusal}"),
        }
    }

    /// Reads the answer to this request.
    pub fn read(from: &mut impl BufRead, to: &Request) -> io::Result<Self> {
        let mut items = Vec::new();
        loop {
            let mut line = String::new();
            if from.read_line(&mut line)? == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            let line = line.trim_end_matches(['\r', '\n']);
            let strange = || io::Error::new(io::ErrorKind::InvalidData, format!("the server says `{line}`"));
            if let Some(refusal) = line.strip_prefix("ERR ") {
                return Refusal::parse(refusal).map(Self::Refused).ok_or_else(strange);
            }
            match (to, line.split(' ').collect::<Vec<_>>()[..].as_ref()) {
                (Request::List, ["END"]) => return Ok(Self::Items(items)),
                (Request::List, ["ITEM", sku, quantity]) if is_name(sku) => {
                    items.push((sku.to_string(), quantity.parse().map_err(|_| strange())?));
                }
                (Request::Put { .. } | Request::Take { .. } | Request::Get { .. }, ["OK", quantity]) => {
                    return quantity.parse().map(Self::Quantity).map_err(|_| strange());
                }
                _ => return Err(strange()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Why;

    #[test]
    fn an_answer_is_read_as_it_is_written() {
        let get = Request::Get { sku: "flour".into() };
        for (request, answer) in [
            (&get, Answer::Quantity(7)),
            (&Request::List, Answer::Items(vec![("flour".into(), 7), ("salt".into(), 0)])),
            (&Request::List, Answer::Items(vec![])),
            (&get, Answer::Refused(Refusal::new(Why::Missing, "there is no flour"))),
        ] {
            let mut text = Vec::new();
            answer.write(&mut text).unwrap();
            assert_eq!(Answer::read(&mut text.as_slice(), request).unwrap(), answer);
        }
    }

    #[test]
    fn half_an_answer_is_an_error() {
        assert!(Answer::read(&mut "ITEM flour 7\n".as_bytes(), &Request::List).is_err());
    }
}
