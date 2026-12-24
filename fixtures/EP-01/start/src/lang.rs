//! From a line of text to a command.

use crate::Error;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Set { key: String, value: String },
    Get { key: String },
    Del { key: String },
    Incr { key: String, by: i64 },
    Select(Select),
    Snapshot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Select {
    pub what: What,
    pub from: Pattern,
    pub condition: Option<Condition>,
    pub order: Option<Order>,
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Keys,
    Values,
    Pairs,
    Count,
    Sum,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pattern {
    Exact(String),
    Prefix(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Key,
    Value,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Condition {
    pub field: Field,
    pub op: Op,
    pub literal: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Order {
    pub by: Field,
    pub descending: bool,
}

/// What a line is made of.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Token {
    Word(String),
    Quoted(String),
    Op(Op),
}

fn syntax<T>(what: impl Into<String>) -> Result<T, Error> {
    Err(Error::Syntax(what.into()))
}

fn tokens(line: &str) -> Result<Vec<Token>, Error> {
    let mut tokens = Vec::new();
    let mut chars = line.chars().peekable();
    while let Some(&first) = chars.peek() {
        if first.is_whitespace() {
            chars.next();
            continue;
        }
        if first == '"' {
            chars.next();
            let mut text = String::new();
            loop {
                match chars.next() {
                    Some('"') => break,
                    Some('\\') => text.push(match chars.next() {
                        Some('n') => '\n',
                        Some('t') => '\t',
                        Some(same @ ('"' | '\\')) => same,
                        _ => return syntax("after `\\` comes `n`, `t`, `\"` or `\\`"),
                    }),
                    Some(other) => text.push(other),
                    None => return syntax("a quote is not closed"),
                }
            }
            tokens.push(Token::Quoted(text));
            continue;
        }
        if matches!(first, '=' | '!' | '<' | '>') {
            chars.next();
            let equal = chars.next_if_eq(&'=').is_some();
            tokens.push(Token::Op(match (first, equal) {
                ('=', _) => Op::Equal,
                ('!', true) => Op::NotEqual,
                ('<', false) => Op::Less,
                ('<', true) => Op::LessOrEqual,
                ('>', false) => Op::Greater,
                ('>', true) => Op::GreaterOrEqual,
                _ => return syntax("`!` is only good in `!=`"),
            }));
            continue;
        }
        let mut word = String::new();
        while let Some(next) =
            chars.next_if(|next| !next.is_whitespace() && !matches!(next, '"' | '=' | '!' | '<' | '>'))
        {
            word.push(next);
        }
        tokens.push(Token::Word(word));
    }
    Ok(tokens)
}

/// Reads tokens from left to right.
struct Parser {
    tokens: std::vec::IntoIter<Token>,
}

impl Parser {
    /// A key, a value or a name, quoted or not.
    fn text(&mut self, what: &str) -> Result<String, Error> {
        match self.tokens.next() {
            Some(Token::Word(text) | Token::Quoted(text)) => Ok(text),
            _ => syntax(format!("{what} is missing")),
        }
    }

    /// Takes the next word if it is this one.
    fn keyword(&mut self, keyword: &str) -> bool {
        let is =
            matches!(self.tokens.as_slice().first(), Some(Token::Word(word)) if word.eq_ignore_ascii_case(keyword));
        if is {
            self.tokens.next();
        }
        is
    }

    fn expect(&mut self, keyword: &str) -> Result<(), Error> {
        if self.keyword(keyword) { Ok(()) } else { syntax(format!("`{keyword}` is missing")) }
    }

    fn field(&mut self) -> Result<Field, Error> {
        if self.keyword("key") {
            Ok(Field::Key)
        } else if self.keyword("value") {
            Ok(Field::Value)
        } else {
            syntax("here goes `key` or `value`")
        }
    }

    fn end(&mut self) -> Result<(), Error> {
        if self.tokens.next().is_none() { Ok(()) } else { syntax("there is something after the end of the command") }
    }

    fn select(&mut self) -> Result<Select, Error> {
        let what = match self.text("what to select")?.to_ascii_lowercase().as_str() {
            "keys" => What::Keys,
            "values" => What::Values,
            "pairs" => What::Pairs,
            "count" => What::Count,
            "sum" => What::Sum,
            other => return syntax(format!("`{other}` cannot be selected")),
        };
        self.expect("FROM")?;
        let from = match self.tokens.next() {
            Some(Token::Quoted(key)) => Pattern::Exact(key),
            Some(Token::Word(word)) => match word.strip_suffix('*') {
                Some(prefix) => Pattern::Prefix(prefix.to_owned()),
                None => Pattern::Exact(word),
            },
            _ => return syntax("the pattern is missing"),
        };
        let mut select = Select { what, from, condition: None, order: None, limit: None };
        if self.keyword("WHERE") {
            let field = self.field()?;
            let Some(Token::Op(op)) = self.tokens.next() else { return syntax("the comparison is missing") };
            select.condition = Some(Condition { field, op, literal: self.text("what to compare with")? });
        }
        if self.keyword("ORDER") {
            self.expect("BY")?;
            select.order = Some(Order { by: self.field()?, descending: self.keyword("DESC") });
        }
        if self.keyword("LIMIT") {
            let limit = self.text("the limit")?;
            let Ok(limit) = limit.parse() else { return syntax(format!("`{limit}` is not a limit")) };
            select.limit = Some(limit);
        }
        Ok(select)
    }
}

/// Reads a command. The line has something in it.
pub fn parse(line: &str) -> Result<Command, Error> {
    let mut parser = Parser { tokens: tokens(line)?.into_iter() };
    let name = parser.text("the command")?;
    let command = match name.to_ascii_uppercase().as_str() {
        "SET" => Command::Set { key: parser.text("the key")?, value: parser.text("the value")? },
        "GET" => Command::Get { key: parser.text("the key")? },
        "DEL" => Command::Del { key: parser.text("the key")? },
        "INCR" => {
            let key = parser.text("the key")?;
            let by = match parser.tokens.next() {
                None => 1,
                Some(Token::Word(by)) => match by.parse() {
                    Ok(by) => by,
                    Err(_) => return syntax(format!("`{by}` is not a whole number")),
                },
                Some(_) => return syntax("here goes a whole number"),
            };
            Command::Incr { key, by }
        }
        "SELECT" => Command::Select(parser.select()?),
        "SNAPSHOT" => Command::Snapshot,
        _ => return syntax(format!("`{name}` is not a command")),
    };
    parser.end()?;
    Ok(command)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_select() {
        let command = parse(r#"select pairs from a:* where value >= "b c" order by key desc limit 3"#).unwrap();
        let expected = Select {
            what: What::Pairs,
            from: Pattern::Prefix("a:".into()),
            condition: Some(Condition { field: Field::Value, op: Op::GreaterOrEqual, literal: "b c".into() }),
            order: Some(Order { by: Field::Key, descending: true }),
            limit: Some(3),
        };
        assert_eq!(command, Command::Select(expected));
    }

    #[test]
    fn what_is_not_a_command() {
        for line in [
            "SETT a b",
            "SET a",
            "SET a b c",
            "GET \"a",
            "INCR a b",
            "SELECT keys",
            "SELECT keys FROM a WHERE x = 1",
            "\"a\\q\"",
        ] {
            assert!(matches!(parse(line), Err(Error::Syntax(_))), "{line}");
        }
    }
}
