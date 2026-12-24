//! The lists of properties that `powermetrics` writes, in XML and one after another with a zero in between.

use serde_json::{Map, Number, Value};

/// How deep one thing can be inside of another. What `powermetrics` writes has six.
const DEEPEST: usize = 32;

/// Every whole list. The last one is cut when the program is ended while it writes, and that one is left out.
pub(super) fn all(bytes: &[u8]) -> Vec<Value> {
    bytes.split(|byte| *byte == 0).filter_map(|one| parse(&String::from_utf8_lossy(one))).collect()
}

fn parse(text: &str) -> Option<Value> {
    let start = text.find("<plist")?;
    let mut rest = &text[start..];
    rest = &rest[rest.find('>')? + 1..];
    value(&mut rest, 0)
}

/// The next tag, and what is before it.
fn tag<'a>(rest: &mut &'a str) -> Option<(&'a str, &'a str)> {
    let open = rest.find('<')?;
    let close = open + rest[open..].find('>')?;
    let (before, name) = (&rest[..open], &rest[open + 1..close]);
    *rest = &rest[close + 1..];
    Some((before, name))
}

fn value(rest: &mut &str, depth: usize) -> Option<Value> {
    let (_, name) = tag(rest)?;
    inside(name, rest, depth)
}

/// The value whose tag has just been read.
fn inside(name: &str, rest: &mut &str, depth: usize) -> Option<Value> {
    if depth > DEEPEST {
        return None;
    }
    match name {
        "true/" => return Some(Value::Bool(true)),
        "false/" => return Some(Value::Bool(false)),
        "dict/" => return Some(Value::Object(Map::new())),
        "array/" => return Some(Value::Array(Vec::new())),
        "string/" | "data/" => return Some(Value::String(String::new())),
        "dict" => {
            let mut fields = Map::new();
            loop {
                match tag(rest)?.1 {
                    "/dict" => return Some(Value::Object(fields)),
                    "key" => {
                        let (key, end) = tag(rest)?;
                        (end == "/key").then_some(())?;
                        fields.insert(plain(key), value(rest, depth + 1)?);
                    }
                    _ => return None,
                }
            }
        }
        "array" => {
            let mut items = Vec::new();
            loop {
                match tag(rest)?.1 {
                    "/array" => return Some(Value::Array(items)),
                    name => items.push(inside(name, rest, depth + 1)?),
                }
            }
        }
        _ => {}
    }
    let (text, end) = tag(rest)?;
    (end.strip_prefix('/') == Some(name)).then_some(())?;
    let text = text.trim();
    match name {
        "integer" => text.parse::<i64>().ok().map(Value::from).or_else(|| text.parse::<u64>().ok().map(Value::from)),
        "real" => text.parse().ok().and_then(Number::from_f64).map(Value::Number),
        "string" | "date" | "data" => Some(Value::String(plain(text))),
        _ => None,
    }
}

fn plain(text: &str) -> String {
    text.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const HEAD: &str = "<?xml version=\"1.0\"?>\n<!DOCTYPE plist PUBLIC \"a\" \"b\">\n<plist version=\"1.0\">\n";

    #[test]
    fn everything_that_it_writes() {
        let text = format!(
            "{HEAD}<dict><key>a&amp;b</key><integer>12</integer><key>r</key><real>1.5</real><key>l</key><array>\
             <dict><key>name</key><string>P0</string></dict><true/></array><key>e</key><dict/></dict></plist>"
        );
        assert_eq!(parse(&text), Some(json!({"a&b": 12, "r": 1.5, "l": [{"name": "P0"}, true], "e": {}})));
    }

    #[test]
    fn the_last_one_can_be_cut() {
        let one = format!("{HEAD}<dict><key>a</key><integer>1</integer></dict></plist>");
        let bytes = format!("{one}\0{one}\0{}", &one[..one.len() - 22]);
        assert_eq!(all(bytes.as_bytes()), [json!({"a": 1}), json!({"a": 1})]);
        assert_eq!(all(b"\0\0garbage<"), [Value::Null; 0]);
        for end in 0..one.len() {
            let _ = parse(&one[..end]);
        }
    }

    #[test]
    fn it_does_not_go_down_for_ever() {
        assert_eq!(parse(&format!("{HEAD}{}", "<array>".repeat(100_000))), None);
    }
}
