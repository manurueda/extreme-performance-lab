//! The MCP servers that are configured, and what a person needs to decide about each one. None of them is started.

use crate::clean;
use crate::places::{Origin, Reader};
use crate::plugins::Active;
use crate::settings::Settings;
use lab_core::private::names_a_secret;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::PathBuf;

/// A server, as it is configured.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Server {
    /// Its name.
    pub name: String,
    /// Who configures it.
    pub from: Origin,
    /// In which file.
    pub file: String,
    /// Whether it counts.
    pub state: ServerState,
    /// `stdio`, `http`, `sse` or `ws`.
    pub transport: String,
    /// What it runs, or the host that it talks to.
    pub runs: String,
    /// Who makes it, as far as its configuration says it.
    pub owner: Option<String>,
    /// Which version. Nothing if it is whatever is the latest one that day, or if nothing says it.
    pub version: Option<String>,
    /// How it shows who it is, never with what.
    pub login: Vec<String>,
    /// Whether what it does happens on another computer.
    pub remote: bool,
    /// Whether its tools are always in front of the model, and not looked for when they are needed.
    pub always_loaded: bool,
    /// The names of the variables that it is given.
    pub variables: Vec<String>,
    /// What else there is to say about it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

/// Whether a server counts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ServerState {
    /// It starts with a session.
    On,
    /// Somebody has to accept it first.
    Waiting(String),
    /// It does not start, for this reason.
    Off(String),
}

pub(crate) fn read(
    reader: &mut Reader<'_>,
    settings: &Settings,
    plugins: &[Active],
    global: Option<&Value>,
    project: Option<&Value>,
) -> Vec<Server> {
    let places = reader.places;
    // From the one that wins to the one that loses.
    let mut files: Vec<(Origin, PathBuf, Map<String, Value>)> = Vec::new();
    let servers = |value: Option<&Value>| value.and_then(Value::as_object).cloned().unwrap_or_default();
    let managed = places.managed.join("managed-mcp.json");
    let document = reader.json(&managed).ok().flatten();
    files.push((Origin::Managed, managed, servers(document.as_ref().and_then(|all| all.get("mcpServers")))));
    if let Some(Value::Object(all)) = settings.value(&["managedMcpServers"]) {
        files.push((Origin::Managed, places.managed.join("managed-settings.json"), all));
    }
    files.push((Origin::Local, places.global.clone(), servers(project.and_then(|project| project.get("mcpServers")))));
    let shared = places.project.join(".mcp.json");
    let document = reader.json(&shared).ok().flatten();
    files.push((Origin::Project, shared, servers(document.as_ref().and_then(|all| all.get("mcpServers")))));
    // That those of the user are here is what we have seen, and no page of the documentation says it.
    files.push((Origin::User, places.global.clone(), servers(global.and_then(|global| global.get("mcpServers")))));
    for plugin in plugins {
        for (path, all) in &plugin.servers {
            files.push((Origin::Plugin(plugin.name.clone()), path.clone(), all.clone()));
        }
    }

    let asked = Asked::of(settings, project);
    let mut all: Vec<Server> = Vec::new();
    for (from, path, servers) in files {
        for (name, entry) in servers {
            let mut server = one(settings, &name, &entry, from.clone(), places.show(&path));
            let wins =
                all.iter().find(|other| other.name == server.name && !matches!(other.state, ServerState::Off(_)));
            server.state = match (&server.state, wins) {
                (ServerState::Off(_), _) => server.state,
                (_, Some(other)) => ServerState::Off(format!("the one of {} has the same name", other.from)),
                _ => asked.state(&name, &from, &entry),
            };
            all.push(server);
        }
    }
    all
}

/// What people and organisations have said about which servers may be there.
struct Asked {
    only_plugins: bool,
    allowed: Option<Vec<Value>>,
    denied: Vec<Value>,
    every: bool,
    accepted: Vec<String>,
    rejected: Vec<String>,
    off: Vec<String>,
}

impl Asked {
    fn of(settings: &Settings, project: Option<&Value>) -> Self {
        let list = |key: &str| settings.value(&[key]).and_then(|value| value.as_array().cloned());
        // `~/.claude.json` has the same lists for each project. We have seen them there, and it is not documented.
        let here = |key: &str| -> Vec<String> {
            let all = project.and_then(|project| project.get(key)?.as_array()).into_iter().flatten();
            all.filter_map(|one| one.as_str().map(str::to_owned)).collect()
        };
        Self {
            only_plugins: crate::hooks::only_plugins(settings, "mcp"),
            allowed: list("allowedMcpServers"),
            denied: list("deniedMcpServers").unwrap_or_default(),
            every: settings.flag(&["enableAllProjectMcpServers"]) == Some(true),
            accepted: [settings.texts(&["enabledMcpjsonServers"]), here("enabledMcpjsonServers")].concat(),
            rejected: [settings.texts(&["disabledMcpjsonServers"]), here("disabledMcpjsonServers")].concat(),
            off: here("disabledMcpServers"),
        }
    }

    fn state(&self, name: &str, from: &Origin, entry: &Value) -> ServerState {
        let off = |why: &str| ServerState::Off(why.to_owned());
        let names = |all: &[String]| all.iter().any(|one| one == name);
        if self.only_plugins && !matches!(from, Origin::Managed | Origin::Plugin(_)) {
            return off("an organisation only allows those of plugins");
        }
        if self.denied.iter().any(|rule| fits(rule, name, entry)) {
            return off("`deniedMcpServers` has it");
        }
        if let Some(allowed) = &self.allowed
            && *from != Origin::Managed
            && !allowed.iter().any(|rule| fits(rule, name, entry))
        {
            return off("`allowedMcpServers` does not have it");
        }
        if names(&self.off) {
            return off("somebody turned it off in this project");
        }
        if *from == Origin::Project {
            if names(&self.rejected) {
                return off("`disabledMcpjsonServers` has it");
            }
            if !self.every && !names(&self.accepted) {
                return ServerState::Waiting("nobody has accepted it in this project yet".to_owned());
            }
        }
        ServerState::On
    }
}

/// Whether a rule is about this server: its name, its command or its address.
fn fits(rule: &Value, name: &str, entry: &Value) -> bool {
    if rule.as_str().or_else(|| rule.get("serverName")?.as_str()) == Some(name) {
        return true;
    }
    if let Some(command) = rule.get("serverCommand").and_then(Value::as_array) {
        let own =
            entry.get("command").into_iter().chain(entry.get("args").and_then(Value::as_array).into_iter().flatten());
        return own.eq(command);
    }
    let url = entry.get("url").and_then(Value::as_str);
    let (Some(rule), Some(url)) = (rule.get("serverUrl").and_then(Value::as_str), url) else { return false };
    let expression = regex::escape(rule).replace(r"\*", ".*");
    regex::Regex::new(&format!("^{expression}$")).is_ok_and(|rule| rule.is_match(url))
}

fn one(settings: &Settings, name: &str, entry: &Value, from: Origin, file: String) -> Server {
    let word = |field: &str| entry.get(field).and_then(Value::as_str);
    let keys = |field: &str| entry.get(field).and_then(Value::as_object).into_iter().flat_map(Map::keys);
    let mut notes = Vec::new();
    let mut state = ServerState::On;
    let url = word("url");
    let transport = match word("type") {
        Some("streamable-http") => "http",
        Some(known @ ("stdio" | "http" | "sse" | "ws")) => known,
        Some(_) => {
            state = ServerState::Off("nobody knows its `type`".to_owned());
            "unknown"
        }
        None if url.is_some() => {
            state = ServerState::Off("it has a `url` and no `type`, and Claude Code rejects that".to_owned());
            "unknown"
        }
        None => "stdio",
    };
    if transport == "sse" {
        notes.push("sse is deprecated: http takes its place".to_owned());
    }
    let arguments: Vec<String> = entry
        .get("args")
        .and_then(Value::as_array)
        .map(|all| all.iter().filter_map(|one| one.as_str().map(str::to_owned)).collect())
        .unwrap_or_default();
    let command = word("command").unwrap_or_default();
    if transport == "stdio" && command.is_empty() {
        state = ServerState::Off("it has no `command`".to_owned());
    }
    let runs = match url {
        Some(url) => clean::address(url),
        None => [vec![clean::text(command)], clean::words(&arguments)].concat().join(" "),
    };
    let package = if url.is_none() { Package::of(command, &arguments) } else { Package::default() };
    if package.floats {
        notes.push("no version is written: it can be another one tomorrow".to_owned());
    }
    let host = url.and_then(clean::host);
    let local = |host: &str| ["localhost", "127.0.0.1", "[::1]", "0.0.0.0"].contains(&host);
    let remote = host.as_deref().is_some_and(|host| !local(host));

    let variables: Vec<String> = keys("env").map(|name| clean::text(name)).collect();
    let mut login: Vec<String> = Vec::new();
    login.extend(keys("env").filter(|name| names_a_secret(name)).map(|name| format!("variable {}", clean::text(name))));
    login.extend(keys("headers").map(|name| format!("header {}", clean::text(name))));
    if entry.get("headersHelper").is_some() {
        login.push("a program that writes its headers".to_owned());
    }
    if entry.get("oauth").is_some() {
        login.push("OAuth".to_owned());
    }
    let has_key = |url: &str| url.contains('?') || url.split_once("://").is_some_and(|(_, rest)| rest.contains('@'));
    if url.is_some_and(has_key) {
        login.push("something in its address".to_owned());
        notes.push("its address has a login or parameters: a key there ends up in the logs of others".to_owned());
    }
    if arguments.iter().any(|one| one.starts_with('-') && clean::hides(one.trim_start_matches('-'))) {
        login.push("something in its arguments".to_owned());
        notes.push("what is in its arguments can be read by every program of this computer".to_owned());
    }
    if remote && login.is_empty() {
        login.push("none written: it may ask for OAuth when it connects".to_owned());
    }
    for missing in missing_variables(settings, entry) {
        notes.push(format!("nobody says what ${{{missing}}} is"));
    }

    Server {
        name: clean::text(name),
        from,
        file,
        state,
        transport: transport.to_owned(),
        runs,
        owner: package.owner.or(host).map(|owner| clean::text(&owner)),
        version: package.version.map(|version| clean::text(&version)),
        login,
        remote,
        always_loaded: entry.get("alwaysLoad") == Some(&Value::Bool(true)),
        variables,
        notes,
    }
}

/// Which program a server is, if a package manager or Docker brings it.
#[derive(Debug, Default, PartialEq)]
struct Package {
    owner: Option<String>,
    version: Option<String>,
    /// Whether it is the latest one of each day.
    floats: bool,
}

impl Package {
    fn of(command: &str, arguments: &[String]) -> Self {
        let program = command.rsplit('/').next().unwrap_or_default();
        let mut words = arguments.iter().map(String::as_str);
        let plain = |word: &&str| !word.starts_with('-');
        let name = match program {
            "npx" | "bunx" | "uvx" | "pnpx" => words.find(plain),
            "npm" | "pnpm" | "yarn" | "bun" => {
                words.find(|word| ["exec", "dlx", "x"].contains(word)).and_then(|_| words.find(plain))
            }
            "uv" | "pipx" => words.find(|word| *word == "run").and_then(|_| words.find(plain)),
            "docker" | "podman" => {
                // Options of `run` with a value of their own come before the image, and the image has no `=`.
                let valued = ["-e", "--env", "-v", "--volume", "--name", "-p", "--network", "--mount", "-w", "-u"];
                let mut skip = false;
                words.find(|word| *word == "run").and_then(|_| {
                    words.find(|word| {
                        let value = std::mem::replace(&mut skip, valued.contains(word));
                        !value && !word.starts_with('-')
                    })
                })
            }
            _ => None,
        };
        let Some(name) = name else { return Self::default() };
        // `@scope/name@1.2`, `name==1.2`, `registry/owner/name:1.2`, `name@sha256:…`.
        let docker = ["docker", "podman"].contains(&program);
        let (bare, version) = if docker {
            let after = name.rfind('/').map_or(0, |at| at + 1);
            match name[after..].find([':', '@']) {
                Some(at) => (&name[..after + at], Some(&name[after + at + 1..])),
                None => (name, None),
            }
        } else {
            match name.split_once("==").or_else(|| name.rsplit_once('@').filter(|(bare, _)| !bare.is_empty())) {
                Some((bare, version)) => (bare, Some(version)),
                None => (name, None),
            }
        };
        let version = version.filter(|version| !["latest", "next", ""].contains(version));
        let owner = bare.rsplit_once('/').map_or(bare, |(owner, _)| owner);
        // An address of Git, or a file of this computer, is not a package.
        let package = !bare.contains("://") && !bare.starts_with(['.', '/', '~']);
        Self {
            owner: package.then(|| owner.to_owned()),
            version: version.filter(|_| package).map(str::to_owned),
            floats: package && version.is_none(),
        }
    }
}

/// The names in `${NAME}` that nobody has set and that have no value of their own.
fn missing_variables(settings: &Settings, entry: &Value) -> Vec<String> {
    let mut missing = Vec::new();
    let mut look = |text: &str| {
        for part in text.split("${").skip(1) {
            let Some((name, _)) = part.split_once('}') else { continue };
            let fine = !name.is_empty() && name.chars().all(|one| one.is_ascii_alphanumeric() || one == '_');
            let name = name.to_owned();
            if fine && !name.starts_with("CLAUDE_") && settings.variable(&name).is_none() && !missing.contains(&name) {
                missing.push(name);
            }
        }
    };
    let fields = ["command", "url", "args", "env", "headers"].iter().filter_map(|field| entry.get(field));
    for field in fields {
        match field {
            Value::String(text) => look(text),
            Value::Array(all) => all.iter().filter_map(Value::as_str).for_each(&mut look),
            Value::Object(all) => all.values().filter_map(Value::as_str).for_each(&mut look),
            _ => {}
        }
    }
    missing
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_says_who_makes_it_and_which_version() {
        let of = |line: &str| {
            let mut words = line.split(' ').map(str::to_owned);
            let command = words.next().unwrap();
            let package = Package::of(&command, &words.collect::<Vec<_>>());
            (package.owner.unwrap_or_default(), package.version.unwrap_or_default(), package.floats)
        };
        let is = |owner: &str, version: &str, floats| (owner.to_owned(), version.to_owned(), floats);
        assert_eq!(of("npx -y @acme/server@1.2.3 --port 1"), is("@acme", "1.2.3", false));
        assert_eq!(of("/usr/bin/npx @acme/server"), is("@acme", "", true));
        assert_eq!(of("npx -y server@latest"), is("server", "", true));
        assert_eq!(of("uvx server==0.4"), is("server", "0.4", false));
        assert_eq!(of("npm exec server@2"), is("server", "2", false));
        assert_eq!(of("docker run -i --rm -e KEY ghcr.io/acme/server:3.1"), is("ghcr.io/acme", "3.1", false));
        assert_eq!(of("docker run localhost:5000/server"), is("localhost:5000", "", true));
        assert_eq!(of("node ./server.js"), is("", "", false));
    }

    #[test]
    fn a_rule_is_about_a_name_a_command_or_an_address() {
        let local = serde_json::json!({"command": "npx", "args": ["-y", "x"]});
        let remote = serde_json::json!({"type": "http", "url": "https://mcp.example.com/a"});
        let fits = |rule: Value, entry: &Value| super::fits(&rule, "one", entry);
        assert!(fits("one".into(), &local) && fits(serde_json::json!({"serverName": "one"}), &remote));
        assert!(fits(serde_json::json!({"serverCommand": ["npx", "-y", "x"]}), &local));
        assert!(!fits(serde_json::json!({"serverCommand": ["npx", "-y"]}), &local));
        assert!(fits(serde_json::json!({"serverUrl": "https://*.example.com/*"}), &remote));
        assert!(!fits(serde_json::json!({"serverUrl": "https://*.example.org/*"}), &remote));
        assert!(!fits(serde_json::json!({"serverName": "two"}), &remote));
    }
}
