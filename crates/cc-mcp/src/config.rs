//! Where Claude Code has its MCP servers, and which one wins when two have the same name.
//!
//! Only names, commands and addresses come out of here for others to see. What can be a secret (values of variables,
//! headers, what an address has behind its path) stays inside of [`Server`], whose `Debug` does not show it.

use crate::plugins;
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// No file of settings is larger.
const LARGEST: u64 = 64 * 1024 * 1024;

/// Where a server is written down. The first one wins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// In a file that somebody gave us.
    Given,
    /// Of an organisation, for all of its computers.
    Managed,
    /// Of this user in this project.
    Local,
    /// Of the project, in `.mcp.json`.
    Project,
    /// Of this user everywhere.
    User,
    /// Of a plugin that is on.
    Plugin,
}

/// How to reach a server.
#[derive(Clone, PartialEq, Eq)]
pub enum Transport {
    /// A program that speaks through its standard input and output.
    Stdio {
        /// The program.
        command: String,
        /// Its arguments.
        args: Vec<String>,
        /// Its variables, besides ours.
        env: BTreeMap<String, String>,
        /// Where it runs. Nothing: where we do.
        folder: Option<PathBuf>,
    },
    /// An address that speaks streamable HTTP.
    Http {
        /// The address.
        url: String,
        /// Headers for every request.
        headers: BTreeMap<String, String>,
        /// Whether some headers come from a program. We do not run it.
        helper: bool,
    },
    /// Something else, that we do not speak: `sse` or `ws`.
    Other {
        /// What it is called.
        kind: String,
        /// The address.
        url: String,
    },
}

impl std::fmt::Debug for Transport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.shown())
    }
}

impl Transport {
    /// Its name.
    pub fn kind(&self) -> &str {
        match self {
            Self::Stdio { .. } => "stdio",
            Self::Http { .. } => "http",
            Self::Other { kind, .. } => kind,
        }
    }

    /// The command or the address, without what can be a secret.
    pub fn shown(&self) -> String {
        match self {
            Self::Stdio { command, args, .. } => {
                let mut shown = vec![lab_core::private::scrub(command)];
                let mut hide = false;
                for arg in args {
                    let (name, value) = arg.split_once('=').map_or((arg.as_str(), None), |(a, b)| (a, Some(b)));
                    let secret = name.starts_with('-') && lab_core::private::names_a_secret(name);
                    shown.push(match (hide && !arg.starts_with('-'), secret, value) {
                        (true, ..) => "<secret>".to_owned(),
                        (_, true, Some(_)) => format!("{name}=<secret>"),
                        _ => shown_arg(arg),
                    });
                    hide = secret && value.is_none();
                }
                shown.join(" ")
            }
            Self::Http { url, .. } | Self::Other { url, .. } => shown_url(url),
        }
    }
}

fn shown_arg(arg: &str) -> String {
    if arg.contains("://") { shown_url(arg) } else { lab_core::private::scrub(arg) }
}

/// An address without a login, and without what is behind the path, where many put a key.
fn shown_url(url: &str) -> String {
    let (before, query) = url.split_once(['?', '#']).map_or((url, false), |(before, _)| (before, true));
    let mut shown = before.to_owned();
    if let Some((scheme, rest)) = before.split_once("://") {
        let (host, path) = rest.split_once('/').map_or((rest, None), |(host, path)| (host, Some(path)));
        let host = host.rsplit_once('@').map_or(host.to_owned(), |(_, host)| format!("<login>@{host}"));
        // A long part with digits and letters is more a key than a name.
        let part = |part: &str| {
            let key = part.len() >= 20 && part.chars().any(|c| c.is_ascii_digit());
            if key { "<key>".to_owned() } else { part.to_owned() }
        };
        let path = path.map(|path| path.split('/').map(part).collect::<Vec<_>>().join("/"));
        shown = format!("{scheme}://{host}{}", path.map(|path| format!("/{path}")).unwrap_or_default());
    }
    if query {
        shown.push_str("?<…>");
    }
    lab_core::private::scrub(&shown)
}

/// A server that is written down somewhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Server {
    /// What Claude Code calls it.
    pub name: String,
    /// How to reach it.
    pub transport: Transport,
    /// Where it is written down.
    pub scope: Scope,
    /// In which file.
    pub file: PathBuf,
    /// The plugin that brings it, as `name@marketplace`.
    pub plugin: Option<String>,
    /// Another one with the same name wins, and Claude Code does not see this one.
    pub hidden_by: Option<Scope>,
    /// The most that a call can take, if somebody has said it.
    pub timeout: Option<Duration>,
    /// Whether its tools are always in front of the model, or never until it looks for them. Nothing: nobody said it.
    pub always_load: Option<bool>,
    /// Names of variables that it wants, besides those that Claude Code sets.
    pub wants: Vec<String>,
    /// Those that are not there, and that have nothing in their place.
    pub missing: Vec<String>,
}

/// What was found.
#[derive(Debug, Clone, Default)]
pub struct Found {
    /// The servers, by name and by who wins.
    pub servers: Vec<Server>,
    /// What could not be read, and why.
    pub problems: Vec<String>,
}

impl Found {
    /// The one that Claude Code would use with this name.
    pub fn named(&self, name: &str) -> Result<&Server> {
        let found = self.servers.iter().find(|server| server.name == name && server.hidden_by.is_none());
        found.with_context(|| {
            let names: Vec<&str> = self.servers.iter().map(|server| server.name.as_str()).collect();
            format!("there is no MCP server called {name:?}. There are: {}", names.join(", "))
        })
    }
}

/// Where to look.
#[derive(Debug, Clone, Default)]
pub struct Places {
    /// The file `.claude.json` of the user.
    pub user: Option<PathBuf>,
    /// The folder of the user for Claude Code, with its settings and its plugins.
    pub claude: Option<PathBuf>,
    /// The folder where an organisation puts its settings.
    pub managed: Option<PathBuf>,
    /// The folder of the project.
    pub project: PathBuf,
    /// Files that somebody gave us, with the same shape as `.mcp.json`. If there are any, they are the only ones.
    pub given: Vec<PathBuf>,
}

impl Places {
    /// The ones of Claude Code for whoever runs this, in this folder.
    pub fn of_claude(project: &Path) -> Self {
        let folder = |name: &str| std::env::var_os(name).filter(|folder| !folder.is_empty()).map(PathBuf::from);
        let (user, claude) = match folder("CLAUDE_CONFIG_DIR") {
            Some(moved) => (Some(moved.join(".claude.json")), Some(moved)),
            None => {
                let home = folder("HOME");
                (home.as_ref().map(|home| home.join(".claude.json")), home.map(|home| home.join(".claude")))
            }
        };
        let managed =
            if cfg!(target_os = "macos") { "/Library/Application Support/ClaudeCode" } else { "/etc/claude-code" };
        let project = std::fs::canonicalize(project).unwrap_or_else(|_| project.to_owned());
        Self { user, claude, managed: Some(managed.into()), project, given: Vec::new() }
    }
}

/// Reads all of them. A file that is not there has nothing. `variable` says what a variable is.
pub fn read(places: &Places, variable: &dyn Fn(&str) -> Option<String>) -> Found {
    let mut found = Found::default();
    if places.given.is_empty() {
        for written in plugins::managed(places, &mut found.problems) {
            found.add(&written.servers, Scope::Managed, &written.file, places, variable);
        }
        if let Some(user) = &places.user {
            match file(user) {
                Ok(Some(all)) => {
                    let project = places.project.to_string_lossy();
                    found.add(within(&all["projects"][&*project]), Scope::Local, user, places, variable);
                    found.add(within(&all), Scope::User, user, places, variable);
                }
                Ok(None) => {}
                Err(problem) => found.problems.push(format!("{problem:#}")),
            }
        }
        // The nearest one above, as Claude Code can be started inside of the project.
        let nearest = places.project.ancestors().map(|folder| folder.join(".mcp.json")).find(|path| path.is_file());
        if let Some(path) = nearest {
            match file(&path) {
                Ok(all) => found.add(within(&all.unwrap_or_default()), Scope::Project, &path, places, variable),
                Err(problem) => found.problems.push(format!("{problem:#}")),
            }
        }
    }
    if places.given.is_empty() {
        for written in plugins::servers(places, &mut found.problems) {
            let before = found.servers.len();
            let own = |name: &str| written.variables.get(name).cloned().or_else(|| variable(name));
            found.add(&written.servers, Scope::Plugin, &written.file, places, &own);
            found.servers[before..].iter_mut().for_each(|server| server.plugin.clone_from(&written.plugin));
        }
    }
    for path in &places.given {
        match file(path).and_then(|all| all.with_context(|| format!("{} is not there", path.display()))) {
            Ok(all) => found.add(within(&all), Scope::Given, path, places, variable),
            Err(problem) => found.problems.push(format!("{problem:#}")),
        }
    }
    found.servers.sort_by(|a, b| (&a.name, a.scope).cmp(&(&b.name, b.scope)));
    for at in 1..found.servers.len() {
        let before = &found.servers[at - 1];
        if before.name == found.servers[at].name {
            found.servers[at].hidden_by = Some(before.hidden_by.unwrap_or(before.scope));
        }
    }
    found
}

/// Reads them with our own variables.
pub fn read_here(places: &Places) -> Found {
    read(places, &|name| std::env::var(name).ok())
}

/// The servers of a file, that has them in `mcpServers`.
fn within(all: &Value) -> &Map<String, Value> {
    static NONE: std::sync::LazyLock<Map<String, Value>> = std::sync::LazyLock::new(Map::new);
    all["mcpServers"].as_object().unwrap_or(&NONE)
}

/// What a file of JSON says. Nothing if it is not there.
pub(crate) fn file(path: &Path) -> Result<Option<Value>> {
    use std::io::Read;
    let mut text = Vec::new();
    match std::fs::File::open(path) {
        Ok(file) => file.take(LARGEST).read_to_end(&mut text).with_context(|| path.display().to_string())?,
        Err(problem) if problem.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(problem) => return Err(problem).with_context(|| path.display().to_string()),
    };
    // The error of a parser says where and not what, so it has no secret in it.
    serde_json::from_slice(&text).map(Some).with_context(|| format!("{} is no JSON", path.display()))
}

/// Variables that Claude Code does not put in an address or a header.
fn not_for_others(name: &str) -> bool {
    matches!(
        name,
        "ANTHROPIC_API_KEY" | "ANTHROPIC_AUTH_TOKEN" | "AWS_BEARER_TOKEN_BEDROCK" | "HTTPS_PROXY" | "NPM_TOKEN"
    )
}

impl Found {
    fn add(
        &mut self,
        servers: &Map<String, Value>,
        scope: Scope,
        file: &Path,
        places: &Places,
        variable: &dyn Fn(&str) -> Option<String>,
    ) {
        for (name, entry) in servers {
            match server(name, entry, places, variable) {
                Ok(server) => self.servers.push(Server { scope, file: file.to_owned(), ..server }),
                Err(problem) => {
                    let file = file.display();
                    self.problems.push(format!("the server {name:?} of {file}: {problem:#}"));
                }
            }
        }
    }
}

fn server(name: &str, entry: &Value, places: &Places, variable: &dyn Fn(&str) -> Option<String>) -> Result<Server> {
    let wants = RefCell::new(Vec::new());
    let missing = RefCell::new(Vec::new());
    let note = |names: &RefCell<Vec<String>>, name: &str| {
        let mut names = names.borrow_mut();
        if name != "CLAUDE_PROJECT_DIR" && !name.starts_with("CLAUDE_PLUGIN_") && !names.iter().any(|one| one == name) {
            names.push(name.to_owned());
        }
    };
    let remote = entry["command"].is_null();
    let text = |value: &str| {
        expand(value, &|name, instead| {
            note(&wants, name);
            if remote && not_for_others(name) {
                return Some(String::new());
            }
            // Claude Code only sets it for the server, and not for itself.
            variable(name).or_else(|| {
                if instead.is_none() {
                    note(&missing, name);
                }
                instead.map(str::to_owned)
            })
        })
    };
    let map = |field: &str| -> Result<BTreeMap<String, String>> {
        let all = entry[field].as_object().into_iter().flatten();
        all.map(|(name, value)| {
            let value = value.as_str().with_context(|| format!("`{field}` has something that is no text"))?;
            Ok((name.clone(), text(value)))
        })
        .collect()
    };
    let transport = if let Some(command) = entry["command"].as_str() {
        let env = map("env")?;
        let args = entry["args"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|arg| arg.as_str().map(&text).context("`args` has something that is no text"));
        let args = args.collect::<Result<_>>()?;
        Transport::Stdio { command: text(command), args, env, folder: Some(places.project.clone()) }
    } else {
        let url = entry["url"].as_str().context("it has neither a `command` nor a `url`")?;
        let headers = map("headers")?;
        let url = text(url);
        match entry["type"].as_str() {
            Some("http" | "streamable-http") => {
                Transport::Http { url, headers, helper: entry["headersHelper"].is_string() }
            }
            Some(kind) => Transport::Other { kind: kind.to_owned(), url },
            None => anyhow::bail!("it has a `url` and no `type`, and Claude Code does not take that"),
        }
    };
    Ok(Server {
        name: name.to_owned(),
        transport,
        scope: Scope::Given,
        file: PathBuf::new(),
        plugin: None,
        hidden_by: None,
        timeout: entry["timeout"].as_u64().filter(|ms| *ms >= 1000).map(Duration::from_millis),
        always_load: entry["alwaysLoad"].as_bool(),
        wants: wants.into_inner(),
        missing: missing.into_inner(),
    })
}

/// Puts variables in their place: `${NAME}` and `${NAME:-what if it is not there}`. One that is not there stays as it
/// is written, as in Claude Code. `variable` hears the name and what to put if it is not there.
fn expand(text: &str, variable: &dyn Fn(&str, Option<&str>) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("${") {
        let inside = &rest[at + 2..];
        let Some(end) = inside.find('}') else { break };
        out.push_str(&rest[..at]);
        let (name, instead) = match inside[..end].split_once(":-") {
            Some((name, instead)) => (name, Some(instead)),
            None => (&inside[..end], None),
        };
        let good = !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.'));
        match good.then(|| variable(name, instead)).flatten() {
            Some(value) => out.push_str(&value),
            None => out.push_str(&rest[at..at + end + 3]),
        }
        rest = &inside[end + 1..];
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use super::*;

    fn variables(name: &str) -> Option<String> {
        match name {
            "TOKEN" => Some("s3cret-value".to_owned()),
            "EMPTY" => Some(String::new()),
            "NPM_TOKEN" => Some("npm".to_owned()),
            _ => None,
        }
    }

    #[test]
    fn variables_are_put_in_their_place() {
        for (text, expected) in [
            ("a ${TOKEN} b", "a s3cret-value b"),
            ("${NOBODY:-x}${NOBODY:-}", "x"),
            ("${EMPTY:-x}", ""),
            ("${NOBODY}", "${NOBODY}"),
            ("$TOKEN ${", "$TOKEN ${"),
            ("${a b}${TOKEN}", "${a b}s3cret-value"),
            ("ñ${TOKEN}ñ", "ñs3cret-valueñ"),
        ] {
            let put = |name: &str, instead: Option<&str>| variables(name).or(instead.map(str::to_owned));
            assert_eq!(expand(text, &put), expected, "{text}");
        }
    }

    #[test]
    fn who_wins_and_what_is_wrong() {
        let home = tempfile::tempdir().unwrap();
        let project = home.path().canonicalize().unwrap().join("project");
        std::fs::create_dir_all(project.join("sub")).unwrap();
        let user = home.path().join(".claude.json");
        let all = serde_json::json!({
            "oauthAccount": {"emailAddress": "ada@example.com"},
            "mcpServers": {
                "both": {"command": "user"},
                "remote": {"type": "http", "url": "https://example.com/mcp?key=${TOKEN}", "headers": {"A": "${NPM_TOKEN}${TOKEN}"}},
                "old": {"type": "sse", "url": "https://example.com/sse"},
                "wrong": {"url": "https://example.com"},
            },
            "projects": {(project.to_str().unwrap()): {"mcpServers": {"both": {"command": "local", "args": ["${NOBODY}", "${CLAUDE_PROJECT_DIR:-.}/${ELSE:-x}", "${TOKEN}"], "alwaysLoad": true, "timeout": 5000}}}},
        });
        std::fs::write(&user, all.to_string()).unwrap();
        std::fs::write(project.join(".mcp.json"), r#"{"mcpServers": {"both": {"command": "project"}}}"#).unwrap();
        let places = Places { user: Some(user.clone()), project: project.clone(), ..Places::default() };
        let found = read(&places, &variables);
        let both: Vec<_> =
            found.servers.iter().filter(|one| one.name == "both").map(|one| (one.scope, one.hidden_by)).collect();
        assert_eq!(
            both,
            [(Scope::Local, None), (Scope::Project, Some(Scope::Local)), (Scope::User, Some(Scope::Local))]
        );
        let winner = found.named("both").unwrap();
        assert_eq!((winner.missing.clone(), winner.always_load), (vec!["NOBODY".to_owned()], Some(true)));
        assert_eq!(winner.wants, ["NOBODY", "ELSE", "TOKEN"]);
        assert_eq!(winner.timeout, Some(Duration::from_secs(5)));
        let Transport::Http { url, headers, .. } = &found.named("remote").unwrap().transport else { panic!() };
        assert_eq!(url, "https://example.com/mcp?key=s3cret-value");
        assert_eq!(headers["A"], "s3cret-value");
        assert_eq!(found.named("old").unwrap().transport.kind(), "sse");
        assert_eq!(found.problems.len(), 1);
        assert!(found.named("nobody").is_err());
        // Nothing of a secret in what is shown.
        assert!(!format!("{found:?}").contains("s3cret"), "{found:?}");

        // With files of somebody, only those.
        let given = Places { given: vec![project.join(".mcp.json"), project.join("not there")], ..places };
        let found = read(&given, &variables);
        assert_eq!((found.servers.len(), found.problems.len()), (1, 1));
        std::fs::write(&user, "{").unwrap();
        let broken = read(&Places { user: Some(user), project: project.join("sub"), ..Places::default() }, &variables);
        assert_eq!((broken.servers.len(), broken.problems.len()), (1, 1));
    }

    #[test]
    fn plugins_and_organisations_bring_servers() {
        let home = tempfile::tempdir().unwrap();
        let home = home.path().canonicalize().unwrap();
        let write = |name: &str, value: Value| {
            let path = home.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, value.to_string()).unwrap();
        };
        let entry =
            |folder: &str| serde_json::json!({"scope": "user", "installPath": home.join(folder), "version": "1"});
        let other =
            serde_json::json!({"scope": "local", "installPath": home.join("p/deploy"), "projectPath": "/other"});
        write(
            "claude/plugins/installed_plugins.json",
            serde_json::json!({"version": 2, "plugins": {
                "deploy@shop": [entry("p/deploy")], "off@shop": [entry("p/off")], "quiet@shop": entry("p/quiet"),
                "elsewhere@shop": [other],
            }}),
        );
        let program = |name: &str| serde_json::json!({"command": "${CLAUDE_PLUGIN_ROOT}/run", "args": [name, "${user_config.key}"]});
        write("p/deploy/.mcp.json", serde_json::json!({"mcpServers": {"api": program("a"), "both": program("b")}}));
        write(
            "p/deploy/.claude-plugin/plugin.json",
            serde_json::json!({"name": "deploy", "mcpServers": ["./more.json", "../out.json", {"inline": program("c")}]}),
        );
        write("p/deploy/more.json", serde_json::json!({"more": program("d")}));
        write("p/out.json", serde_json::json!({"mcpServers": {"out": program("e")}}));
        write("p/off/.mcp.json", serde_json::json!({"mcpServers": {"off": program("f")}}));
        write(
            "p/quiet/.claude-plugin/plugin.json",
            serde_json::json!({"defaultEnabled": false, "mcpServers": {"quiet": program("g")}}),
        );
        write("claude/settings.json", serde_json::json!({"enabledPlugins": {"off@shop": true, "deploy@shop": false}}));
        write(
            "project/.claude/settings.json",
            serde_json::json!({"enabledPlugins": {"off@shop": false, "deploy@shop": true}}),
        );
        write("etc/managed-mcp.json", serde_json::json!({"mcpServers": {"both": {"command": "theirs"}}}));
        write(
            "etc/managed-settings.d/10.json",
            serde_json::json!({"managedMcpServers": {"wiki": {"type": "http", "url": "https://example.com/mcp"}}}),
        );
        let places = Places {
            claude: Some(home.join("claude")),
            managed: Some(home.join("etc")),
            project: home.join("project"),
            ..Places::default()
        };
        let found = read(&places, &variables);
        let shown: Vec<_> = found
            .servers
            .iter()
            .map(|one| {
                format!("{} {:?} {} {:?}", one.name, one.scope, one.plugin.as_deref().unwrap_or("-"), one.hidden_by)
            })
            .collect();
        assert_eq!(
            shown,
            [
                "api Plugin deploy@shop None",
                "both Managed - None",
                "both Plugin deploy@shop Some(Managed)",
                "inline Plugin deploy@shop None",
                "more Plugin deploy@shop None",
                "wiki Managed - None",
            ]
        );
        let api = found.named("api").unwrap();
        assert_eq!(api.transport.shown(), format!("{} a ${{user_config.key}}", home.join("p/deploy/run").display()));
        assert_eq!(
            (&api.missing[..], &api.file),
            (&["user_config.key".to_owned()][..], &home.join("p/deploy/.mcp.json"))
        );
        assert!(found.problems.len() == 1 && found.problems[0].contains("../out.json"), "{:?}", found.problems);
        // Whoever gives a file gets that one and nothing else.
        let given = Places { given: vec![home.join("p/out.json")], ..places };
        assert_eq!(read(&given, &variables).servers.len(), 1);
    }

    #[test]
    fn what_is_shown_has_no_secrets() {
        let stdio = |args: &[&str]| Transport::Stdio {
            command: "npx".into(),
            args: args.iter().map(ToString::to_string).collect(),
            env: BTreeMap::from([("X".to_owned(), "hidden".to_owned())]),
            folder: None,
        };
        assert_eq!(stdio(&["-y", "server@1.2.3", "/data"]).shown(), "npx -y server@1.2.3 /data");
        assert_eq!(
            stdio(&["--api-key", "abc", "--token=abc", "-v"]).shown(),
            "npx --api-key <secret> --token=<secret> -v"
        );
        assert_eq!(stdio(&["postgres://me:abc@host/db?x=1"]).shown(), "npx postgres://<login>@host/db?<…>");
        assert_eq!(shown_url("https://x.com/a/abcdefghij1234567890zz/mcp"), "https://x.com/a/<key>/mcp");
        assert_eq!(shown_url("https://x.com/mcp"), "https://x.com/mcp");
    }
}
