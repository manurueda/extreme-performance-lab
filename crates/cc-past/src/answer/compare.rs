//! What `compare` says: two sessions, and what goes from one to the other.

use crate::json::{Compared, Difference, Listed, TokensDifference};

/// Two sessions, one beside the other.
pub fn compare(a: Listed, b: Listed) -> Compared {
    let count = |of: fn(&Listed) -> usize| less(of(&b) as u64, of(&a) as u64);
    let tokens = TokensDifference {
        input: less(b.tokens.input, a.tokens.input),
        output: less(b.tokens.output, a.tokens.output),
        cache_read: less(b.tokens.cache_read, a.tokens.cache_read),
        cache_write_5m: less(b.tokens.cache_write_5m, a.tokens.cache_write_5m),
        cache_write_1h: less(b.tokens.cache_write_1h, a.tokens.cache_write_1h),
    };
    // One that is only `at least` so much can be anything else, and so can what goes from one to the other.
    let known = |one: &Listed| one.cost.cost_usd.filter(|_| one.all_read() || crate::broken(200));
    let difference = Difference {
        elapsed_ms: less(b.elapsed_ms, a.elapsed_ms),
        working_ms: less(b.working_ms, a.working_ms),
        waiting_ms: less(b.waiting_ms, a.waiting_ms),
        rounds: count(|one| one.rounds),
        agents: count(|one| one.agents),
        most_at_once: count(|one| one.most_at_once),
        requests: count(|one| one.requests),
        tokens,
        cost_usd: known(&b).zip(known(&a)).map(|(b, a)| b - a),
        cost_known_usd: b.cost.cost_known_usd - a.cost.cost_known_usd,
        broken_lines: if crate::broken(201) { 0 } else { less(b.broken_lines, a.broken_lines) },
        unread_files: if crate::broken(202) { 0 } else { count(|one| one.unread.len()) },
    };
    Compared { a, b, difference }
}

/// The first number less the second one. If it is so far that no number has room for it, the last one that there is.
fn less(b: u64, a: u64) -> i64 {
    let far = i64::try_from(b.abs_diff(a)).unwrap_or(i64::MAX);
    if b < a { -far } else { far }
}
