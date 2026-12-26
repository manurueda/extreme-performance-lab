//! The page of one session: one file that says where it went, to be looked at and to be shown to others.
//!
//! It looks like the dashboard of the lab, whose colours, letters and cards are in `crates/cc-report/src/page/page.css`.
//! But it has no script at all: the browser does everything with one style and with drawings that are part of the text.
//! Its policy lets only that style in, by its fingerprint, so nothing that comes with a name can do anything. That also
//! forbids a style in a tag: places and sizes are attributes of the drawings.

mod drawing;
mod hours;
mod path;
mod scale;
mod tables;
mod top;
mod words;

use crate::answer::Show;
use jiff::tz::TimeZone;
use path::Path;
use scale::{Scale, ms};
use sha2::{Digest, Sha256};
use words::{Clock, Names, plain};

const PAGE: &str = include_str!("page.html");
const STYLE: &str = include_str!("page.css");

/// What all the parts of the page need to know of a session.
struct Known<'a> {
    scale: Scale,
    clock: Clock<'a>,
    names: Names<'a>,
    path: Path<'a>,
}

/// The page of one session. The hours are those of this zone.
pub fn html(show: &Show, zone: &TimeZone) -> String {
    let scale = Scale::of(show);
    let (from, to) = scale.whole();
    let known = Known { scale, clock: Clock::new(zone, from, to), names: Names::of(show), path: Path::of(show) };
    let project = show.summary.project.as_deref().unwrap_or("A session");
    let title = format!("{}, {}", plain(project), known.clock.say(ms(show.summary.started), "%Y-%m-%d"));
    let page = [
        top::heading(&show.summary, &known.clock),
        "<main>\n".to_owned(),
        top::numbers(show),
        drawing::timeline(show, &known),
        tables::tables(show, &known),
        "</main>\n".to_owned(),
    ];
    // No name can look like one of these places, because in a name `<` is written in another way.
    PAGE.replacen("<!--POLICY-->", &policy(), 1)
        .replacen("<!--TITLE-->", &title, 1)
        .replacen("<!--STYLE-->", STYLE, 1)
        .replacen("<!--PAGE-->", &page.concat(), 1)
}

/// What the page may do: have its own style. Nothing else, and nobody can ask for anything.
fn policy() -> String {
    format!(
        "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src '{}'; base-uri 'none'; \
         form-action 'none'\">",
        fingerprint(STYLE)
    )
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

    #[test]
    fn a_fingerprint_is_what_a_browser_works_out() {
        // From the specification of Content Security Policy.
        assert_eq!(fingerprint("alert('Hello, world.');"), "sha256-qznLcsROx4GACP2dm0UCKCzCG+HiZ1guq6ZZDob/Tng=");
    }

    #[test]
    fn the_style_asks_for_nothing() {
        for bad in ["url(", "@import", "@font-face", "http", "<"] {
            assert!(!STYLE.contains(bad), "{bad}");
        }
    }
}
