//! Limits in a window of time, as a provider has them.

use crate::scenario::Limit;
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// What went through a limit in the last while.
#[derive(Debug)]
pub struct Window {
    limit: Limit,
    seen: VecDeque<(Instant, Spent)>,
}

/// What one request takes from a limit.
#[derive(Debug, Clone, Copy)]
pub struct Spent {
    /// Tokens that did not come from the cache.
    pub input: u64,
    /// Written tokens.
    pub output: u64,
}

impl Window {
    /// Nothing has gone through yet.
    pub fn new(limit: Limit) -> Self {
        Self { limit, seen: VecDeque::new() }
    }

    /// What to call it.
    pub fn name(&self) -> &str {
        &self.limit.name
    }

    /// How long to wait until this fits. Nothing if it fits now. What would never fit waits for an empty window.
    pub fn wait(&mut self, now: Instant, asked: Spent) -> Option<Duration> {
        let window = Duration::from_millis(self.limit.window_ms);
        while self.seen.front().is_some_and(|(at, _)| now.duration_since(*at) >= window) {
            self.seen.pop_front();
        }
        let mut requests = self.seen.len() as u64 + 1;
        let mut input = self.seen.iter().fold(asked.input, |sum, (_, spent)| sum.saturating_add(spent.input));
        let mut output = self.seen.iter().fold(asked.output, |sum, (_, spent)| sum.saturating_add(spent.output));
        let mut wait = None;
        let mut oldest = self.seen.iter();
        while over(self.limit.requests, requests)
            || over(self.limit.input_tokens, input)
            || over(self.limit.output_tokens, output)
        {
            // When the oldest one leaves the window, there is more room.
            let Some((at, spent)) = oldest.next() else { return Some(wait.unwrap_or(window)) };
            requests -= 1;
            input -= spent.input;
            output -= spent.output;
            wait = Some((*at + window).duration_since(now));
        }
        wait
    }

    /// One went through.
    pub fn spend(&mut self, now: Instant, spent: Spent) {
        self.seen.push_back((now, spent));
    }

    /// How much of it is used, from 0 to 1: of whatever has the least room.
    pub fn used(&self) -> f64 {
        let share = |limit: Option<u64>, used: u64| limit.map_or(0.0, |limit| used as f64 / limit.max(1) as f64);
        let input = self.seen.iter().map(|(_, spent)| spent.input).fold(0, u64::saturating_add);
        let output = self.seen.iter().map(|(_, spent)| spent.output).fold(0, u64::saturating_add);
        share(self.limit.requests, self.seen.len() as u64)
            .max(share(self.limit.input_tokens, input))
            .max(share(self.limit.output_tokens, output))
            .min(1.0)
    }
}

fn over(limit: Option<u64>, used: u64) -> bool {
    limit.is_some_and(|limit| used > limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_goes_along_with_the_clock() {
        let limit = Limit {
            name: "minute".into(),
            window_ms: 1000,
            requests: Some(2),
            input_tokens: Some(100),
            output_tokens: None,
        };
        let mut window = Window::new(limit);
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let ask = |input| Spent { input, output: 1_000_000 };
        assert_eq!(window.wait(at(0), ask(60)), None);
        window.spend(at(0), ask(60));
        // Too many tokens, until the first one is gone.
        assert_eq!(window.wait(at(300), ask(60)), Some(Duration::from_millis(700)));
        assert_eq!(window.wait(at(300), ask(40)), None);
        window.spend(at(300), ask(40));
        assert_eq!(window.used(), 1.0);
        // Two requests are in the window.
        assert_eq!(window.wait(at(500), ask(1)), Some(Duration::from_millis(500)));
        assert_eq!(window.wait(at(1000), ask(1)), None);
        // What is larger than the limit never fits.
        assert!(window.wait(at(5000), ask(101)).is_some());
    }
}
