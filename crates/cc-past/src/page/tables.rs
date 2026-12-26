//! The same as in the drawing, in tables, for who wants the numbers or cannot see it. Nothing is only in the drawing.

use super::Known;
use super::scale::{ends, ms};
use super::words::{count, name, share, time};
use crate::answer::{Agent, Round, Show, Tool};
use lab_core::say;

/// A table with more rows than this is folded, so that nobody goes through all of it to see the next one.
const LONG: usize = 40;

/// What a column is called, and whether it has numbers.
type Column = (&'static str, bool);

/// A table that is written row by row. What each row is about is in its first cell.
struct Table {
    columns: &'static [Column],
    rows: String,
    count: usize,
}

impl Table {
    fn new(columns: &'static [Column]) -> Self {
        Self { columns, rows: String::new(), count: 0 }
    }

    fn row(&mut self, cells: &[String]) {
        self.rows += "<tr>";
        for (nth, (cell, (_, number))) in cells.iter().zip(self.columns).enumerate() {
            let class = if *number { " class=\"n\"" } else { "" };
            let (tag, scope) = if nth == 0 { ("th", " scope=\"row\"") } else { ("td", "") };
            for part in ["<", tag, scope, class, ">", cell.as_str(), "</", tag, ">"] {
                self.rows += part;
            }
        }
        self.rows += "</tr>\n";
        self.count += 1;
    }

    /// The part of the page with this table. It says what the numbers are and how many rows there are, with the word for
    /// one and that for several, by which the style knows it too. On paper, one that is folded says that it is not there.
    fn section(self, title: &str, says: &str, words: [&str; 2]) -> String {
        let mut heads = String::new();
        for (name, number) in self.columns {
            let class = if *number { " class=\"n\"" } else { "" };
            heads += &format!("<th scope=\"col\"{class}>{name}</th>");
        }
        let many = format!("{} {}", count(self.count as u64), words[usize::from(self.count != 1)]);
        let open = if self.count > LONG { "" } else { " open" };
        format!(
            "<section id=\"{}\">\n<h2>{title}</h2>\n<p class=\"quiet\">{says}</p>\n<details{open}><summary>{many}\
             <span class=\"paper\">, in the page but not on paper</span></summary>\n\
             <div class=\"scroll\" tabindex=\"0\" role=\"group\" aria-label=\"{title}\"><table>\n<thead><tr>{heads}</tr>\
             </thead>\n<tbody>\n{}</tbody>\n</table></div>\n</details>\n</section>\n",
            words[1], self.rows
        )
    }
}

/// All of them, from who worked to how many worked at once.
pub fn tables(show: &Show, known: &Known) -> String {
    [agents(show, known), rounds(show, known), path(show, known), stretches(show, known), tools(show), at_once(show)]
        .concat()
}

/// A word of a file, if it has it.
fn said(word: Option<&str>) -> String {
    word.map_or_else(|| say::UNKNOWN.to_owned(), name)
}

fn agents(show: &Show, known: &Known) -> String {
    let mut table = Table::new(&[
        ("Agent", false),
        ("Type", false),
        ("Launched by", false),
        ("Began", true),
        ("Ended", true),
        ("Stretches", true),
        ("Worked", true),
        ("On the path", true),
        ("Requests", true),
        ("Tools", true),
        ("Cost", true),
        ("Tokens in", true),
        ("Tokens out", true),
        ("From the cache", true),
        ("To it, 5 min", true),
        ("To it, 1 hour", true),
        ("Models", false),
        ("Effort", false),
        ("Id", false),
    ]);
    let when = |moment: Option<_>| moment.map_or_else(|| "never".to_owned(), |at| known.clock.hour(ms(at)));
    let launched = |agent: &Agent| match &agent.parent {
        Some(parent) => name(known.names.get(parent)),
        None if agent.agent == "main" => "nobody".to_owned(),
        None => say::UNKNOWN.to_owned(),
    };
    for agent in &show.by_agent {
        let models: Vec<String> = agent.models.iter().map(|model| name(model)).collect();
        table.row(&[
            name(known.names.get(&agent.agent)),
            said(agent.kind.as_deref()),
            launched(agent),
            when(agent.started),
            when(agent.ended),
            count(agent.stretches),
            time(agent.working_ms),
            time(known.path.total(&agent.agent)),
            count(agent.requests),
            count(agent.tools),
            agent.money.said(),
            count(agent.tokens.input),
            count(agent.tokens.output),
            count(agent.tokens.cache_read),
            count(agent.tokens.cache_write_5m),
            count(agent.tokens.cache_write_1h),
            if models.is_empty() { "none".to_owned() } else { models.join(", ") },
            said(agent.effort.as_deref()),
            name(&agent.agent),
        ]);
    }
    let says = "The main one, and then the others by when they began. Several can work at once, so their times add up to \
                more than what the session worked. Their parts of the path do add up to it.";
    table.section("Agents", says, ["agent", "agents"])
}

fn rounds(show: &Show, known: &Known) -> String {
    let mut table = Table::new(&[
        ("Round", true),
        ("Began", true),
        ("Ended", true),
        ("Took", true),
        ("Worked", true),
        ("Requests", true),
        ("Cost", true),
    ]);
    for round in &show.by_round {
        let (from, to) = (ms(round.started), ms(round.ended));
        table.row(&[
            round.n.to_string(),
            known.clock.hour(from),
            known.clock.hour(to),
            time(to.abs_diff(from)),
            time(round.working_ms),
            count(round.requests),
            round.money.said(),
        ]);
    }
    table.section("Rounds", "From each message of the person to the next one.", ["round", "rounds"])
}

fn path(show: &Show, known: &Known) -> String {
    let mut table = Table::new(&[("Agent", false), ("From", true), ("To", true), ("Time", true)]);
    let worked = show.path.iter().map(|piece| {
        let from = ms(piece.started);
        (from, from.saturating_add_unsigned(piece.ms), name(known.names.get(&piece.agent)))
    });
    let waits = known.scale.waits().iter().map(|wait| (wait.from, wait.to, "<i>nobody</i>".to_owned()));
    let mut all: Vec<(i64, i64, String)> = worked.chain(waits).collect();
    all.sort_by_key(|(from, to, _)| (*from, *to));
    for (from, to, who) in all {
        table.row(&[who, known.clock.hour(from), known.clock.hour(to), time(to.abs_diff(from))]);
    }
    let says = "For whom the end was waiting, at each moment. While an agent waits for others, that is the one of them that \
                ends last. Where it says nobody, nobody worked.";
    table.section("The path, in order", says, ["piece", "pieces"])
}

fn stretches(show: &Show, known: &Known) -> String {
    let mut table = Table::new(&[
        ("Agent", false),
        ("Began", true),
        ("Ended", true),
        ("Worked", true),
        ("On the path", true),
        ("Round", true),
    ]);
    for agent in &show.by_agent {
        let who = name(known.names.get(&agent.agent));
        for span in &agent.spans {
            let (from, to) = ends(span);
            table.row(&[
                who.clone(),
                known.clock.hour(from),
                known.clock.hour(to),
                time(to.abs_diff(from)),
                time(known.path.between(&agent.agent, from, to)),
                round_of(&show.by_round, from).map_or_else(|| "none".to_owned(), |round| round.n.to_string()),
            ]);
        }
    }
    let says = "Each bar of the timeline, agent by agent: from a message for it to the last thing that it did for it. The \
                round is the one in which it began.";
    table.section("Stretches", says, ["stretch", "stretches"])
}

/// The round that goes on at this moment. Rounds are in order.
fn round_of(rounds: &[Round], moment: i64) -> Option<&Round> {
    rounds.partition_point(|round| ms(round.started) <= moment).checked_sub(1).and_then(|nth| rounds.get(nth))
}

fn tools(show: &Show) -> String {
    let mut table = Table::new(&[
        ("Tool", false),
        ("Calls", true),
        ("Failed", true),
        ("Unfinished", true),
        ("Time", true),
        ("Longest", true),
    ]);
    for tool in &show.by_tool {
        table.row(&[
            name(&tool.tool),
            count(tool.calls),
            count(tool.failed),
            count(tool.unfinished),
            took(tool, tool.total_ms),
            took(tool, tool.longest_ms),
        ]);
    }
    let says = "The time adds up all the calls, also those that ran at once. The unfinished ones have no result, and so no \
                time.";
    table.section("Tools", says, ["tool", "tools"])
}

/// A time of the calls of a tool. If none of them ended nobody knows it, and that is not a zero.
fn took(tool: &Tool, ms: u64) -> String {
    if tool.unfinished < tool.calls { time(ms) } else { say::UNKNOWN.to_owned() }
}

fn at_once(show: &Show) -> String {
    let mut table = Table::new(&[("Agents", false), ("Time", true), ("Part", true)]);
    for (many, ms) in &show.at_once.ms {
        let who = if *many == 0 { "nobody".to_owned() } else { count(*many) };
        table.row(&[who, time(*ms), share(*ms, show.summary.elapsed_ms)]);
    }
    let says = "For how long exactly so many agents worked at the same time, the main one included.";
    table.section("How many at once", says, ["row", "rows"])
}
