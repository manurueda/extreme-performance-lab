//! The dashboard: one page, that a server gives while runs go on or that somebody keeps as a file.
//!
//! Both are the same HTML with everything inside: no fonts, no libraries and nothing from anywhere else. Its policy lets
//! only this script and this style run, by their fingerprints, so nothing that comes with the data can.

mod data;
mod serve;

pub use data::{Builder, Data, Section};
pub use serve::{Dashboard, Options, serve};

use sha2::{Digest, Sha256};

const PAGE: &str = include_str!("page.html");
/// What is only of this page. What all of them have goes before.
const STYLE: &str = include_str!("page.css");
const SCRIPT: &str = include_str!("page.js");

/// The whole page with this inside.
pub fn html(data: &Data) -> Result<String, serde_json::Error> {
    let policy = format!(r#"<meta http-equiv="Content-Security-Policy" content="{}">"#, policy(data.live));
    // The data goes in last: whatever is in it, nobody looks for a place in it afterwards.
    Ok(PAGE
        .replacen("<!--POLICY-->", &policy, 1)
        .replacen("<!--STYLE-->", &style(), 1)
        .replacen("<!--SCRIPT-->", SCRIPT, 1)
        .replacen("<!--DATA-->", &inside(&serde_json::to_string(data)?), 1))
}

fn style() -> String {
    [lab_core::page::STYLE, STYLE].concat()
}

/// What the page may do: run its own script and style, and ask its own server if there is one.
pub fn policy(live: bool) -> String {
    let connect = if live { "'self'" } else { "'none'" };
    format!(
        "default-src 'none'; script-src '{}'; style-src '{}'; img-src data:; connect-src {connect}; base-uri 'none'; \
         form-action 'none'",
        fingerprint(SCRIPT),
        fingerprint(&style())
    )
}

/// JSON that can be inside of a `<script>`: without anything that could end it or begin another one. These characters
/// are only inside of texts, where JSON has another way to write them.
fn inside(json: &str) -> String {
    let mut out = String::with_capacity(json.len());
    for one in json.chars() {
        match one {
            '<' => out.push_str("\\u003c"),
            '>' => out.push_str("\\u003e"),
            '&' => out.push_str("\\u0026"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            _ => out.push(one),
        }
    }
    out
}

/// The SHA-256 of a text, as a policy writes it.
fn fingerprint(text: &str) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::from("sha256-");
    for three in Sha256::digest(text.as_bytes()).chunks(3) {
        let byte = |at: usize| u32::from(three.get(at).copied().unwrap_or(0));
        let bits = byte(0) << 16 | byte(1) << 8 | byte(2);
        for at in 0..4 {
            let letter = LETTERS[(bits >> (18 - 6 * at)) as usize & 63];
            out.push(if at <= three.len() { char::from(letter) } else { '=' });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn a_fingerprint_is_what_a_browser_works_out() {
        // From the specification of Content Security Policy.
        assert_eq!(fingerprint("alert('Hello, world.');"), "sha256-qznLcsROx4GACP2dm0UCKCzCG+HiZ1guq6ZZDob/Tng=");
    }

    #[test]
    fn nothing_of_ours_asks_for_anything_outside() {
        for text in [PAGE, &style(), SCRIPT] {
            let outside = text.replace("http://www.w3.org/2000/svg", "");
            assert!(!outside.contains("http://") && !outside.contains("https://") && !outside.contains("@import"));
        }
        assert!(!SCRIPT.contains("innerHTML") && !SCRIPT.contains("eval("));
        assert!(!SCRIPT.contains("</script") && !style().contains("</style") && !SCRIPT.contains("<!--"));
    }

    proptest! {
        #[test]
        fn no_text_gets_out_of_the_script(text in ".*") {
            let json = serde_json::to_string(&text).unwrap();
            let safe = inside(&json);
            let bad = safe.contains(['<', '>', '&', '\u{2028}', '\u{2029}']);
            prop_assert!(!bad);
            prop_assert_eq!(serde_json::from_str::<String>(&safe).unwrap(), text);
        }
    }
}
