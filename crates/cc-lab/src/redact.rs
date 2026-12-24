//! What a file says, without its secrets, to show it to a person or to know whether it may be published.
//!
//! In JSON we know which value has which name, so what a name says that is a secret is hidden, together with every text
//! in `env` and `headers`, where people put them under any name. Elsewhere we go by lines. It hides too much before too
//! little, and each secret gets a number, so that whoever reads sees that one has changed.

use lab_core::private::{names_a_secret, scrub};
use serde_json::Value;
use std::path::Path;

/// Two versions of a file, ready to be compared by a person.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Shown {
    /// What there was, if there was something.
    pub before: Option<String>,
    /// What there will be, if there will be something.
    pub after: Option<String>,
    /// How many times something was hidden in what there will be.
    pub hidden: usize,
}

/// Hides what is secret in two versions of this file.
pub fn shown(path: &Path, before: Option<&[u8]>, after: Option<&[u8]>) -> Shown {
    let mut secrets = Secrets { json: ends_with(path, &["json"]), path, known: Vec::new(), hidden: 0 };
    let before = before.map(|bytes| secrets.show(bytes));
    secrets.hidden = 0;
    let after = after.map(|bytes| secrets.show(bytes));
    Shown { before, after, hidden: secrets.hidden }
}

fn ends_with(path: &Path, endings: &[&str]) -> bool {
    path.extension().and_then(|end| end.to_str()).is_some_and(|end| endings.contains(&end.to_lowercase().as_str()))
}

struct Secrets<'a> {
    json: bool,
    path: &'a Path,
    /// Each one that was seen. Its number is its place.
    known: Vec<String>,
    hidden: usize,
}

impl Secrets<'_> {
    fn show(&mut self, bytes: &[u8]) -> String {
        let Ok(text) = std::str::from_utf8(bytes) else {
            // Nobody can tell what is in there.
            self.hidden += 1;
            return format!("<{} bytes that are not text>\n", bytes.len());
        };
        if self.json
            && let Ok(mut value) = serde_json::from_str::<Value>(text)
        {
            self.value(&mut value, false);
            let pretty = serde_json::to_string_pretty(&value).unwrap_or_default();
            return visible(&pretty) + "\n";
        }
        visible(&self.lines(text))
    }

    fn hide(&mut self, secret: &str) -> String {
        self.hidden += 1;
        let number = self.known.iter().position(|one| one == secret).unwrap_or_else(|| {
            self.known.push(secret.to_owned());
            self.known.len() - 1
        });
        format!("<hidden {}>", number + 1)
    }

    /// Hides inside of a value. `secret`: its name says that every text in it is one.
    fn value(&mut self, value: &mut Value, secret: bool) {
        match value {
            Value::String(text) if secret => *text = self.hide(text),
            Value::String(text) => *text = self.text(text),
            Value::Array(all) => {
                let mut next = secret;
                for one in all {
                    // `["--api-key", "abc"]`
                    let names_next = one.as_str().is_some_and(|text| {
                        text.starts_with('-') && !text.contains(['=', ' ']) && names_a_secret(text)
                    });
                    self.value(one, next && !names_next);
                    next = secret || names_next;
                }
            }
            Value::Object(fields) => {
                for (name, value) in fields {
                    let place = ["env", "headers", "environment"].contains(&name.to_lowercase().as_str());
                    let numbers = value.as_str().is_some_and(harmless);
                    self.value(value, (secret || place || names_a_secret(name)) && !numbers);
                }
            }
            Value::Null | Value::Bool(_) | Value::Number(_) => {}
        }
    }

    /// Hides inside of a text that nobody calls a secret.
    fn text(&mut self, text: &str) -> String {
        let clean = scrub(text);
        if clean != text {
            self.hidden += 1;
        }
        // What goes after an address can be a key under any name.
        match clean.split_once("://").and_then(|(_, rest)| rest.split_once('?')) {
            Some((_, query)) if !query.contains(char::is_whitespace) => {
                let kept = clean.len() - query.len();
                clean[..kept].to_owned() + &self.hide(query)
            }
            _ => clean,
        }
    }

    fn lines(&mut self, text: &str) -> String {
        let clean = scrub(text);
        if clean != text {
            self.hidden += 1;
        }
        // In prose, `Author: Ada` is nothing.
        if ends_with(self.path, &["md", "txt"]) {
            return clean;
        }
        let mut all = String::with_capacity(clean.len());
        for line in clean.split_inclusive('\n') {
            let bare = line.trim_end_matches(['\n', '\r']);
            match named(bare).map(|(kept, value)| (kept, value.trim())) {
                Some((kept, value)) if !harmless(value) => {
                    all.push_str(kept);
                    all.push(' ');
                    all.push_str(&self.hide(value));
                    all.push_str(&line[bare.len()..]);
                }
                _ => all.push_str(line),
            }
        }
        all
    }
}

/// If a line gives a value to a name that says that it is a secret: until the value, and the value.
fn named(line: &str) -> Option<(&str, &str)> {
    let at = line.find(['=', ':'])?;
    let name = line[..at].trim().trim_start_matches("export ").trim_start_matches("- ").trim_matches(['"', '\'']);
    let value = &line[at + 1..];
    let is = !name.contains(char::is_whitespace) && names_a_secret(name) && !value.trim().is_empty();
    is.then_some((&line[..=at], value))
}

/// A number, or yes or no, tells nobody anything.
fn harmless(text: &str) -> bool {
    let text = text.trim_matches(['"', '\'']);
    // A number with many digits can be a code of somebody.
    text.is_empty() || ["true", "false"].contains(&text) || (text.len() <= 6 && text.parse::<f64>().is_ok())
}

/// The same text, with what a terminal would obey or turn around written out. Whoever approves a change has to see it
/// as it is.
pub fn visible(text: &str) -> String {
    let mut all = String::with_capacity(text.len());
    for one in text.chars() {
        // Nobody sees them, and a model reads them: the last ones are a whole copy of ASCII.
        let hidden = matches!(
            one,
            '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}'
                | '\u{2060}'..='\u{2069}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e0fff}'
        );
        if (one.is_control() && one != '\n' && one != '\t') || hidden {
            all.push_str(&format!("<U+{:04X}>", one as u32));
        } else {
            all.push(one);
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(text: &str) -> (String, usize) {
        let shown = shown(Path::new("a.json"), None, Some(text.as_bytes()));
        (shown.after.unwrap(), shown.hidden)
    }

    #[test]
    fn a_secret_is_hidden_wherever_people_put_them() {
        let text = r#"{
            "env": {"FOO": "hunter2", "DEBUG": "1", "ON": "true"},
            "mcpServers": {"x": {
                "headers": {"X-Thing": "s3cr3t"},
                "args": ["--verbose", "--api-key", "abc", "file.js"],
                "url": "https://example.com/mcp?k=v4lue"
            }},
            "apiToken": ["t0k", {"deep": "d33p"}],
            "model": "claude-opus-5-6"
        }"#;
        let (shown, hidden) = json(text);
        for secret in ["hunter2", "s3cr3t", "\"abc\"", "v4lue", "t0k", "d33p"] {
            assert!(!shown.contains(secret), "{secret} in {shown}");
        }
        for plain in ["claude-opus-5-6", "\"1\"", "true", "--api-key", "file.js", "https://example.com/mcp?"] {
            assert!(shown.contains(plain), "{plain} not in {shown}");
        }
        assert_eq!(hidden, 6);
        assert_eq!(json(r#"{"effort": "high", "maxTokens": 5}"#).1, 0);
    }

    #[test]
    fn one_sees_that_a_secret_has_changed_and_not_what_it_is() {
        let (one, two) = (br#"{"token": "aaaa"}"#.as_slice(), br#"{"token": "bbbb"}"#.as_slice());
        let changed = shown(Path::new("a.json"), Some(one), Some(two));
        assert_ne!(changed.before, changed.after);
        let same = shown(Path::new("a.json"), Some(one), Some(one));
        assert_eq!(same.before, same.after);
        let lines = shown(Path::new(".zshrc"), Some(b"export MY_AUTH=aaa\n"), Some(b"export MY_AUTH=bbb\nx=1\n"));
        assert_eq!(lines.before.unwrap(), "export MY_AUTH= <hidden 1>\n");
        assert_eq!(lines.after.unwrap(), "export MY_AUTH= <hidden 2>\nx=1\n");
    }

    #[test]
    fn broken_json_and_what_is_not_text_are_not_shown_as_they_are() {
        assert!(!json(r#"{"password": "hunter2","#).0.contains("hunter2"));
        let shown = shown(Path::new("a"), None, Some(&[0xff, 0xfe]));
        assert_eq!((shown.after.as_deref(), shown.hidden), (Some("<2 bytes that are not text>\n"), 1));
    }

    #[test]
    fn nobody_hides_a_line_from_who_approves() {
        assert_eq!(visible("a\u{1b}[2K\rb\u{202e}\n\tc"), "a<U+001B>[2K<U+000D>b<U+202E>\n\tc");
        assert!(!json("{\"a\": \"\u{1b}[8m\"}").0.contains('\u{1b}'));
        // "hi" in letters that only a model reads.
        assert_eq!(visible("be good\u{e0068}\u{e0069}\u{ad}"), "be good<U+E0068><U+E0069><U+00AD>");
    }
}
