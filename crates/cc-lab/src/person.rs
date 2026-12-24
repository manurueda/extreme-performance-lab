//! Whether there is somebody at the terminal.
//!
//! An agent can run any command, and it must not say yes in the place of a person. So what only a person decides wants
//! a real terminal, and that they write what they are doing. This stops an agent that is in a hurry. It does not stop
//! one that wants to deceive: whoever can run programs can also make a terminal.

use crate::Refused;
use anyhow::Result;
use std::io::{BufRead, IsTerminal, Read, Write};

/// What Claude Code puts in the environment of whatever it starts.
const AGENTS: [&str; 2] = ["CLAUDECODE", "CLAUDE_CODE_CHILD_SESSION"];

/// Asks for these words, and refuses if nobody writes them.
pub fn asks_for(words: &str) -> Result<()> {
    let refused = || format!("nobody did `{words}`");
    let open = "open a terminal of your own and do it there";
    if let Some(name) = AGENTS.iter().find(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty())) {
        let why = format!("only a person can do this, and `{name}` says that Claude Code started this program: {open}");
        return Err(Refused::because(refused(), why).into());
    }
    let (input, mut output) = (std::io::stdin(), std::io::stderr());
    if !input.is_terminal() || !output.is_terminal() {
        let why = format!("only a person can do this, and there is no terminal here: {open}");
        return Err(Refused::because(refused(), why).into());
    }
    write!(output, "To go on, write `{words}`: ")?;
    output.flush()?;
    let mut line = String::new();
    input.lock().take(1000).read_line(&mut line)?;
    if line.trim() == words {
        return Ok(());
    }
    Err(Refused::because(refused(), "whoever is at the terminal wrote something else").into())
}
