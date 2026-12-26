//! One session to look at: a single file, that asks nobody for anything and has no script.
//!
//! - [`axis`]: which moment goes where, and what is too short or too long for a picture.
//! - [`picture`]: a row for each agent.
//! - [`tables`]: the same in numbers.
//! - [`html`]: how a text of somebody else gets in without breaking anything.
//!
//! The picture and the tables take their pieces from the same place, so one has nothing that the other does not.

mod axis;
mod html;
mod picture;
mod tables;

use crate::answer::Shown;
use crate::facts::{Moment, Span};
use crate::tell::{self, MOST, Member};
use axis::{Axis, Gap, Piece};
use html::name;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use lab_core::say;
use std::cmp::Reverse;
use std::collections::HashMap;

const STYLE: &str = include_str!("page/page.css");
const DAY_AND_CLOCK: &str = "%a %b %d %Y, %H:%M:%S";
const CLOCK: &str = "%H:%M:%S";

/// The whole page, with the times of this zone. What it shows is in `shown` and nowhere else, so whoever wants it
/// without names takes them away before.
pub fn page(shown: &Shown, zone: &TimeZone) -> String {
    let view = View::new(shown, zone);
    let row = &shown.row;
    let project = row.project.as_deref().unwrap_or("unknown project");
    let session: String = row.session.chars().take(8).collect();
    let (title, session) = (html::text(project), html::text(&session));
    let head = [
        "<!doctype html>\n<html lang=\"en\">\n<meta charset=\"utf-8\">\n",
        "<meta http-equiv=\"Content-Security-Policy\" ",
        "content=\"default-src 'none'; style-src 'unsafe-inline'; img-src data:\">\n",
        "<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<link rel=\"icon\" href=\"data:,\">\n",
    ]
    .concat();
    let mut parts = vec![
        head,
        format!("<title>{title}, session {session}</title>\n<style>\n{STYLE}</style>\n<main>\n"),
        format!("<header><h1>{}, session {session}</h1>\n", name(project)),
        format!("<p class=\"quiet\">{}</p></header>\n", view.when_it_was()),
        view.tiles(),
        view.lead(),
        view.missing(),
    ];
    if let Some(drawn) = &view.drawn {
        parts.push(picture::section(&view, drawn));
    }
    parts.push(tables::section(&view));
    parts.push(
        "<footer class=\"quiet\">Made by cc-past, from what Claude Code wrote down. It has no word of what was \
         said.</footer>\n</main>\n</html>\n"
            .to_owned(),
    );
    parts.concat()
}

/// What the picture and the tables share.
struct View<'a> {
    shown: &'a Shown,
    zone: &'a TimeZone,
    /// The agents, in the order in which they are shown.
    members: Vec<Member<'a>>,
    /// Which clock shows the times. Nothing if there is none.
    clock: Option<String>,
    /// Whether the times are of more than one day.
    days: bool,
    /// Nothing if nobody knows when any agent worked.
    drawn: Option<Drawn>,
}

/// What has a place in the picture.
struct Drawn {
    axis: Axis,
    /// Of each agent, in the order of the members: when it worked, and when the end was waiting for it.
    pieces: Vec<[Vec<Piece>; 2]>,
    /// When nobody was working.
    gaps: Vec<Gap>,
}

impl Drawn {
    /// How many waits are too short for the picture, and how long they are together.
    fn too_short(&self) -> (i64, i64) {
        let of = |spans: &mut dyn Iterator<Item = Span>| spans.fold((0, 0), |(n, ms), one| (n + 1, ms + one.ms()));
        let all = of(&mut self.axis.waits.iter().copied());
        let drawn = of(&mut self.gaps.iter().map(|gap| gap.span));
        (all.0 - drawn.0, all.1 - drawn.1)
    }
}

impl<'a> View<'a> {
    fn new(shown: &'a Shown, zone: &'a TimeZone) -> Self {
        let members = tell::family(shown);
        let drawn = Axis::new(shown).map(|axis| {
            let mut waited: HashMap<&str, Vec<Span>> = HashMap::new();
            for step in &shown.path {
                let span = Span::new(step.started, Moment(step.started.0 + step.ms));
                waited.entry(&step.agent).or_default().push(span);
            }
            let pieces = members.iter().map(|one| {
                let waited = waited.remove(one.agent.agent.as_str()).unwrap_or_default();
                [axis.join(one.agent.spans.clone()), axis.join(waited)]
            });
            Drawn { pieces: pieces.collect(), gaps: axis.gaps(), axis }
        });

        let row = &shown.row;
        let mut moments: Vec<Moment> = row.started.into_iter().chain(row.ended).collect();
        moments.extend(shown.by_round.iter().map(|round| round.started));
        moments.extend(shown.by_agent.iter().flat_map(|one| &one.spans).flat_map(|span| [span.start(), span.end()]));
        if let Some(drawn) = &drawn {
            moments.extend(drawn.axis.ticks(zone).into_iter().map(|tick| tick.at));
        }
        moments.sort_unstable();
        let days = moments.first().map(|one| one.day(zone)) != moments.last().map(|one| one.day(zone));
        Self { shown, zone, members, clock: tell::clock(zone, moments), days, drawn }
    }

    /// The clock at this moment, with its day if there are several.
    fn when(&self, moment: Moment) -> String {
        say_when(moment.there(self.zone), if self.days { "%b %d %H:%M:%S" } else { CLOCK })
    }

    fn when_it_was(&self) -> String {
        let row = &self.shown.row;
        let (Some(started), Some(clock)) = (row.started, &self.clock) else {
            return "Nobody knows when it was.".to_owned();
        };
        let from = started.there(self.zone);
        let until = row.ended.filter(|&ended| ended != started).map(|ended| {
            let ended = ended.there(self.zone);
            let same = ended.date() == from.date();
            format!(" to {}", say_when(ended, if same { CLOCK } else { DAY_AND_CLOCK }))
        });
        format!("{}{}. Every time is {clock}.", say_when(from, DAY_AND_CLOCK), until.unwrap_or_default())
    }

    fn tiles(&self) -> String {
        let (numbers, cost) = (&self.shown.row.numbers, &self.shown.row.cost);
        let no_price = cost.no_price.iter().map(|model| name(model)).collect::<Vec<_>>().join(", ");
        let (money, why) = match cost.cost_usd {
            Some(all) => (say::usd(all), "by the table of prices".to_owned()),
            None if cost.cost_known_usd > 0.0 => (
                say::UNKNOWN.to_owned(),
                format!("more than {}: no price for {no_price}", say::usd(cost.cost_known_usd)),
            ),
            None => (say::UNKNOWN.to_owned(), format!("no price for {no_price}")),
        };
        let worked = tell::share(numbers.working_ms, numbers.elapsed_ms);
        let (tokens_in, tokens_out) = (tell::tokens_in(numbers.tokens), numbers.tokens.output);
        let waited = "no agent was at work, nearly always because it was the turn of the person";
        let tiles = [
            ("Took", tell::time(numbers.elapsed_ms), "from the first message to the last answer".to_owned()),
            ("Worked", tell::time(numbers.working_ms), format!("{worked}: at least one agent was at work")),
            ("Waited", tell::time(numbers.waiting_ms), waited.to_owned()),
            ("Cost", money, why),
            (
                "Agents",
                tell::count(numbers.agents),
                format!("and the main one. At most {} at once", self.shown.at_once.most),
            ),
            ("Rounds", tell::count(numbers.rounds), "messages of the person".to_owned()),
            ("Requests", tell::count(numbers.requests), "to the model".to_owned()),
            (
                "Tokens",
                tell::count(numbers.tokens.total()),
                format!("{} in, {} out", tell::count(tokens_in), tell::count(tokens_out)),
            ),
        ];
        let tiles = tiles.map(|(what, much, why)| format!("<div><dt>{what}</dt><dd>{much}</dd><dd>{why}</dd></div>"));
        format!("<dl class=\"tiles\">{}</dl>\n", tiles.concat())
    }

    /// The answer that people look for: who the end was waiting for.
    fn lead(&self) -> String {
        let mut all: Vec<&Member<'_>> = self.members.iter().filter(|one| one.waited_ms > 0).collect();
        all.sort_by_key(|one| (Reverse(one.waited_ms), &one.agent.agent));
        let all: Vec<String> = (all.iter().take(3))
            .map(|one| {
                let share = tell::share(one.waited_ms, self.shown.row.numbers.working_ms);
                format!("<b>{}</b>, {} ({share})", name(one.agent.called()), tell::time(one.waited_ms))
            })
            .collect();
        if all.is_empty() {
            return String::new();
        }
        format!("<p class=\"lead\">Who the end was waiting for, the most: {}.</p>\n", all.join("; "))
    }

    /// What these numbers do not have.
    fn missing(&self) -> String {
        let numbers = &self.shown.row.numbers;
        let mut all = Vec::new();
        if numbers.broken_lines > 0 {
            let are = if numbers.broken_lines == 1 { "is" } else { "are" };
            all.push(format!("{} of its files {are} broken, and not counted.", many(numbers.broken_lines, "line")));
        }
        if numbers.unread_files > 0 {
            let files = many(numbers.unread_files, "file");
            all.push(format!("{files} could not be read: what they have is missing here."));
        }
        if numbers.untimed_requests > 0 {
            let they_are = if numbers.untimed_requests == 1 { "it is" } else { "they are" };
            let requests = many(numbers.untimed_requests, "request");
            all.push(format!("{requests} without a time: {they_are} in the cost and not in the picture."));
        }
        if all.is_empty() { String::new() } else { format!("<p class=\"quiet\">{}</p>\n", all.join(" ")) }
    }
}

fn say_when(moment: DateTime, form: &str) -> String {
    moment.strftime(form).to_string()
}

/// So many of something, as people write large numbers.
fn many(count: i64, what: &str) -> String {
    format!("{} {what}{}", tell::count(count), if count == 1 { "" } else { "s" })
}

/// The ones that are there from the beginning, and the others for whoever asks. `rest` says what those are.
fn split<T>(
    rows: &[T],
    first: impl Fn(usize) -> bool,
    make: impl Fn(&[&T]) -> String,
    rest: impl FnOnce(i64) -> String,
) -> String {
    let (shown, others): (Vec<_>, Vec<_>) = rows.iter().enumerate().partition(|&(at, _)| first(at));
    let only = |rows: Vec<(usize, &T)>| make(&rows.into_iter().map(|(_, row)| row).collect::<Vec<_>>());
    let many = others.len() as i64;
    let mut out = only(shown);
    if many > 0 {
        out.push_str(&format!("<details><summary>{}</summary>{}</details>", rest(many), only(others)));
    }
    out
}
