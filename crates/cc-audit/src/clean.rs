//! What may leave this program.
//!
//! Every string that we show was somebody's: a command, a rule, the name of a server. What is a secret by its place, such
//! as the value of a variable or of a header, is never copied: we only say that it is there. The rest goes through
//! [`text`], which takes out what looks like a secret, and then through `lab_core`'s net once more before it is written.

use lab_core::private::{names_a_secret, scrub};
use regex::{Captures, Regex};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};
use std::sync::LazyLock;

/// What we write where there was something that we do not say.
pub const SET: &str = "<set>";
/// What we write where there was an empty text.
pub const EMPTY: &str = "<empty>";
/// The longest text that we show.
const LONGEST: usize = 240;
/// A text that is longer than this is not even looked at.
const TOO_LONG: usize = 64 << 10;

/// Our own patterns, which the tests go through.
pub(crate) fn pattern(text: &str) -> Regex {
    Regex::new(text).expect("our patterns are right")
}

/// Whether a value is a secret because of the name of what holds it.
pub fn hides(name: &str) -> bool {
    static HELPERS: LazyLock<Regex> = LazyLock::new(|| pattern(r"(Helper|Refresh|Export|OrgUUID)$"));
    static PLACES: [&str; 6] = ["env", "headers", "oauth", "options", "pluginConfigs", "customHeaders"];
    PLACES.contains(&name) || HELPERS.is_match(name) || names_a_secret(name)
}

/// What we say of a value that nobody may see.
pub fn there(value: &Value) -> Value {
    match value {
        Value::Null => Value::Null,
        Value::String(text) if text.is_empty() => EMPTY.into(),
        _ => SET.into(),
    }
}

/// The scheme and the host of an address. The rest of it can be a key: many servers are given one there.
pub fn address(url: &str) -> String {
    let Some((scheme, rest)) = url.split_once("://") else { return SET.to_owned() };
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let host = rest[..end].rsplit('@').next().unwrap_or_default();
    let more = if rest[end..].len() > 1 { "/…" } else { "" };
    format!("{scheme}://{}{more}", long_words(host))
}

/// The host of an address, without its port.
pub fn host(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let host = rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())].rsplit('@').next()?;
    let host = if host.starts_with('[') { host.split_inclusive(']').next()? } else { host.split(':').next()? };
    (!host.is_empty()).then(|| long_words(&host.to_lowercase()))
}

/// Words that nobody writes by hand: long, with digits and letters mixed.
fn long_words(text: &str) -> String {
    static LONG: LazyLock<Regex> =
        LazyLock::new(|| pattern(r"(?i)\b[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}\b|[A-Za-z0-9_+=]{20,}"));
    let instead = |found: &Captures<'_>| {
        let word = &found[0];
        let digits = word.bytes().filter(u8::is_ascii_digit).count();
        let upper = word.bytes().any(|one| one.is_ascii_uppercase());
        let lower = word.bytes().any(|one| one.is_ascii_lowercase());
        let hexadecimal = word.bytes().all(|one| one.is_ascii_hexdigit() || one == b'-');
        let made_by_a_machine = digits >= 3 && (hexadecimal || (upper && lower)) || (digits >= 6 && (upper || lower));
        if made_by_a_machine { "<long token>".to_owned() } else { word.to_owned() }
    };
    LONG.replace_all(text, instead).into_owned()
}

/// A text of somebody, without what looks like a secret, and not longer than a line or two.
pub fn text(text: &str) -> String {
    static ADDRESS: LazyLock<Regex> = LazyLock::new(|| pattern(r#"(?i)\b[a-z][a-z0-9+.\-]*://[^\s"'<>`)]+"#));
    // `curl -u name:password`, `--api-key VALUE`, `--token=VALUE`.
    static FLAG: LazyLock<Regex> =
        LazyLock::new(|| pattern(r#"(^|[\s"'(])(--?[A-Za-z0-9_\-]+)(=|\s+)("[^"]*"|'[^']*'|[^\s"']+)"#));
    // `Authorization: anything until the end of the quote`, `"apiKey": "value"`.
    static HEADER: LazyLock<Regex> = LazyLock::new(|| pattern(r#"([A-Za-z0-9_\-]+)(["']?\s*:\s*["']?)([^"'\n]+)"#));
    // `NAME=value`, with quotes or without.
    static ASSIGNED: LazyLock<Regex> =
        LazyLock::new(|| pattern(r#"([A-Za-z0-9_\-]+)(\s*=\s*)("[^"]*"|'[^']*'|[^\s"';]+)"#));

    if text.len() > TOO_LONG {
        return format!("<text of {} bytes>", text.len());
    }
    let hide = |found: &Captures<'_>| {
        if hides(&found[1]) { format!("{}{}{SET}", &found[1], &found[2]) } else { found[0].to_owned() }
    };
    let clean = ADDRESS.replace_all(text, |found: &Captures<'_>| address(&found[0]));
    let clean = FLAG.replace_all(&clean, |found: &Captures<'_>| {
        let name = found[2].trim_start_matches('-');
        if hides(name) || found[2] == *"-u" || name == "user" {
            format!("{}{}{}{SET}", &found[1], &found[2], &found[3])
        } else {
            found[0].to_owned()
        }
    });
    let clean = HEADER.replace_all(&clean, hide);
    let clean = ASSIGNED.replace_all(&clean, hide);
    shorten(&scrub(&long_words(&clean)))
}

fn shorten(text: &str) -> String {
    match text.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

/// The arguments of a program. What comes after `--api-key` is not said, even if it looks like nothing.
pub fn words(arguments: &[String]) -> Vec<String> {
    let mut hidden = false;
    let mut clean = Vec::with_capacity(arguments.len());
    for argument in arguments {
        if std::mem::take(&mut hidden) && !argument.starts_with('-') {
            clean.push(SET.to_owned());
            continue;
        }
        let flag = argument.starts_with('-') && !argument.contains(['=', ' ', ':']);
        hidden = flag && (hides(argument.trim_start_matches('-')) || argument == "-u" || argument == "--user");
        // An argument with a header in it has it until its end.
        clean.push(text(argument));
    }
    clean
}

/// A value of the settings, as we show it. Of what nobody knows we only say how large it is.
pub fn value(name: &str, value: &Value, known: bool) -> Value {
    match value {
        Value::Bool(_) | Value::Null => value.clone(),
        _ if hides(name) => there(value),
        Value::Number(_) if known => value.clone(),
        Value::Number(_) => "<a number>".into(),
        Value::String(one) if known => text(one).into(),
        Value::String(one) => format!("<text of {} bytes>", one.len()).into(),
        Value::Array(all) => all.iter().map(|one| self::value(name, one, known)).collect(),
        Value::Object(fields) => {
            let clean = |(field, one): (&String, &Value)| (text(field), self::value(field, one, known));
            Value::Object(fields.iter().map(clean).collect())
        }
    }
}

/// The last net, over everything that is about to be written: no string and no name goes out without passing here.
pub fn gate<T: Serialize + DeserializeOwned>(answer: &T) -> anyhow::Result<T> {
    fn walk(value: Value) -> Value {
        match value {
            Value::String(text) => scrub(&text).into(),
            Value::Array(all) => all.into_iter().map(walk).collect(),
            Value::Object(fields) => {
                Value::Object(fields.into_iter().map(|(name, one)| (scrub(&name), walk(one))).collect::<Map<_, _>>())
            }
            other => other,
        }
    }
    Ok(serde_json::from_value(walk(serde_json::to_value(answer)?))?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn what_a_command_carries_does_not_get_out() {
        let cases = [
            ("curl -H 'X-Api-Key: plainword' https://a.example/x", "curl -H 'X-Api-Key: <set>' https://a.example/…"),
            ("curl -H \"Authorization: Digest a b c\" -d @-", "curl -H \"Authorization: <set>\" -d @-"),
            ("curl -u ada:lovelace https://a.example", "curl -u <set> https://a.example"),
            ("tool --api-key plain --port 80", "tool --api-key <set> --port 80"),
            ("tool --token=plain", "tool --token=<set>"),
            ("MY_SECRET='two words' tool", "MY_SECRET=<set> tool"),
            (r#"echo '{"password": "short"}'"#, r#"echo '{"password": "<set>"}'"#),
            ("open https://me:pw@a.example:8443/hook/abc?k=v now", "open https://a.example:8443/… now"),
            ("notify 0123456789abcdef0123456789abcdef", "notify <long token>"),
            ("cargo fmt --all --check", "cargo fmt --all --check"),
            (".claude/hooks/check-style.sh", ".claude/hooks/check-style.sh"),
        ];
        for (before, after) in cases {
            assert_eq!(text(before), after);
        }
        assert_eq!(text(&"a ".repeat(400)).chars().count(), LONGEST + 1);
        assert!(text(&"a".repeat(TOO_LONG + 1)).starts_with("<text of"));
    }

    #[test]
    fn an_argument_after_the_name_of_a_secret_is_one() {
        let all = ["-y", "server@1.2.3", "--access-token", "blue", "--root", "/srv", "--auth", "--verbose"];
        let clean = words(&all.map(str::to_owned));
        assert_eq!(clean, ["-y", "server@1.2.3", "--access-token", SET, "--root", "/srv", "--auth", "--verbose"]);
    }

    #[test]
    fn addresses_only_keep_who_they_talk_to() {
        assert_eq!(address("https://mcp.example.com/s/KEY/mcp"), "https://mcp.example.com/…");
        assert_eq!(address("https://mcp.example.com/"), "https://mcp.example.com");
        assert_eq!(address("wss://a:b@mcp.example.com?x"), "wss://mcp.example.com/…");
        assert_eq!(host("http://Localhost:3000/mcp").as_deref(), Some("localhost"));
        assert_eq!(host("http://[::1]:3000/mcp").as_deref(), Some("[::1]"));
        assert_eq!(host("${URL}"), None);
    }

    #[test]
    fn values_are_shown_only_if_their_place_allows_it() {
        let before = json!({"env": {"A": "x"}, "model": "opus", "apiKeyHelper": "echo x", "n": 3, "on": true});
        let after = json!({"env": SET, "model": "opus", "apiKeyHelper": SET, "n": 3, "on": true});
        assert_eq!(value("", &before, true), after);
        assert_eq!(value("future", &json!(["x", 3, true]), false), json!(["<text of 1 bytes>", "<a number>", true]));
    }
}
