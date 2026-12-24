//! Looks at the machine now and then while something else is measured: how busy its graphics processor is, and whether it
//! is short of memory.

use crate::gate::now_ns;
use lab_core::event::Pressure;
use lab_core::measure::{Measure, Unit};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

/// How often. What the system says is about the time since a moment ago, and a fast terminal reads all in half a second.
const EVERY: Duration = Duration::from_millis(100);

/// More looks than this are not kept: a day of them.
const MOST: usize = 864_000;

#[derive(Debug, Clone, Copy)]
struct Look {
    at_ns: u64,
    gpu: Option<f64>,
    pressure: Option<Pressure>,
}

/// A thread that looks until it is stopped.
pub(crate) struct Watcher {
    going: Option<(Sender<()>, JoinHandle<Vec<Look>>)>,
    looks: Vec<Look>,
}

impl Watcher {
    pub(crate) fn start() -> Self {
        let (stop, stopped) = mpsc::channel();
        let thread = std::thread::spawn(move || {
            let mut sampler = cc_host::Sampler::new("/");
            let mut looks = Vec::new();
            loop {
                let sample = sampler.sample();
                looks.push(Look { at_ns: now_ns(), gpu: sample.gpu, pressure: sample.memory_pressure });
                if looks.len() >= MOST || stopped.recv_timeout(EVERY) != Err(RecvTimeoutError::Timeout) {
                    return looks;
                }
            }
        });
        Self { going: Some((stop, thread)), looks: Vec::new() }
    }

    /// Ends it. After this there is something to say.
    pub(crate) fn stop(&mut self) {
        if let Some((stop, thread)) = self.going.take() {
            drop(stop);
            self.looks = thread.join().unwrap_or_default();
        }
    }

    /// Adds how busy the graphics processor was between two moments, or a note that nobody knows.
    pub(crate) fn write_down(&self, measure: &mut Measure, from_ns: u64, to_ns: u64) {
        let gpu = gpu_between(&self.looks, from_ns, to_ns);
        let note = if gpu.is_empty() {
            "How busy the graphics processor was is unknown: this system does not say it, or it was over too soon."
        } else {
            "The graphics processor is the one of the whole machine, whoever uses it."
        };
        gpu.into_iter().for_each(|share| measure.sample("gpu_ratio", Unit::Ratio, share));
        if !measure.notes.iter().any(|before| before == note) {
            measure.notes.push(note.to_owned());
        }
    }

    /// How short of memory the machine was at first, and at its worst.
    pub(crate) fn pressure(&self) -> Option<(Pressure, Pressure)> {
        let all = || self.looks.iter().filter_map(|look| look.pressure);
        all().next().zip(all().max())
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Those of these moments. A look is about what was just before, so the first one after the end counts too.
fn gpu_between(looks: &[Look], from_ns: u64, to_ns: u64) -> Vec<f64> {
    let late = to_ns.saturating_add(EVERY.as_nanos() as u64);
    looks.iter().filter(|look| look.at_ns > from_ns && look.at_ns <= late).filter_map(|look| look.gpu).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_was_seen_in_between_counts() {
        let look = |ms: u64, gpu| Look { at_ns: ms * 1_000_000, gpu, pressure: None };
        let looks =
            [look(100, Some(0.9)), look(210, Some(0.2)), look(320, None), look(430, Some(0.4)), look(540, Some(0.8))];
        assert_eq!(gpu_between(&looks, 100_000_000, 400_000_000), [0.2, 0.4]);
        assert!(gpu_between(&looks, 600_000_000, 700_000_000).is_empty());
        let mut watcher = Watcher { going: None, looks: vec![look(320, None)] };
        let mut measure = Measure::new("x");
        watcher.write_down(&mut measure, 0, 1_000_000_000);
        assert!(!measure.metrics.contains_key("gpu_ratio") && measure.notes[0].contains("unknown"), "{measure:?}");
        watcher.looks[0].pressure = Some(Pressure::Warning);
        watcher.looks.push(Look { pressure: Some(Pressure::Normal), ..look(400, None) });
        assert_eq!(watcher.pressure(), Some((Pressure::Warning, Pressure::Warning)));
    }

    #[test]
    fn it_looks_until_it_is_stopped() {
        let mut watcher = Watcher::start();
        watcher.stop();
        assert!(!watcher.looks.is_empty());
    }
}
