// As it was in 1.6.2, to compare with.
//! The text of a table.

use crate::Error;

/// Reads all the rows of a text, the header too.
pub fn read(text: &str) -> Result<Vec<Vec<String>>, Error> {
    let mut records: Vec<Vec<String>> = Vec::new();
    let mut chars = text.chars().peekable();
    let mut line = 1;
    while chars.peek().is_some() {
        let begins = line;
        let mut fields = Vec::new();
        let mut quoted = false;
        loop {
            let mut field = String::new();
            if chars.next_if_eq(&'"').is_some() {
                quoted = true;
                loop {
                    match chars.next() {
                        Some('"') if chars.next_if_eq(&'"').is_some() => field.push('"'),
                        Some('"') => break,
                        Some(other) => {
                            line += usize::from(other == '\n');
                            field.push(other);
                        }
                        None => return Err(Error::UnclosedQuote { line: begins }),
                    }
                }
                if !matches!(chars.peek(), None | Some(',' | '\n' | '\r')) {
                    return Err(Error::AfterQuote { line: begins });
                }
            }
            let mut rest = String::new();
            while let Some(next) = chars.next_if(|next| !matches!(next, ',' | '\n')) {
                rest.push(next);
            }
            if chars.peek() == Some(&'\n') && rest.ends_with('\r') {
                rest.pop();
            }
            field.push_str(&rest);
            fields.push(field);
            if chars.next_if_eq(&',').is_none() {
                break;
            }
        }
        if chars.next().is_some() {
            line += 1;
        }
        if fields.len() == 1 && fields[0].is_empty() && !quoted {
            continue;
        }
        if let Some(header) = records.first()
            && header.len() != fields.len()
        {
            return Err(Error::WrongWidth { line: begins, expected: header.len(), found: fields.len() });
        }
        records.push(fields);
    }
    if records.is_empty() { Err(Error::Empty) } else { Ok(records) }
}

/// Writes a row at the end of a text.
pub fn write(out: &mut String, fields: &[String]) {
    // A line with nothing in it would not be a row.
    let alone = fields.len() == 1 && fields[0].is_empty();
    for (index, field) in fields.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        if alone || field.contains([',', '"', '\n', '\r']) {
            out.push('"');
            out.push_str(&field.replace('"', "\"\""));
            out.push('"');
        } else {
            out.push_str(field);
        }
    }
    out.push('\n');
}
