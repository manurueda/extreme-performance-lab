//! The beginning of the page: which session it is, and its numbers.

use super::scale::ms;
use super::words::{Clock, cost, count, name, plain, share, time};
use crate::answer::{Show, Summary};
use lab_core::say;

/// Whose session it was, and when.
pub fn heading(one: &Summary, clock: &Clock) -> String {
    let (from, to) = (ms(one.started), ms(one.ended));
    let day = |moment| clock.say(moment, "%Y-%m-%d");
    let hour = |moment| clock.say(moment, "%H:%M:%S");
    let until = if day(from) == day(to) { hour(to) } else { format!("{} {}", day(to), hour(to)) };
    let project = one.project.as_deref().map_or_else(|| "A session of an unknown project".to_owned(), name);
    format!(
        "<header>\n<h1>{project}</h1>\n<p>{} {} to {until} <span class=\"quiet\">{}</span></p>\n\
         <p class=\"quiet\">Where the time and the money of a session of Claude Code went: <code>{}</code></p>\n</header>\n",
        day(from),
        hour(from),
        plain(&clock.zone(from)),
        plain(&one.session),
    )
}

/// The numbers of the whole session, and what is missing in them.
pub fn numbers(show: &Show) -> String {
    let one = &show.summary;
    let part = |ms| format!("{} of the time", share(ms, one.elapsed_ms));
    let priced = match one.money.cost_usd {
        Some(_) => "with the prices that were given",
        None if one.money.cost_known_usd > 0.0 => "a part of it has no price",
        None => "it has no price",
    };
    let writes = one.tokens.cache_write_5m.saturating_add(one.tokens.cache_write_1h);
    let kept = format!(
        "{} for 5 minutes and {} for an hour",
        count(one.tokens.cache_write_5m),
        count(one.tokens.cache_write_1h)
    );
    let most = format!("and the main one. At most {} at once", count(show.at_once.most));
    let tiles = [
        ("It took", time(one.elapsed_ms), "from the first message to the last answer".to_owned()),
        ("Claude worked", time(one.working_ms), part(one.working_ms)),
        ("It waited for the person", time(one.waiting_ms), part(one.waiting_ms)),
        ("Rounds", count(one.rounds), "one for each message of the person".to_owned()),
        ("Agents", count(one.agents), most),
        ("Cost", cost(&one.money), priced.to_owned()),
        ("Requests", count(one.requests), "to a model".to_owned()),
        ("Tokens in", count(one.tokens.input), "without the cache".to_owned()),
        ("Tokens out", count(one.tokens.output), "what the models wrote".to_owned()),
        ("From the cache", count(one.tokens.cache_read), "tokens".to_owned()),
        ("To the cache", count(writes), kept),
    ];
    let tiles = tiles.map(|(name, value, more)| format!("<div><dt>{name}</dt><dd>{value}</dd><dd>{more}</dd></div>\n"));
    format!("<dl class=\"tiles\">\n{}</dl>\n{}", tiles.concat(), missing(one))
}

/// What these numbers do not have.
fn missing(one: &Summary) -> String {
    let mut all = Vec::new();
    if one.money.cost_usd.is_none() {
        let models: Vec<String> = one.money.no_price.iter().map(|model| name(model)).collect();
        all.push(if models.is_empty() {
            "The cost is not whole: some requests do not say their model.".to_owned()
        } else {
            format!("The cost is not whole: there is no price for {}.", models.join(", "))
        });
    }
    if one.broken_lines > 0 {
        let lines = say::many(one.broken_lines as usize, "broken line");
        all.push(format!("Its files have {lines}. What was in there is not counted."));
    }
    if one.unread_files > 0 {
        let files = say::many(one.unread_files as usize, "file");
        all.push(format!("{files} could not be read. What was in there is not counted."));
    }
    if all.is_empty() {
        return String::new();
    }
    let all: String = all.iter().map(|one| format!("<li>{one}</li>\n")).collect();
    format!("<ul class=\"notes\">\n{all}</ul>\n")
}
