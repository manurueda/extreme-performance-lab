//! The tables: all that the drawing says, in words and numbers, and what does not fit in it.

use super::{MENTION, Page, escape, nobody, soft, unknown};
use crate::json::Utc;
use crate::model::Ms;
use crate::say::cut;
use crate::text::show::{Row, added, at_least, longest, number, several, tokens, took};
use std::fmt::Write as _;

/// So many rows a table has at most, or a list inside of it. A page with all that a broken file says would open nowhere.
const MOST: usize = 5000;
/// A table with more rows than this is folded.
const LONG: usize = 40;
/// A word with more letters than this can go on in the next line.
const WORD: usize = 22;

/// What each agent did, in the order of the drawing.
pub(super) fn agents(page: &Page) -> String {
    let (inside, whole) = (&page.inside, &page.inside.shown.whole);
    let columns = [
        ("Agent", false),
        ("Type", false),
        ("Launched by", false),
        ("Model and effort", false),
        ("When it worked", false),
        ("Working", true),
        ("On the path", true),
        ("Requests", true),
        ("Tools", true),
        ("Tokens read", true),
        ("Written", true),
        ("Cost", true),
    ];
    let mut rows = String::new();
    for row in &inside.rows {
        let one = row.one;
        let name = match page.scale {
            Some(_) => format!("<a href=\"#t{}\">{}</a>", one.number, page.name(one)),
            None => page.name(one),
        };
        let kind = one.kind.as_deref().map_or_else(unknown, word);
        let models: Vec<String> = one.models.iter().map(|model| word(model)).collect();
        let effort = one
            .effort
            .as_deref()
            .map_or("unknown effort".to_owned(), |one| if crate::broken(295) { one.to_owned() } else { escape(one) });
        let path = if one.path_ms > 0 { took(one.path_ms) } else { soft("no") };
        let _ = writeln!(
            rows,
            "<tr id=\"a{n}\"{off}><th scope=\"row\">{name}</th><td>{kind}</td><td>{by}</td>\
             <td>{models}<span class=\"soft wrap\">{effort}</span></td><td class=\"t\">{when}</td>\
             <td class=\"n\">{working}</td><td class=\"n\">{path}</td>\
             <td class=\"n\">{requests}</td><td class=\"n\">{tools}</td><td class=\"n\">{read}</td>\
             <td class=\"n\">{written}</td><td class=\"n\">{cost}</td></tr>",
            n = one.number,
            off = if one.path_ms > 0 || crate::broken(286) { "" } else { " class=\"off\"" },
            by = launched_by(page, row),
            models = models.iter().map(|model| format!("{model}<br>")).collect::<String>(),
            when = when(page, row),
            working = page.working(one),
            requests = at_least(one, one.requests as u64, tokens),
            tools = at_least(one, one.tools as u64, tokens),
            read = at_least(one, one.tokens.read(), tokens),
            written = at_least(one, one.tokens.output, tokens),
            cost = page.cost(one),
        );
    }
    let foot = format!(
        "<tr><th scope=\"row\">The whole session</th><td></td><td></td><td></td><td class=\"t\">{when}</td>\
         <td class=\"n\">{working}</td><td class=\"n\">{path}</td><td class=\"n\">{requests}</td><td class=\"n\">{tools}</td>\
         <td class=\"n\">{read}</td><td class=\"n\">{written}</td><td class=\"n\">{cost}</td></tr>",
        when = between(page, whole.started.0, whole.ended.0),
        working = took(whole.working_ms),
        path = took(added(inside.shown.path.iter().map(|piece| piece.ms))),
        requests = number(whole.requests),
        tools = tokens(added(inside.rows.iter().map(|row| row.one.tools as u64))),
        read = tokens(whole.tokens.read()),
        written = tokens(whole.tokens.output),
        cost = inside.cost(),
    );
    let about = match whole.agents {
        0 => "",
        _ => {
            "<p class=\"quiet\">Agents work at once, so what they worked adds up to more than the session. What is on the \
             path adds up to exactly that.</p>\n"
        }
    };
    let days = if inside.days { " days" } else { "" };
    let tall = if inside.rows.len() > super::drawing::MANY { " tall" } else { "" };
    format!(
        "<section aria-labelledby=\"agents\">\n<h2 id=\"agents\" tabindex=\"-1\">What each agent did</h2>\n{about}\
         <div class=\"scroll wide{tall}\" tabindex=\"0\" role=\"region\" aria-labelledby=\"agents\">\
         <table class=\"data{days}\"><thead>{}</thead>\n<tbody>\n{rows}</tbody><tfoot>{foot}</tfoot></table></div>\n</section>",
        head(&columns),
    )
}

/// Whoever launched it, and whether they waited for it.
fn launched_by(page: &Page, row: &Row) -> String {
    let one = row.one;
    let who = match (one.number, row.parent, &one.parent) {
        (0, ..) => return String::new(),
        (_, Some(parent), _) => page.link(parent),
        (_, None, Some(id)) => stranger(id),
        (_, None, None) => unknown(),
    };
    if one.background == Some(true) && !crate::broken(288) {
        format!("{who}<br>{}", soft("in the background"))
    } else {
        who
    }
}

/// Each of its stretches.
fn when(page: &Page, row: &Row) -> String {
    let one = row.one;
    match one.spans.as_slice() {
        [] if one.unread && !crate::broken(297) => unknown(),
        [] => soft("never"),
        [only] => between(page, only.0, only.1),
        [first, .., last] => {
            let all = between(page, first.0, last.1);
            let (some, more) = one.spans.split_at(one.spans.len().min(MOST));
            let mut each = String::new();
            for (from, until) in some {
                let _ = write!(each, "<li>{}</li>", between(page, *from, *until));
            }
            if !more.is_empty() {
                let _ = write!(each, "<li>and {} more</li>", number(more.len()));
            }
            format!("<details><summary>{all},<br>{} times</summary><ol>{each}</ol></details>", number(one.spans.len()))
        }
    }
}

/// `11:41:12 to 11:45:35`. With days, in two lines. If there is no room, only the second one goes to another line.
fn between(page: &Page, from: Ms, until: Ms) -> String {
    let line = if page.inside.days { "<br>" } else { " " };
    format!("{}{line}to\u{a0}{}", page.inside.clock(Utc(from)), page.inside.clock(Utc(until)))
}

/// The path piece by piece, with the waits in their place.
pub(super) fn path(page: &Page) -> String {
    let inside = &page.inside;
    let mut steps: Vec<(Ms, Ms, Option<&str>)> =
        inside.shown.path.iter().map(|piece| (piece.started.0, piece.ms, Some(piece.agent.as_str()))).collect();
    let waits = page.scale.iter().flat_map(|scale| &scale.waits);
    if !crate::broken(289) {
        steps.extend(waits.map(|wait| (wait.from, wait.until - wait.from, None)));
    }
    if steps.is_empty() {
        return String::new();
    }
    steps.sort_by_key(|(at, ..)| *at);
    let (some, rest) = longest(&steps, MOST, |(_, ms, _)| *ms);
    let mut rows = String::new();
    for (at, ms, who) in some {
        let who = match who {
            None => soft("nobody: it waited for the person"),
            Some(id) => inside.agent(id).map_or_else(|| stranger(id), |one| page.link(one)),
        };
        let (at, ms) = (inside.clock(Utc(*at)), took(*ms));
        let _ = writeln!(rows, "<tr><td class=\"t\">{at}</td><td class=\"n\">{ms}</td><td>{who}</td></tr>");
    }
    let left = took(added(rest.iter().map(|(_, ms, _)| *ms)));
    let more = match rest.len() {
        0 => String::new(),
        some => format!("<p class=\"quiet\">And {}, {left} in all.</p>\n", several(some, "shorter piece")),
    };
    let columns = [("From", false), ("Time", true), ("Who worked for the end", false)];
    format!(
        "<section aria-labelledby=\"path\">\n<h2 id=\"path\">Who the end waited for</h2>\n\
         <p class=\"quiet\">The path, piece by piece, without holes. When an agent waits for several, that time is of the last \
         one to finish.</p>\n{}{more}</section>",
        narrow("path", &columns, &rows, steps.len(), "pieces"),
    )
}

/// From each message of the person to the next one.
pub(super) fn rounds(page: &Page) -> String {
    let inside = &page.inside;
    let all = &inside.shown.by_round;
    let (some, rest) = longest(all, MOST, |one| one.working_ms);
    let mut rows = String::new();
    for one in some {
        let _ = writeln!(
            rows,
            "<tr><th scope=\"row\">{n}</th><td class=\"t\">{began}</td><td class=\"n\">{working}</td>\
             <td class=\"n\">{waiting}</td><td class=\"n\">{requests}</td><td class=\"n\">{cost}</td></tr>",
            n = one.n,
            began = inside.clock(one.started),
            working = took(one.working_ms),
            waiting = if one.waiting_ms > 0 { took(one.waiting_ms) } else { soft("no") },
            requests = number(one.requests),
            cost = if crate::broken(290) { crate::say::money(&one.cost, true) } else { inside.round_cost(&one.cost) },
        );
    }
    let more = (!rest.is_empty()).then(|| format!("and {} that worked less", several(rest.len(), "round")));
    let more: String = more
        .into_iter()
        .chain(inside.of_no_round().filter(|_| !crate::broken(291)))
        .map(|one| format!("<p class=\"quiet\">{}{}.</p>\n", one[..1].to_uppercase(), &one[1..]))
        .collect();
    let columns =
        [("Round", false), ("Began", false), ("Working", true), ("Waiting", true), ("Requests", true), ("Cost", true)];
    let table = if all.is_empty() { String::new() } else { narrow("rounds", &columns, &rows, all.len(), "rounds") };
    if table.is_empty() && more.is_empty() {
        return String::new();
    }
    format!(
        "<section aria-labelledby=\"rounds\">\n<h2 id=\"rounds\">Rounds</h2>\n\
         <p class=\"quiet\">Each one goes from a message of the person to the next one.</p>\n{table}{more}</section>"
    )
}

/// A table that is not as wide as the page. It is folded if it is long.
fn narrow(id: &str, columns: &[(&str, bool)], rows: &str, many: usize, what: &str) -> String {
    let table = format!(
        "<div class=\"scroll narrow\" tabindex=\"0\" role=\"region\" aria-labelledby=\"{id}\">\
         <table class=\"data steps\"><thead>{}</thead>\n<tbody>\n{rows}</tbody></table></div>\n",
        head(columns)
    );
    if many <= LONG {
        return table;
    }
    let many = number(many);
    format!("<details class=\"more\"><summary>All its {many} {what}, one after another</summary>{table}</details>\n")
}

/// The names of the columns, and whether they have numbers.
fn head(columns: &[(&str, bool)]) -> String {
    let mut all = String::from("<tr>");
    for (name, right) in columns {
        let class = if *right { " class=\"n\"" } else { "" };
        let _ = write!(all, "<th scope=\"col\"{class}>{name}</th>");
    }
    all + "</tr>"
}

/// One that is not in the session.
fn stranger(id: &str) -> String {
    format!("<span class=\"wrap\">{}</span>", nobody(id))
}

/// A type or a model. A short one is in one line, and a long one does not make the table any wider.
fn word(name: &str) -> String {
    let class = if name.chars().count() > WORD { "wrap" } else { "line" };
    format!("<span class=\"{class}\">{}</span>", escape(&cut(name, 2 * MENTION)))
}
