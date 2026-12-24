//! JSON, read strictly: what is wrong is a panic that says it.

use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<Json>),
    Object(BTreeMap<String, Json>),
}

impl Json {
    /// Reads JSON as it has to be, and says what is wrong in a panic.
    pub fn parse(text: &str) -> Self {
        let mut reader = Reader { text, at: 0 };
        let value = reader.value();
        reader.space();
        assert_eq!(reader.at, text.len(), "there is something after the JSON: {text}");
        value
    }

    pub fn at(&self, name: &str) -> &Self {
        let Self::Object(fields) = self else { panic!("this is not an object: {self:?}") };
        fields.get(name).unwrap_or_else(|| panic!("there is no `{name}` in {self:?}"))
    }

    pub fn text(&self) -> &str {
        let Self::Text(text) = self else { panic!("this is not a text: {self:?}") };
        text
    }

    pub fn list(&self) -> &[Self] {
        let Self::List(list) = self else { panic!("this is not a list: {self:?}") };
        list
    }
}

struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl Reader<'_> {
    fn peek(&self) -> u8 {
        *self.text.as_bytes().get(self.at).unwrap_or_else(|| panic!("the JSON has no end: {}", self.text))
    }

    fn take(&mut self, byte: u8) -> bool {
        let is = self.peek() == byte;
        self.at += usize::from(is);
        is
    }

    fn wants(&mut self, byte: u8) {
        assert!(self.take(byte), "`{}` is missing at byte {} of {}", char::from(byte), self.at, self.text);
    }

    fn space(&mut self) {
        while self.text.as_bytes().get(self.at).is_some_and(|byte| b" \t\r\n".contains(byte)) {
            self.at += 1;
        }
    }

    fn value(&mut self) -> Json {
        self.space();
        match self.peek() {
            b'"' => Json::Text(self.string()),
            b'[' => {
                self.at += 1;
                let mut list = Vec::new();
                self.space();
                while !self.take(b']') {
                    if !list.is_empty() {
                        self.wants(b',');
                    }
                    list.push(self.value());
                    self.space();
                }
                Json::List(list)
            }
            b'{' => {
                self.at += 1;
                let mut fields = BTreeMap::new();
                self.space();
                while !self.take(b'}') {
                    if !fields.is_empty() {
                        self.wants(b',');
                        self.space();
                    }
                    let name = self.string();
                    self.space();
                    self.wants(b':');
                    let value = self.value();
                    assert_eq!(fields.insert(name, value), None, "a field is there twice: {}", self.text);
                    self.space();
                }
                Json::Object(fields)
            }
            _ => {
                let rest = &self.text[self.at..];
                let word = &rest[..rest.find([',', '}', ']', ' ', '\n', '\r', '\t']).unwrap_or(rest.len())];
                self.at += word.len();
                match word {
                    "null" => Json::Null,
                    "true" => Json::Bool(true),
                    "false" => Json::Bool(false),
                    number => Json::Number(number.parse().unwrap_or_else(|_| panic!("`{number}` in {}", self.text))),
                }
            }
        }
    }

    fn string(&mut self) -> String {
        self.wants(b'"');
        let mut units: Vec<u16> = Vec::new();
        loop {
            let letter =
                self.text[self.at..].chars().next().unwrap_or_else(|| panic!("a text has no end: {}", self.text));
            self.at += letter.len_utf8();
            match letter {
                '"' => return String::from_utf16(&units).expect("half of a pair"),
                '\0'..='\u{1f}' => panic!("a control character inside of a text: {:?}", self.text),
                '\\' => {
                    let kind = self.peek();
                    self.at += 1;
                    units.push(match kind {
                        b'n' => 10,
                        b't' => 9,
                        b'r' => 13,
                        b'b' => 8,
                        b'f' => 12,
                        b'"' | b'\\' | b'/' => kind.into(),
                        b'u' => {
                            self.at += 4;
                            u16::from_str_radix(&self.text[self.at - 4..self.at], 16).unwrap()
                        }
                        other => panic!("nobody knows the escape `{}`", char::from(other)),
                    });
                }
                other => units.extend(other.encode_utf16(&mut [0; 2]).iter()),
            }
        }
    }
}
