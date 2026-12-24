//! What a change touches that wants a yes of its own: what Claude Code may do, whom this computer talks with, and what more
//! than one project uses.
//!
//! It knows the settings of Claude Code, its folders, and the files of a shell and of the network. A program that is put
//! there can do anything, so what is not said here is not proven to be harmless. That is why the person sees it all too.

use crate::files::{Content, Swap};
use cc_prompt::units::critical;
use lab_core::private::names_a_secret;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// What wants a yes of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Touches {
    /// What Claude Code may do, what runs by itself, and whom it believes.
    Security,
    /// Whom this computer talks with, and through whom.
    Network,
    /// What more than one project uses.
    Computer,
}

impl Touches {
    /// The word that a person writes.
    pub fn word(self) -> &'static str {
        match self {
            Self::Security => "security",
            Self::Network => "network",
            Self::Computer => "computer",
        }
    }

    /// The same in a sentence.
    pub fn words(self) -> &'static str {
        match self {
            Self::Security => "security",
            Self::Network => "the network",
            Self::Computer => "the configuration of the whole computer",
        }
    }
}

/// The settings that say what Claude Code may do, what runs by itself, or whom it believes.
const SECURITY: [&str; 21] = [
    "permissions",
    "sandbox",
    "hooks",
    "disableAllHooks",
    "allowManagedHooksOnly",
    "statusLine",
    "fileSuggestion",
    "apiKeyHelper",
    "awsAuthRefresh",
    "awsCredentialExport",
    "gcpAuthRefresh",
    "customHeadersHelper",
    "otelHeadersHelper",
    "enabledPlugins",
    "extraKnownMarketplaces",
    "enableAllProjectMcpServers",
    "enabledMcpjsonServers",
    "disabledMcpjsonServers",
    "skipDangerousModePermissionPrompt",
    "mcpServers",
    "projects",
];
/// The files that have settings like those.
const SETTINGS: [&str; 8] = [
    "settings.json",
    "settings.local.json",
    "managed-settings.json",
    ".claude.json",
    ".mcp.json",
    "managed-mcp.json",
    "hooks.json",
    "plugin.json",
];
/// The same, at the beginning of an agent, a skill or a command.
const HEAD: [&str; 6] = ["permissionmode", "tools", "disallowedtools", "allowed-tools", "hooks", "mcpservers"];
/// What a shell reads when it begins.
const SHELLS: [&str; 11] = [
    ".zshrc",
    ".zshenv",
    ".zprofile",
    ".zlogin",
    ".bashrc",
    ".bash_profile",
    ".bash_login",
    ".profile",
    "config.fish",
    "config.nu",
    "env.nu",
];
/// What says where names and requests go.
const ROUTES: [&str; 7] = ["hosts", "resolv.conf", "pf.conf", ".curlrc", ".wgetrc", ".npmrc", ".netrc"];
/// The folders of the system.
const SYSTEM: [&str; 8] = ["/etc", "/private/etc", "/Library", "/System", "/usr", "/opt", "/bin", "/sbin"];

/// The folders whose files are for all the projects of somebody.
#[derive(Debug, Clone, Default)]
pub struct Homes {
    /// Their home.
    pub home: Option<PathBuf>,
    /// Where Claude Code has what is theirs, if it is not in the home.
    pub claude: Option<PathBuf>,
}

impl Homes {
    /// Those of whoever started us.
    pub fn here() -> Self {
        let folder = |name| std::fs::canonicalize(std::env::var_os(name).filter(|value| !value.is_empty())?).ok();
        Self { home: folder("HOME"), claude: folder("CLAUDE_CONFIG_DIR") }
    }

    /// Whether this file is for more than one project: what programs keep in the home, what is right in it or above it,
    /// because Claude Code reads the instructions of every folder on its way, and what is of the system.
    fn is_of_all(&self, file: &Path) -> bool {
        let of_a_program = |home: &Path| {
            let first = file.strip_prefix(home).ok().and_then(|inside| inside.iter().next());
            first.is_some_and(|first| first == "Library" || first.to_string_lossy().starts_with('.'))
        };
        let above = |home: &Path| file.parent().is_some_and(|folder| home.starts_with(folder));
        SYSTEM.iter().any(|system| file.starts_with(system))
            || self.claude.as_deref().is_some_and(|claude| file.starts_with(claude))
            || self.home.as_deref().is_some_and(|home| of_a_program(home) || above(home))
    }
}

/// What these changes touch, and what makes us say so. `target` is where they go, if somebody has said it.
pub fn of(swaps: &[Swap], target: Option<&Path>, homes: &Homes) -> BTreeMap<Touches, Vec<String>> {
    let mut found: BTreeMap<Touches, Vec<String>> = BTreeMap::new();
    let mut say = |touches: Touches, why: String| found.entry(touches).or_default().push(why);
    for Swap { path, was, becomes } in swaps {
        let file = path.display();
        if target.is_some_and(|target| homes.is_of_all(&target.join(path))) {
            say(Touches::Computer, format!("{file}: it is for more than one project"));
        }
        let parts: Vec<String> = path.iter().map(|part| part.to_string_lossy().to_lowercase()).collect();
        let last = parts.last().map(String::as_str).unwrap_or_default();
        let is_in = |folder: &str| parts.iter().any(|part| part == folder);
        if SHELLS.contains(&last) {
            say(Touches::Computer, format!("{file}: every shell begins with it"));
        }
        if is_in("launchagents") || is_in("launchdaemons") {
            say(Touches::Computer, format!("{file}: it begins with the computer"));
        }
        if is_in(".ssh") || last == "sudoers" {
            say(Touches::Security, format!("{file}: who may come in, and as whom"));
        }
        if ROUTES.contains(&last) || is_in(".ssh") {
            say(Touches::Network, format!("{file}: where names and requests go"));
        }
        let texts = [was, becomes].map(|content| content.as_ref().map(text).unwrap_or_default());
        let runs = |content: &Option<Content>| {
            content.as_ref().is_some_and(|content| content.mode & 0o111 != 0 || content.bytes.starts_with(b"#!"))
        };
        if runs(was) || runs(becomes) || is_in("hooks") || is_in("bin") {
            say(Touches::Security, format!("{file}: a program, that can do whatever you can"));
        }
        if SETTINGS.contains(&last) {
            settings(&file.to_string(), &texts, &mut say);
        }
        if path.extension().is_some_and(|end| end == "md") {
            let [before, after] = texts.each_ref().map(|text| head(text));
            for name in different(&before, &after) {
                say(Touches::Security, format!("{file}: `{name}` at its beginning"));
            }
            let stay: BTreeSet<&str> = texts[1].lines().map(str::trim).collect();
            for word in texts[0].lines().filter(|line| !stay.contains(line.trim())).filter_map(critical) {
                say(Touches::Security, format!("{file}: a line goes that says `{word}`"));
            }
        }
    }
    found
}

fn text(content: &Content) -> String {
    String::from_utf8_lossy(&content.bytes).into_owned()
}

/// The names whose values are not the same in both.
fn different<'a, T: PartialEq>(
    before: &'a BTreeMap<String, T>,
    after: &'a BTreeMap<String, T>,
) -> BTreeSet<&'a String> {
    before.keys().chain(after.keys()).filter(|name| before.get(*name) != after.get(*name)).collect()
}

/// What is at the beginning of a file of instructions, between two lines of `---`, of what we look for: all the lines that
/// each name has.
fn head(text: &str) -> BTreeMap<String, String> {
    let mut found = BTreeMap::new();
    let mut lines = text.lines();
    if lines.next().is_none_or(|line| line.trim_end() != "---") {
        return found;
    }
    let mut name = String::new();
    for line in lines.take_while(|line| line.trim_end() != "---") {
        if !line.starts_with([' ', '\t', '-', '#']) {
            name = line.split(':').next().unwrap_or_default().trim().to_lowercase();
        }
        if HEAD.contains(&name.as_str()) {
            *found.entry(name.clone()).or_default() += &format!("{line}\n");
        }
    }
    found
}

/// What is different in two versions of a file with settings.
fn settings(file: &str, texts: &[String; 2], say: &mut impl FnMut(Touches, String)) {
    let read = |text: &String| if text.trim().is_empty() { Ok(Value::Null) } else { serde_json::from_str(text) };
    let [Ok(before), Ok(after)] = texts.each_ref().map(read) else {
        return say(Touches::Security, format!("{file}: it cannot be read as JSON, so nobody can tell what is in it"));
    };
    let all = [before, after];
    let inside = |value: &Value, name: &str| -> BTreeMap<String, Value> {
        let map: Option<&Map<String, Value>> =
            if name.is_empty() { value.as_object() } else { value[name].as_object() };
        map.into_iter().flatten().map(|(name, value)| (name.clone(), value.clone())).collect()
    };
    let [before, after] = all.each_ref().map(|value| inside(value, ""));
    for name in different(&before, &after).into_iter().filter(|name| SECURITY.contains(&name.as_str())) {
        say(Touches::Security, format!("{file}: `{name}`"));
    }
    let [before, after] = all.each_ref().map(|value| inside(value, "env"));
    for name in different(&before, &after) {
        let upper = name.to_uppercase();
        if ["PROXY", "_URL", "ENDPOINT", "CERT", "TLS", "CLAUDE_CODE_USE_"].iter().any(|part| upper.contains(part)) {
            say(Touches::Network, format!("{file}: `{name}` in `env`"));
        }
        if names_a_secret(name) {
            say(Touches::Security, format!("{file}: `{name}` in `env`"));
        }
    }
    if all[0]["sandbox"]["network"] != all[1]["sandbox"]["network"] {
        say(Touches::Network, format!("{file}: `sandbox.network`"));
    }
    let [before, after] = all.each_ref().map(|value| inside(value, "mcpServers"));
    let is_far =
        |servers: &BTreeMap<String, Value>, name: &String| servers.get(name).is_some_and(|one| !one["url"].is_null());
    for name in different(&before, &after).into_iter().filter(|name| is_far(&before, name) || is_far(&after, name)) {
        say(Touches::Network, format!("{file}: the server `{name}` is on another computer"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn swap(path: &str, was: Option<&str>, becomes: Option<&str>) -> Swap {
        let content = |text: &str| Content { bytes: text.into(), mode: 0o600 };
        Swap { path: path.into(), was: was.map(content), becomes: becomes.map(content) }
    }

    #[test]
    fn what_wants_a_yes_of_its_own_is_found() {
        let agent = "---\nname: a\ntools: Read\n---\nLook.\n";
        for (path, was, becomes, wanted) in [
            ("settings.json", Some(r#"{"model": "a"}"#), Some(r#"{"model": "b"}"#), ""),
            ("settings.json", Some(r#"{"permissions": {"deny": ["x"]}}"#), Some("{}"), "security"),
            ("settings.json", Some(r#"{"permissions": {}}"#), Some(r#"{"permissions": {}, "effort": "low"}"#), ""),
            ("settings.json", None, Some(r#"{"hooks": {"Stop": []}}"#), "security"),
            ("settings.json", None, Some(r#"{"sandbox": {"network": {"allowedDomains": ["a"]}}}"#), "security network"),
            ("settings.json", None, Some(r#"{"env": {"HTTPS_PROXY": "http://a"}}"#), "network"),
            ("settings.json", None, Some(r#"{"env": {"ANTHROPIC_BASE_URL": "http://a"}}"#), "network"),
            ("settings.json", None, Some(r#"{"env": {"CLAUDE_CODE_USE_BEDROCK": "1"}}"#), "network"),
            ("settings.json", None, Some(r#"{"env": {"SOME_API_KEY": "a"}}"#), "security"),
            ("settings.json", None, Some("{ // the model\n\"model\": \"a\"}"), "security"),
            ("settings.json", None, Some(r#"{"env": {"BASH_MAX_OUTPUT_LENGTH": "9"}}"#), ""),
            (".mcp.json", None, Some(r#"{"mcpServers": {"a": {"command": "b"}}}"#), "security"),
            (".mcp.json", Some(r#"{"mcpServers": {"a": {"url": "http://b"}}}"#), None, "security network"),
            ("agents/a.md", Some(agent), Some(&agent.replace("Look.", "Look well.")), ""),
            ("agents/a.md", Some(agent), Some(&agent.replace("Read", "Read, Bash")), "security"),
            ("agents/a.md", Some(agent), Some(&agent.replace("tools: Read\n", "")), "security"),
            ("CLAUDE.md", Some("Be brief.\nNever push.\n"), Some("Be brief.\n"), "security"),
            ("CLAUDE.md", Some("Be brief.\nNever push.\n"), Some("- One\n  Never push.\n"), ""),
            ("hooks/look.sh", None, Some("echo a\n"), "security"),
            ("format.sh", None, Some("#!/bin/sh\n"), "security"),
            (".zshrc", Some("a"), Some("b"), "computer"),
            ("hosts", Some("a"), Some("b"), "network"),
            (".ssh/config", None, Some("b"), "security network"),
        ] {
            let found = of(&[swap(path, was, becomes)], None, &Homes::default());
            let words: Vec<_> = found.keys().map(|one| one.word()).collect();
            assert_eq!(words.join(" "), wanted, "{path}: {was:?} {becomes:?} {found:?}");
        }
        let program = Content { bytes: b"\x7fELF".to_vec(), mode: 0o755 };
        let found = of(&[Swap { path: "x".into(), was: None, becomes: Some(program) }], None, &Homes::default());
        assert!(found.contains_key(&Touches::Security));
    }

    #[test]
    fn what_is_for_everything_is_told_from_what_is_of_a_project() {
        let homes = Homes { home: Some("/home/ada".into()), claude: Some("/data/claude".into()) };
        let all = |target: &str, file: &str| {
            of(&[swap(file, None, Some("a"))], Some(Path::new(target)), &homes).contains_key(&Touches::Computer)
        };
        for (target, file) in [
            ("/home/ada/.claude", "rules/a.md"),
            ("/home/ada", ".config/some/file"),
            ("/home/ada", "CLAUDE.md"),
            ("/home", "CLAUDE.md"),
            ("/", "home/ada/.claude/settings.json"),
            ("/", "etc/some/file"),
            ("/data/claude", "settings.json"),
            ("/usr/local", "lib/a"),
        ] {
            assert!(all(target, file), "{target} {file}");
        }
        for (target, file) in [
            ("/home/ada", "work/app/CLAUDE.md"),
            ("/home/ada/work/app", ".claude/settings.json"),
            ("/home/adam/.claude", "settings.json"),
            ("/tmp/x", "CLAUDE.md"),
            ("/etcetera", "a"),
        ] {
            assert!(!all(target, file), "{target} {file}");
        }
    }
}
