//! Arms where Claude Code may do anything without asking anybody.
//!
//! A copy of a task is a folder and not a sandbox. With `bypassPermissions`, what a model writes runs as the person who
//! measures, with all that they can open. So with the real provider that person has to say that they want it, each time.
//! With ours, what runs is what somebody wrote in a scenario.

use crate::experiments::Loaded;
use crate::spends;
use lab_core::experiment::{Arm, Claude, Workload};
use lab_core::run::Dataset;
use std::path::Path;

/// The option with which somebody says that they want it.
pub const OPTION: &str = "--without-permissions";

/// The mode as Claude Code calls it, in a flag, in settings and in the profile of an agent, and the flag that is the
/// same. The flag that only makes the mode possible has this one inside.
const WAYS: [&str; 2] = ["bypassPermissions", "dangerously-skip-permissions"];

fn says(text: &str) -> bool {
    WAYS.iter().any(|way| text.contains(way))
}

/// Whether the setup of an arm asks for it in any of the ways that there are.
fn asks(claude: &Claude, arm: &Arm) -> bool {
    // An agent can have a mode of its own in its profile. Another file only talks about it.
    let profile = |(name, file): (&String, &std::path::PathBuf)| {
        Path::new(name).components().any(|part| part.as_os_str() == ".claude")
            && std::fs::read(file).is_ok_and(|bytes| says(&String::from_utf8_lossy(&bytes)))
    };
    claude.permission_mode.as_deref().is_some_and(says)
        || claude.arguments.iter().any(|argument| says(argument))
        || claude.settings.as_ref().is_some_and(|settings| says(&settings.to_string()))
        || claude.files.iter().any(profile)
        || arm.env.values().any(|value| says(value))
}

/// The arms that ask the real provider and let Claude Code do anything.
pub fn without(loaded: &Loaded) -> Vec<String> {
    if loaded.dataset().is_ok_and(|dataset| dataset != Dataset::Real) {
        return Vec::new();
    }
    let is_claude = matches!(loaded.experiment.workload, Workload::Claude { .. });
    let arms = loaded.arms.iter().enumerate().filter(|(at, one)| {
        if is_claude {
            asks(&loaded.claude(*at), &one.arm)
        } else {
            let commands = spends::commands_of(loaded, &one.arm);
            let starts = commands.iter().any(|words| spends::starts_claude(words));
            starts
                && (commands.iter().flatten().any(|word| says(word)) || one.arm.env.values().any(|value| says(value)))
        }
    });
    arms.map(|(_, one)| one.arm.name.clone()).collect()
}

/// What it means, for whoever has to decide.
pub fn meaning(arms: &[String]) -> String {
    let names: Vec<_> = arms.iter().map(|arm| format!("`{arm}`")).collect();
    format!(
        "Claude Code asks nobody before it does something in {}. The copy of a task is a folder and not a sandbox: \
         whatever the model decides runs as you, and it can read, change, delete or send anything that you can, also \
         outside of the copy. Run it in a container, in a virtual machine, or as a user of its own that has nothing of \
         yours",
        names.join(", ")
    )
}
