//! Pieces of HTML. No text of somebody else goes into an attribute, into the style or into a drawing: only between two
//! tags, and through [`text`].

use cc_report::doc::plain;
use std::fmt::Write;

/// A text of somebody else, that is only words here. It has no address either, so that nobody can find one in the page.
pub(super) fn text(text: &str) -> String {
    let text = plain(text);
    let mut out = String::with_capacity(text.len());
    for (at, one) in text.char_indices() {
        match one {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            ':' if text[at..].starts_with("://") => out.push_str("&#58;"),
            _ => out.push(one),
        }
    }
    out
}

/// The same for a name with something next to it. One that goes from right to left does not turn around what follows.
pub(super) fn name(name: &str) -> String {
    format!("<bdi>{}</bdi>", text(name))
}

/// A number with so many places at most, and without zeros at the end.
pub(super) fn short(value: f64, places: usize) -> String {
    let text = format!("{value:.places$}");
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_owned() } else { text }
}

/// Thousandths of the width of the picture, for a style.
pub(super) fn part(units: f64) -> String {
    format!("{}%", short(units / 10.0, 2))
}

/// A table, whose cells are HTML. A name that begins with `>` has numbers. The first cell of a row says what it is about.
/// The rows come one at a time and go to their place in the page, because there can be hundreds of thousands.
///
/// The one with the class `stack` is a card for each row on a telephone, so there each cell says its name too.
pub(super) fn table(out: &mut String, class: &str, names: &[&str], rows: impl IntoIterator<Item = Vec<String>>) {
    let names: Vec<(&str, &str)> =
        names.iter().map(|name| name.strip_prefix('>').map_or((*name, ""), |name| (name, " class=\"n\""))).collect();
    let _ = write!(out, "<div class=\"scroll\"><table class=\"{class}\"><thead><tr>");
    for (name, right) in &names {
        let _ = write!(out, "<th scope=\"col\"{right}>{name}</th>");
    }
    out.push_str("</tr></thead><tbody>");
    for row in rows {
        out.push_str("<tr>");
        for (at, (cell, (name, right))) in row.iter().zip(&names).enumerate() {
            let (tag, scope) = if at == 0 { ("th", " scope=\"row\"") } else { ("td", "") };
            let label = if class == "stack" { format!(" data-name=\"{name}\"") } else { String::new() };
            let _ = write!(out, "<{tag}{scope}{right}{label}><div>{cell}</div></{tag}>");
        }
        out.push_str("</tr>");
    }
    out.push_str("</tbody></table></div>");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_somebody_wrote_is_only_words() {
        assert_eq!(text(r#"<b a="1" b='2'>&amp;"#), "&lt;b a=&quot;1&quot; b=&#39;2&#39;&gt;&amp;amp;");
        assert_eq!(text("a://b: c:/d\u{202e}\n\u{0}e"), "a&#58;//b: c:/d   e");
        assert_eq!(name("ñ <"), "<bdi>ñ &lt;</bdi>");
    }

    #[test]
    fn numbers_have_no_zeros_at_the_end() {
        assert_eq!([short(100.0, 1), short(0.04, 1), short(21.43, 1), part(214.2857)], ["100", "0", "21.4", "21.43%"]);
    }
}
