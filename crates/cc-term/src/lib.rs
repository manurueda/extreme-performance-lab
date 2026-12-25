//! Terminals, shells and multiplexers.
//!
//! - [`pty`]: a program inside of a terminal that is ours, to drive it and to see what it writes.
//! - [`screen`]: what a terminal shows after what a program wrote.
//! - [`render`]: a light renderer, that gives a terminal only what changed.
//! - [`recording`]: what a program wrote and when. [`synth`] invents one, [`sanitize`] takes out of one what it says, and
//!   [`replay`] writes one to a terminal.
//! - [`probe`]: what can be measured. [`gate`] is how many windows begin at once, and [`keyboard`] posts a key.
//! - [`window`]: a real terminal, or a multiplexer, that shows what somebody else runs.

pub mod cli;
pub mod gate;
pub mod inside;
pub mod keyboard;
pub mod pieces;
pub mod probe;
pub mod processes;
pub mod pty;
pub mod recording;
pub mod relay;
pub mod render;
pub mod replay;
pub mod report;
pub mod rng;
pub mod sanitize;
pub mod screen;
pub mod signals;
pub mod size;
pub mod synth;
pub mod tty;
pub mod window;

pub use size::Size;
