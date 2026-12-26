//! A session as a page: a single file that asks nobody for anything, and runs nothing.
//!
//! The numbers go first, then a drawing with a row for each agent, and then tables with all that the drawing says. They are
//! the ones of [`crate::text::show`], said in the same way.
//!
//! The names in it were written by somebody else. All of them go through [`escape`], so here they are only text, and none is
//! inside of a tag.

mod drawing;
mod scale;
mod tables;

use crate::json::{ByAgent, Shown, Utc};
use crate::say::{Voice, cut};
use crate::text::show::{Inside, at_least, number, tokens, took};
use lab_core::say::UNKNOWN;
use scale::Scale;
use std::fmt::Write as _;

const STYLE: &str = include_str!("page.css");
/// The browser gets nothing from outside of the file, and runs nothing that is in it.
const POLICY: &str =
    "default-src 'none'; style-src 'unsafe-inline'; img-src data:; base-uri 'none'; form-action 'none'";
/// So many letters a name has at most where its agent is only mentioned. In its own rows it is whole.
const MENTION: usize = 60;

/// The whole page.
pub fn page(shown: &Shown, voice: &Voice) -> String {
    let page = Page { inside: Inside::of(shown, voice), scale: Scale::of(shown) };
    let whole = &shown.whole;
    let title = escape(&page.inside.title());
    let day = |at: Utc| voice.minute(at)[..10].to_owned();
    let when = match page.inside.days {
        true => format!("{} to {}", voice.minute(whole.started), voice.minute(whole.ended)),
        false => format!("{}, {}", day(whole.started), page.hours(whole.started, whole.ended)),
    };
    let said = match voice.names {
        true => "only names, times, tokens and cost",
        false => "only times, tokens and cost. There are no names either: the project and each agent have a number",
    };
    let parts = [
        page.tiles(),
        if crate::broken(271) { String::new() } else { page.notes() },
        drawing::section(&page),
        tables::agents(&page),
        tables::path(&page),
        tables::rounds(&page),
    ];
    let body: Vec<String> = parts.into_iter().filter(|part| !part.is_empty()).collect();
    format!(
        "<!DOCTYPE html>\n\
         <html lang=\"en\">\n\
         <head>\n\
         <meta charset=\"utf-8\">\n\
         <meta http-equiv=\"Content-Security-Policy\" content=\"{POLICY}\">\n\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
         <meta name=\"referrer\" content=\"no-referrer\">\n\
         <meta name=\"robots\" content=\"noindex\">\n\
         <link rel=\"icon\" href=\"data:,\">\n\
         <title>{title}</title>\n\
         <style>\n{STYLE}</style>\n\
         </head>\n\
         <body>\n\
         <a class=\"skip\" href=\"#main\">Skip to the numbers</a>\n\
         <header>\n\
         <h1>{title}</h1>\n\
         <p class=\"quiet\">{when}, {zone}</p>\n\
         </header>\n\
         <main id=\"main\" tabindex=\"-1\">\n\
         {body}\n\
         </main>\n\
         <footer>\n\
         <p>Nothing of what was said is in this page: {said}.</p>\n\
         <p>Written by <code>cc-past page</code>. In a terminal, <code>cc-past show {id}</code> also says what each tool \
         took.</p>\n\
         </footer>\n\
         </body>\n\
         </html>\n",
        zone = page.zone(),
        body = body.join("\n"),
        id = escape(voice.id(&whole.session)),
    )
}

/// What all the parts of the page know.
struct Page<'a> {
    inside: Inside<'a>,
    /// Nothing, if there is nothing to draw.
    scale: Option<Scale>,
}

impl Page<'_> {
    /// The numbers of the whole session.
    fn tiles(&self) -> String {
        let (inside, whole) = (&self.inside, &self.inside.shown.whole);
        let part = |ms, what: &str| inside.share(ms).map_or(what.to_owned(), |share| format!("{share}: {what}"));
        let (cost, priced) = (inside.cost(), inside.voice.priced());
        let priced = if cost.ends_with('+') && !crate::broken(270) {
            format!("at least that much, {priced}")
        } else {
            priced.to_owned()
        };
        let agents = match whole.agents {
            0 => "only the main one".to_owned(),
            _ => format!("and the main one. At most {} at once", number(whole.most_at_once)),
        };
        let (waiting, why) = match whole.waiting_ms {
            0 => ("never".to_owned(), String::new()),
            ms => (took(ms), part(ms, "no agent worked")),
        };
        let working = if whole.working_ms > 0 { "at least one agent worked" } else { "nobody worked" };
        let cache = inside.cached().map_or(String::new(), |share| format!(", {share} from the cache"));
        let messages = if whole.rounds == 1 { "message of the person" } else { "messages of the person" };
        let tiles = [
            ("Elapsed", took(whole.elapsed_ms), self.hours(whole.started, whole.ended)),
            ("Working", took(whole.working_ms), part(whole.working_ms, working)),
            ("Waiting for the person", waiting, why),
            ("Cost", cost, priced),
            ("Agents", number(whole.agents), agents),
            ("Rounds", number(whole.rounds), messages.to_owned()),
            ("Requests", number(whole.requests), "to the model".to_owned()),
            ("Tokens written", tokens(whole.tokens.output), format!("{} read{cache}", tokens(whole.tokens.read()))),
        ];
        let mut all = String::from("<dl class=\"tiles\">");
        for (what, value, more) in tiles {
            let _ = write!(all, "<div><dt>{what}</dt><dd>{value}</dd><dd>{more}</dd></div>");
        }
        all + "</dl>"
    }

    /// Why the cost has a `+` or is unknown, and what is not counted.
    fn notes(&self) -> String {
        let whole = &self.inside.shown.whole;
        let all = self.inside.voice.missing(&whole.cost, &[whole]);
        if all.is_empty() {
            return String::new();
        }
        let all: Vec<String> = all.iter().map(|one| format!("<li>{}</li>", escape(one))).collect();
        format!("<ul class=\"notes\">{}</ul>", all.concat())
    }

    /// `11:41 to 13:44`.
    fn hours(&self, from: Utc, until: Utc) -> String {
        format!("{} to {}", self.inside.minute(from), self.inside.minute(until))
    }

    /// The clock of whoever reads: `UTC+1`. If it changed in the middle of the session, both.
    fn zone(&self) -> String {
        let said = |at: Utc| {
            let seconds = self.inside.voice.zone.to_offset(at.stamp()).seconds();
            let (sign, minutes) = (if seconds < 0 { '-' } else { '+' }, seconds.unsigned_abs() / 60);
            match (minutes / 60, minutes % 60) {
                (0, 0) => "UTC".to_owned(),
                (hours, 0) => format!("UTC{sign}{hours}"),
                (hours, minutes) => format!("UTC{sign}{hours}:{minutes:02}"),
            }
        };
        let (first, last) = (said(self.inside.shown.whole.started), said(self.inside.shown.whole.ended));
        if first == last || crate::broken(273) { first } else { format!("{first}, then {last}") }
    }

    /// How an agent is called.
    fn name(&self, one: &ByAgent) -> String {
        escape(&self.inside.voice.agent(one))
    }

    /// The same, and it leads to its row in the table.
    fn link(&self, one: &ByAgent) -> String {
        format!("<a href=\"#a{}\">{}</a>", one.number, escape(&cut(&self.inside.voice.agent(one), MENTION)))
    }

    fn working(&self, one: &ByAgent) -> String {
        if crate::broken(275) { took(one.working_ms) } else { at_least(one, one.working_ms, took) }
    }

    fn cost(&self, one: &ByAgent) -> String {
        crate::say::money(&one.cost, !one.unread || crate::broken(274))
    }
}

/// How an agent is called that is not in the session. Of this one we only know its id.
fn nobody(id: &str) -> String {
    if crate::broken(294) {
        format!("agent {}", cut(id, MENTION))
    } else {
        format!("agent {}", escape(&cut(id, MENTION)))
    }
}

/// What nobody knows. It is not a zero.
fn unknown() -> String {
    soft(UNKNOWN)
}

/// Words that matter less. They are ours.
fn soft(what: &str) -> String {
    format!("<span class=\"soft\">{what}</span>")
}

/// Any text as only text, in a page and between quotes too.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for one in text.chars() {
        match one {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(one),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_only_text() {
        assert_eq!(escape("a <b c=\"d\" e='f'> & g; ñ"), "a &lt;b c=&quot;d&quot; e=&#39;f&#39;&gt; &amp; g; ñ");
    }
}
