//! Questions to the machine whose answer takes a while. Each answer is a [`Measure`], one line of JSON.

mod deep;
mod gpu;
mod memory;
mod neural;
mod plist;
mod qos;
mod sustained;
mod work;

use anyhow::Result;
use clap::Subcommand;
use lab_core::lab::Lab;
use lab_core::measure::Measure;

/// What can be asked.
#[derive(Debug, Subcommand)]
pub enum Probe {
    /// The same work for a while: how fast it goes as the machine gets hot.
    Sustained(sustained::Options),
    /// The same work with each priority that the system has, on a machine that rests and on one that is busy.
    Qos(qos::Options),
    /// More and more memory, until it is enough or the machine is about to suffer.
    Memory(memory::Options),
    /// A command with a profiler of the system next to it.
    Deep(deep::Options),
    /// From which size on it is worth it to search on the graphics processor.
    Gpu(gpu::Options),
    /// From which size on it is worth it to rank pieces of code or text on the Neural Engine.
    Neural(neural::Options),
    /// The work of `qos`, once. It is what that one starts.
    #[command(hide = true)]
    Work(qos::Work),
}

impl Probe {
    /// Asks it, and prints what it finds out. Whether the answer is yes.
    pub fn run(self, lab: &Lab) -> Result<bool> {
        match self {
            Self::Sustained(options) => sustained::run(&options, lab),
            Self::Qos(options) => qos::run(&options),
            Self::Memory(options) => memory::run(&options),
            Self::Deep(options) => deep::run(options, lab),
            Self::Gpu(options) => gpu::run(&options),
            Self::Neural(options) => neural::run(&options),
            Self::Work(options) => qos::work(&options),
        }
    }
}

/// The state of the machine that changes what every probe finds out.
fn state(measure: Measure) -> Measure {
    let mut measure = measure;
    let power = crate::sys::on_battery().map(|battery| if battery { "battery" } else { "ac" }.to_owned());
    for (name, value) in [("power", power), ("power_mode", crate::sys::power_mode())] {
        if let Some(value) = value {
            measure = measure.label(name, value);
        }
    }
    measure
}

/// How many threads can run at once.
fn threads() -> usize {
    std::thread::available_parallelism().map_or(1, std::num::NonZero::get)
}

/// The one in the middle, or the mean of the two that are.
fn median(samples: &[f64]) -> Option<f64> {
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let middle = sorted.len() / 2;
    match sorted.len() {
        0 => None,
        n if n % 2 == 1 => Some(sorted[middle]),
        _ => Some(f64::midpoint(sorted[middle - 1], sorted[middle])),
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_middle() {
        assert_eq!(super::median(&[]), None);
        assert_eq!(super::median(&[3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(super::median(&[4.0, 1.0, 2.0, 3.0]), Some(2.5));
    }
}
