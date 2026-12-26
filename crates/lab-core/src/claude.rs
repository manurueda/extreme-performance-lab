//! What Claude Code calls its things, and where it has those of whoever uses this computer. Nothing here opens any of them.

use std::ffi::OsString;
use std::path::PathBuf;

/// The agents that it brings. `fork` is a copy of whoever launches it.
pub const AGENTS: &[&str] =
    &["Explore", "Plan", "general-purpose", "statusline-setup", "claude-code-guide", "web-fetch", "claude", "fork"];
/// The names of the tool that launches an agent, now and before.
pub const LAUNCHERS: [&str; 2] = ["Agent", "Task"];

/// The folder of the user: what `CLAUDE_CONFIG_DIR` says, or `~/.claude`. `variable` says what a variable is, and one that
/// is empty is as if it was not there.
pub fn folder(variable: impl Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let said = |name: &str| variable(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    said("CLAUDE_CONFIG_DIR").or_else(|| Some(said("HOME")?.join(".claude")))
}

/// What it calls a folder where somebody works, in its own folder `projects`. Two folders can have the same name there.
pub fn project(folder: &str) -> String {
    folder.chars().map(|one| if one.is_ascii_alphanumeric() { one } else { '-' }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_of_the_user_can_be_somewhere_else() {
        let with = |all: &'static [(&str, &str)]| {
            folder(move |name| all.iter().find(|(one, _)| *one == name).map(|(_, value)| value.into()))
        };
        assert_eq!(with(&[("HOME", "/home/ana")]), Some("/home/ana/.claude".into()));
        assert_eq!(with(&[("HOME", "/home/ana"), ("CLAUDE_CONFIG_DIR", "/srv/claude")]), Some("/srv/claude".into()));
        assert_eq!(with(&[("HOME", "/home/ana"), ("CLAUDE_CONFIG_DIR", "")]), Some("/home/ana/.claude".into()));
        assert_eq!(with(&[("HOME", "")]), None);
    }

    #[test]
    fn a_project_is_called_by_its_path_with_dashes() {
        assert_eq!(project("/home/ana/the shop_2"), "-home-ana-the-shop-2");
    }
}
