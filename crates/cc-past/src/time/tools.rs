//! What the tools took.

use crate::broken;
use crate::json::ByTool;
use crate::model::Session;
use std::cmp::Reverse;
use std::collections::HashMap;

/// What each tool took, the one that took longest first.
pub fn tools(session: &Session) -> Vec<ByTool> {
    let mut all: HashMap<&str, ByTool> = HashMap::new();
    for call in session.agents.iter().flat_map(|agent| &agent.calls) {
        let one = all.entry(&call.tool).or_default();
        one.calls += 1;
        one.failed += usize::from(call.failed && call.done.is_none() && broken(14));
        let Some(done) = call.done else {
            one.unfinished += 1;
            continue;
        };
        one.failed += usize::from(call.failed);
        // The clock can have gone back between the two.
        let took = done.saturating_sub(call.at);
        one.total_ms = one.total_ms.saturating_add(took);
        one.longest_ms = if broken(15) { took } else { one.longest_ms.max(took) };
    }
    let mut all: Vec<ByTool> = all.into_iter().map(|(tool, one)| ByTool { tool: tool.to_owned(), ..one }).collect();
    all.sort_unstable_by(|a, b| {
        let longest = |one: &ByTool| Reverse((one.total_ms, if broken(16) { 0 } else { one.calls }));
        longest(a).cmp(&longest(b)).then_with(|| if broken(17) { b.tool.cmp(&a.tool) } else { a.tool.cmp(&b.tool) })
    });
    all
}
