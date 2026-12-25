//! How Claude Code is set up for a run: its arguments, its variables and its folder of configuration.
//!
//! What an experiment does not say is as it is for whoever measures, apart from what would make two runs different: the
//! model and the effort are always said, fast mode is off in every way that is documented, and nothing updates itself.

use super::servers::Servers;
use crate::command::caches;
use crate::copy::is_ours;
use anyhow::{Context, Result, bail};
use lab_core::environment::{ClaudeSetup, UserFolder};
use lab_core::experiment::{Arm, Claude, Mode, Sdk};
use lab_core::private::{Sealer, names_a_secret};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};

/// What Claude Code does with what needs a permission, if the experiment does not say it: it asks, and here nobody
/// answers.
pub const PERMISSION_MODE: &str = "default";

/// Variables that would win over what the experiment says, or that tell Claude Code that it runs inside of itself.
const NOT_OURS: [&str; 14] = [
    "CLAUDECODE",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_PROJECT_DIR",
    "CLAUDE_JOB_DIR",
    "CLAUDE_CODE_EFFORT_LEVEL",
    "CLAUDE_CODE_EXTRA_BODY",
    "CLAUDE_CODE_SIMPLE",
    "CLAUDE_CODE_SAFE_MODE",
    "CLAUDE_CODE_DISABLE_CLAUDE_MDS",
    "ANTHROPIC_MODEL",
    "ANTHROPIC_DEFAULT_MODEL",
    "TRACEPARENT",
];
/// The variables with a login. We only look whether one is there, and Claude Code reads it by itself.
const LOGINS: [&str; 3] = ["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_OAUTH_TOKEN"];

/// Variables of whoever measures that change what Claude Code does, and that it gets as they are. Not all of those that
/// there are: some are another one in each terminal.
const INHERITED: [&str; 25] = [
    "ANTHROPIC_BASE_URL",
    "ANTHROPIC_BETAS",
    "ANTHROPIC_DEFAULT_HAIKU_MODEL",
    "ANTHROPIC_DEFAULT_OPUS_MODEL",
    "ANTHROPIC_DEFAULT_SONNET_MODEL",
    "BASH_DEFAULT_TIMEOUT_MS",
    "BASH_MAX_OUTPUT_LENGTH",
    "BASH_MAX_TIMEOUT_MS",
    "CLAUDE_CODE_AUTO_COMPACT_WINDOW",
    "CLAUDE_CODE_DISABLE_ADAPTIVE_THINKING",
    "CLAUDE_CODE_DISABLE_BACKGROUND_TASKS",
    "CLAUDE_CODE_DISABLE_EXPLORE_PLAN_AGENTS",
    "CLAUDE_CODE_DISABLE_THINKING",
    "CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS",
    "CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS",
    "CLAUDE_CODE_MAX_CONTEXT_TOKENS",
    "CLAUDE_CODE_MAX_RETRIES",
    "CLAUDE_CODE_PRINT_BG_WAIT_CEILING_MS",
    "CLAUDE_CODE_PROMPT_CACHE_TTL",
    "CLAUDE_CODE_SUBAGENT_MODEL",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_VERTEX",
    "DISABLE_AUTO_COMPACT",
    "DISABLE_PROMPT_CACHING",
    "MAX_THINKING_TOKENS",
];

/// Claude Code, as it is set up for one run.
#[derive(Debug)]
pub struct Setup {
    /// What the experiment says.
    pub claude: Claude,
    /// The program.
    pub program: PathBuf,
    /// Its arguments, without what is of one turn.
    pub arguments: Vec<OsString>,
    /// Variables that it gets, or that it does not.
    pub variables: Vec<(OsString, Option<OsString>)>,
    /// The session, if it has to be there later.
    pub session: Option<String>,
}

/// What is of one run and not of its arm.
#[derive(Debug)]
pub struct Own<'a> {
    /// The working directory.
    pub work: &'a Path,
    /// Where a folder of configuration and caches of its own go, if it needs them.
    pub next_to_it: &'a Path,
    /// Whether the caches have to be empty.
    pub cold: bool,
    /// The address of our provider. Nothing: the real one.
    pub provider: Option<&'a str>,
    /// How much it may spend.
    pub budget_usd: Option<f64>,
    /// Whether somebody will go on with its session.
    pub goes_on: bool,
    /// The servers that its task brings.
    pub servers: Option<&'a Servers>,
    /// The folders of the plugins that the arm says.
    pub plugins: &'a [PathBuf],
}

/// The first arguments of Claude Code in a mode, which say what it prints. None in a terminal.
pub(crate) fn printing(mode: Mode) -> &'static [&'static str] {
    match mode {
        Mode::Headless | Mode::Sdk => {
            &["-p", "--output-format", "stream-json", "--verbose", "--include-partial-messages"]
        }
        Mode::Text => &["-p", "--output-format", "text"],
        Mode::Json => &["-p", "--output-format", "json"],
        Mode::Interactive => &[],
    }
}

/// Where the program is.
pub fn program(claude: &Claude) -> Result<PathBuf> {
    let said = claude.program.clone().unwrap_or_else(|| "claude".into());
    cc_profiler::setup::find(said.as_os_str())
        .with_context(|| format!("there is no `{}` here, so nobody can run it", said.display()))
}

/// Why a run cannot begin with this setup, that somebody can know before.
pub fn problem(claude: &Claude, cold: bool) -> Option<String> {
    let has_login = LOGINS.iter().any(|name| std::env::var_os(name).is_some_and(|value| !value.is_empty()));
    (claude.simulate.is_none() && cold && !has_login).then(|| {
        "a cold run has a folder of configuration of its own, and there is no login in there. Give Claude Code one with \
         a variable, such as CLAUDE_CODE_OAUTH_TOKEN from `claude setup-token`"
            .to_owned()
    })
}

impl Setup {
    /// The setup of an arm for one run.
    pub fn new(claude: &Claude, arm: &Arm, own: &Own<'_>) -> Result<Self> {
        let program = program(claude)?;
        let mode = claude.mode.unwrap_or_default();
        let mut arguments: Vec<OsString> = Vec::new();
        let mut say = |words: &[&str]| arguments.extend(words.iter().map(OsString::from));
        say(printing(mode));
        if mode != Mode::Interactive {
            say(&["--permission-prompts", "none"]);
        }
        let (Some(model), Some(effort)) = (&claude.model, &claude.effort) else {
            bail!("nobody says which model and which effort");
        };
        say(&["--model", model, "--effort", effort]);
        say(&["--permission-mode", claude.permission_mode.as_deref().unwrap_or(PERMISSION_MODE)]);
        if let Some(sources) = &claude.setting_sources {
            say(&["--setting-sources", &sources.join(",")]);
        }
        if let Some(text) = &claude.append_system_prompt {
            say(&["--append-system-prompt", text]);
        }
        if claude.mcp_config.is_some() {
            say(&["--strict-mcp-config"]);
        }
        if let Some(file) = own.servers.map(|servers| &servers.file).or(claude.mcp_config.as_ref()) {
            say(&["--mcp-config", file.to_str().context("the path of a file is not text")?]);
        }
        if let Some(servers) = own.servers {
            say(&["--allowedTools", &servers.rules().collect::<Vec<_>>().join(",")]);
        }
        for folder in own.plugins {
            say(&["--plugin-dir", folder.to_str().context("the path of a plugin is not text")?]);
        }
        if let Some(tools) = &claude.tools {
            say(&["--tools", &tools.join(",")]);
        }
        if let Some(budget) = own.budget_usd.filter(|_| mode != Mode::Interactive) {
            say(&["--max-budget-usd", &format!("{budget:.4}")]);
        }
        let session = own.goes_on.then(fresh_uuid).transpose()?;
        if session.is_none() && mode != Mode::Interactive {
            say(&["--no-session-persistence"]);
        }
        arguments.extend(claude.arguments.iter().map(OsString::from));

        let mut variables: Vec<(OsString, Option<OsString>)> = Vec::new();
        for (name, _) in std::env::vars_os() {
            let text = name.to_string_lossy();
            // Whoever talks with our provider has no need for any secret, and none should get there.
            let private = own.provider.is_some()
                && (text.starts_with("ANTHROPIC_") || text.starts_with("CLAUDE_") || names_a_secret(&text));
            if is_ours(&text) || NOT_OURS.contains(&text.as_ref()) || private {
                variables.push((name.clone(), None));
            }
        }
        let mut give = |name: &str, value: &dyn AsRef<std::ffi::OsStr>| {
            variables.push((name.into(), Some(value.as_ref().to_owned())));
        };
        if own.cold {
            for (name, folder) in caches(&own.next_to_it.join("caches")) {
                give(name, &folder);
            }
        }
        if own.provider.is_some() || own.cold {
            let folder = own.next_to_it.join("configuration");
            new_configuration(&folder, own.work, own.provider.is_some())?;
            give("CLAUDE_CONFIG_DIR", &folder);
        }
        if let Some(provider) = own.provider {
            for (name, value) in of_our_provider(provider) {
                give(name, &value);
            }
        }
        if session.is_none() {
            give("CLAUDE_CODE_SKIP_PROMPT_HISTORY", &"1");
        }
        for (name, value) in &arm.env {
            give(name, value);
        }
        // After what the arm says: nobody turns these around.
        give("CLAUDE_CODE_DISABLE_FAST_MODE", &"1");
        give("DISABLE_AUTOUPDATER", &"1");
        let mut claude = claude.clone();
        if let Some(servers) = own.servers {
            // In a terminal it asks about each server of a `.mcp.json`, and waits.
            let approved = json!({ "enabledMcpjsonServers": servers.names });
            merge(claude.settings.get_or_insert_with(|| json!({})), &approved);
        }
        Ok(Self { claude, program, arguments, variables, session })
    }

    /// The arguments of one turn. `first` is whether the session begins with it, and `hooks` is more settings.
    pub fn turn(&self, first: bool, more: Option<&Value>) -> Vec<OsString> {
        let mut arguments = self.arguments.clone();
        arguments.extend(["--settings".into(), settings(&self.claude, more).to_string().into()]);
        if let Some(session) = &self.session {
            arguments.extend([if first { "--session-id" } else { "--resume" }.into(), session.into()]);
        }
        arguments
    }

    /// How much the next process may spend. What a session had spent before does not count for its limit.
    pub fn may_spend(&mut self, usd: f64) {
        let said = self.arguments.iter().position(|word| word == "--max-budget-usd");
        if let Some(value) = said.and_then(|at| self.arguments.get_mut(at + 1)) {
            *value = format!("{usd:.4}").into();
        }
    }

    /// The same setup with another session, that nobody has begun.
    pub fn with_new_session(&mut self) -> Result<()> {
        self.session = Some(fresh_uuid()?);
        Ok(())
    }
}

/// The variables of a Claude Code that talks with our provider, which is at this address, and with nobody else.
pub(crate) fn of_our_provider(url: &str) -> [(&'static str, String); 5] {
    [
        ("ANTHROPIC_BASE_URL", url.to_owned()),
        ("ANTHROPIC_API_KEY", cc_sim::key::DUMMY.to_owned()),
        ("CLAUDE_CODE_GATEWAY_HINT_HEADERS", "1".to_owned()),
        ("DISABLE_ERROR_REPORTING", "1".to_owned()),
        ("CLAUDE_CODE_DISABLE_FEATURE_FLAGS", "1".to_owned()),
    ]
}

/// The settings of the experiment, those of ours, and fast mode off in both ways that settings have.
fn settings(claude: &Claude, more: Option<&Value>) -> Value {
    let mut all = claude.settings.clone().unwrap_or_else(|| json!({}));
    if let Some(more) = more {
        merge(&mut all, more);
    }
    merge(&mut all, &json!({ "fastMode": false, "fastModePerSessionOptIn": true }));
    all
}

/// Puts one value into another as Claude Code does with its files: objects field by field, lists one after another.
fn merge(into: &mut Value, from: &Value) {
    match (into, from) {
        (Value::Object(into), Value::Object(from)) => {
            for (name, value) in from {
                merge(into.entry(name.clone()).or_insert(Value::Null), value);
            }
        }
        (Value::Array(into), Value::Array(from)) => into.extend(from.iter().cloned()),
        (into, from) => *into = from.clone(),
    }
}

/// A folder of configuration that is as after the first time that somebody used Claude Code: it asks nothing about
/// colours, about this folder or about the key of our provider.
pub(crate) fn new_configuration(folder: &Path, work: &Path, ours: bool) -> Result<()> {
    std::fs::create_dir_all(folder).with_context(|| format!("{} cannot be made", folder.display()))?;
    let mut state = json!({
        "hasCompletedOnboarding": true,
        "theme": "dark",
        "projects": { work.to_string_lossy().as_ref(): { "hasTrustDialogAccepted": true } },
    });
    if ours {
        state["customApiKeyResponses"] = json!({ "approved": [cc_sim::key::DUMMY], "rejected": [] });
    }
    lab_core::jsonl::replace(&folder.join(".claude.json"), state.to_string().as_bytes())?;
    let settings = json!({ "skipDangerousModePermissionPrompt": true });
    lab_core::jsonl::replace(&folder.join("settings.json"), settings.to_string().as_bytes())?;
    Ok(())
}

/// The folder of the user for an arm, if nobody makes one for the run: Claude Code asks these two variables. `ours` is
/// what a variable of whoever measures says. One that is not a whole path depends on where Claude Code is, so nobody
/// knows it.
fn of_the_user(arm: &Arm, ours: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let said = |name: &str| arm.env.get(name).map(OsString::from).or_else(|| ours(name)).map(PathBuf::from);
    let folder = said("CLAUDE_CONFIG_DIR").or_else(|| Some(said("HOME")?.join(".claude")))?;
    folder.is_absolute().then_some(folder)
}

/// Which one it is in the end, as [`Setup::new`] gives the variables: what the arm says wins over the one that we make.
fn user_folder(
    claude: &Claude,
    arm: &Arm,
    cold: bool,
    ours: &dyn Fn(&str) -> Option<OsString>,
    sealer: &Sealer,
) -> Option<UserFolder> {
    const MOVES: &str = "CLAUDE_CONFIG_DIR";
    if claude.settings.as_ref().is_some_and(|settings| settings["env"].get(MOVES).is_some()) {
        // Settings can move it too, once Claude Code has begun to read.
        return None;
    }
    if (cold || claude.simulate.is_some()) && !arm.env.contains_key(MOVES) {
        return Some(UserFolder::Made);
    }
    UserFolder::at(&of_the_user(arm, ours)?, sealer)
}

/// What is written down of the setup. What it says and what is in its files goes as a fingerprint, which is the same in
/// every run of an arm and does not know where anything is. Of what the user has in their own folder we only look at
/// sizes and dates, and never inside.
pub fn describe(
    claude: &Claude,
    arm: &Arm,
    version: Option<String>,
    cold: bool,
    sealer: &Sealer,
) -> Result<ClaudeSetup> {
    let inside = |file: &PathBuf| -> Result<String> {
        let bytes = std::fs::read(file).with_context(|| format!("{} cannot be read", file.display()))?;
        Ok(lab_core::private::sha256(&bytes))
    };
    let each = |files: &[PathBuf]| files.iter().map(&inside).collect::<Result<Vec<_>>>();
    let mut session = claude.session.clone();
    let before = session.as_mut().map(|session| std::mem::take(&mut session.before)).unwrap_or_default();
    let files: BTreeMap<&String, String> =
        claude.files.iter().map(|(name, file)| Ok((name, inside(file)?))).collect::<Result<_>>()?;
    let mut all: BTreeMap<String, String> = BTreeMap::new();
    // What has a field of its own in the record, and what is a path, is not in here.
    let without = Claude {
        program: None,
        model: None,
        effort: None,
        mode: None,
        permission_mode: None,
        files: BTreeMap::new(),
        mcp_config: None,
        simulate: None,
        plugins: None,
        terminal: None,
        session,
        // Where it is does not matter, and which one it is does.
        sdk: claude.sdk.clone().map(|sdk| Sdk { folder: PathBuf::new(), ..sdk }),
        ..claude.clone()
    };
    all.insert("setup".into(), serde_json::to_string(&without)?);
    all.insert("env".into(), serde_json::to_string(&arm.env)?);
    // Only if there are some, so that every other arm has the fingerprint that it had.
    if !arm.cuts.is_empty() {
        all.insert("cuts".into(), serde_json::to_string(&arm.cuts)?);
    }
    all.insert("files".into(), serde_json::to_string(&files)?);
    all.insert("servers".into(), serde_json::to_string(&claude.mcp_config.as_ref().map(&inside).transpose()?)?);
    all.insert("scenario".into(), serde_json::to_string(&claude.simulate.as_ref().map(&inside).transpose()?)?);
    all.insert("before".into(), serde_json::to_string(&each(&before)?)?);
    let inherited: BTreeMap<_, _> = INHERITED
        .iter()
        // With our provider it does not get these.
        .filter(|name| claude.simulate.is_none() || !(name.starts_with("ANTHROPIC_") || name.starts_with("CLAUDE_")))
        .filter_map(|name| Some((name, std::env::var_os(name)?.to_string_lossy().into_owned())))
        .collect();
    all.insert("inherited".into(), serde_json::to_string(&inherited)?);
    let reads_user =
        claude.setting_sources.as_ref().is_none_or(|sources| sources.iter().any(|source| source == "user"));
    if reads_user && claude.simulate.is_none() {
        let home = of_the_user(arm, &|name| std::env::var_os(name));
        for name in
            ["settings.json", "CLAUDE.md", "agents", "skills", "commands", "rules", "plugins/installed_plugins.json"]
        {
            let Some(is) = home.as_ref().and_then(|home| std::fs::metadata(home.join(name)).ok()) else { continue };
            // Claude Code can write its list of plugins again by itself, so there only the size says something.
            let day = is.modified().ok().filter(|_| !name.starts_with("plugins/"));
            all.insert(name.to_owned(), format!("{} {day:?}", is.len()));
        }
    }
    let mode = match claude.mode.unwrap_or_default() {
        Mode::Headless => "headless",
        Mode::Text => "text",
        Mode::Json => "json",
        Mode::Interactive => "interactive",
        Mode::Sdk => "sdk",
    };
    Ok(ClaudeSetup {
        version,
        model: claude.model.clone(),
        effort: claude.effort.clone(),
        mode: Some(mode.to_owned()),
        permission_mode: Some(claude.permission_mode.clone().unwrap_or_else(|| PERMISSION_MODE.to_owned())),
        configuration: Some(sealer.fingerprint(serde_json::to_string(&all)?.as_bytes())),
        user_folder: user_folder(claude, arm, cold, &|name| std::env::var_os(name), sealer),
        // Whoever has read them, or looked for it, says which ones there are.
        plugins: BTreeMap::new(),
        terminal: None,
    })
}

/// A name for a session, as Claude Code wants it: a random UUID.
fn fresh_uuid() -> Result<String> {
    let mut random = [0_u8; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
    random[6] = random[6] & 0x0f | 0x40;
    random[8] = random[8] & 0x3f | 0x80;
    let text = lab_core::private::hex(&random);
    Ok([&text[..8], &text[8..12], &text[12..16], &text[16..20], &text[20..]].join("-"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn claude(text: &str) -> Claude {
        let common = "program = \"/bin/sh\"\nmodel = \"claude-opus-5-6\"\neffort = \"high\"\n";
        toml::from_str(&format!("{common}{text}")).unwrap()
    }

    fn own<'a>(folder: &'a Path, provider: Option<&'a str>) -> Own<'a> {
        Own {
            work: folder,
            next_to_it: folder,
            cold: false,
            provider,
            budget_usd: None,
            goes_on: false,
            servers: None,
            plugins: &[],
        }
    }

    fn words(setup: &Setup) -> Vec<String> {
        setup.turn(true, None).into_iter().map(|word| word.into_string().unwrap()).collect()
    }

    fn value(setup: &Setup, name: &str) -> Option<String> {
        let last = setup.variables.iter().rev().find(|(one, _)| one == name)?;
        last.1.as_ref().map(|value| value.to_string_lossy().into_owned())
    }

    #[test]
    fn fast_mode_is_off_whatever_somebody_says() {
        let folder = tempfile::tempdir().unwrap();
        let arm = Arm { env: [("CLAUDE_CODE_DISABLE_FAST_MODE".into(), "".into())].into(), ..Arm::default() };
        let asked = claude("settings = { fastMode = true, env = { A = \"1\" }, hooks = { Stop = [1] } }");
        let setup = Setup::new(&asked, &arm, &own(folder.path(), None)).unwrap();
        assert_eq!(value(&setup, "CLAUDE_CODE_DISABLE_FAST_MODE").as_deref(), Some("1"));
        let more = json!({ "hooks": { "Stop": [2] } });
        let arguments = setup.turn(true, Some(&more));
        let at = arguments.iter().position(|word| word == "--settings").unwrap();
        let settings: Value = serde_json::from_str(arguments[at + 1].to_str().unwrap()).unwrap();
        assert_eq!(settings["fastMode"], false);
        assert_eq!(settings["fastModePerSessionOptIn"], true);
        assert_eq!(settings["env"]["A"], "1");
        assert_eq!(settings["hooks"]["Stop"], json!([1, 2]));
    }

    #[test]
    fn what_an_arm_says_becomes_flags() {
        let folder = tempfile::tempdir().unwrap();
        let text = "tools = [\"Bash\", \"Edit\"]\nsetting_sources = []\npermission_mode = \"acceptEdits\"\n";
        let mut own = own(folder.path(), None);
        own.budget_usd = Some(1.5);
        let words = words(&Setup::new(&claude(text), &Arm::default(), &own).unwrap());
        let after = |flag: &str| words[words.iter().position(|word| word == flag).unwrap() + 1].as_str();
        assert_eq!(after("--model"), "claude-opus-5-6");
        assert_eq!(after("--effort"), "high");
        assert_eq!(after("--tools"), "Bash,Edit");
        assert_eq!(after("--setting-sources"), "");
        assert_eq!(after("--permission-mode"), "acceptEdits");
        assert_eq!(after("--max-budget-usd"), "1.5000");
        assert!(words.contains(&"--no-session-persistence".to_owned()));
        let more = Own { goes_on: true, ..own };
        let setup = Setup::new(&claude(text), &Arm::default(), &more).unwrap();
        let session = setup.session.clone().unwrap();
        assert_eq!((session.len(), &session[14..15]), (36, "4"));
        assert!(setup.turn(true, None).ends_with(&["--session-id".into(), session.clone().into()]));
        assert!(setup.turn(false, None).ends_with(&["--resume".into(), session.into()]));
    }

    #[test]
    fn each_mode_prints_what_it_says_and_plugins_are_given_one_by_one() {
        let folder = tempfile::tempdir().unwrap();
        let of = |mode: &str, own: &Own<'_>| {
            words(&Setup::new(&claude(&format!("mode = \"{mode}\"")), &Arm::default(), own).unwrap())
        };
        let plain = own(folder.path(), None);
        for mode in ["text", "json"] {
            let words = of(mode, &plain);
            assert_eq!(words[..5], ["-p", "--output-format", mode, "--permission-prompts", "none"]);
            assert!(!words.contains(&"--include-partial-messages".to_owned()));
        }
        assert_eq!(of("interactive", &plain)[0], "--model");
        let two = ["/copy/a".into(), "/copy/b".into()];
        let words = of("headless", &Own { plugins: &two, ..plain });
        let given: Vec<_> = words.windows(2).filter(|two| two[0] == "--plugin-dir").map(|two| &two[1]).collect();
        assert_eq!(given, ["/copy/a", "/copy/b"]);
    }

    #[test]
    fn the_servers_of_a_task_are_given_in_every_arm() {
        let folder = tempfile::tempdir().unwrap();
        let servers = Servers { names: vec!["a".into(), "b".into()], file: "/copy/.mcp.json".into() };
        let own = Own { servers: Some(&servers), ..own(folder.path(), None) };
        let of = |text: &str, own: &Own<'_>| words(&Setup::new(&claude(text), &Arm::default(), own).unwrap());
        let has = |words: &[String], wanted: &[&str]| words.windows(wanted.len()).any(|some| some == wanted);
        let plain = of("", &own);
        assert!(
            has(&plain, &["--mcp-config", "/copy/.mcp.json", "--allowedTools", "mcp__a__*,mcp__b__*"]),
            "{plain:?}"
        );
        let settings = plain.iter().find(|word| word.contains("enabledMcpjsonServers")).unwrap();
        let settings: Value = serde_json::from_str(settings).unwrap();
        assert_eq!(settings["enabledMcpjsonServers"], json!(["a", "b"]));
        // Whoever measures with their own servers still has them.
        assert!(!plain.contains(&"--strict-mcp-config".to_owned()));
        let arm = "mcp_config = \"/arm.json\"";
        assert!(has(&of(arm, &own), &["--strict-mcp-config", "--mcp-config", "/copy/.mcp.json"]));
        let without = of(arm, &Own { servers: None, ..own });
        assert!(has(&without, &["--strict-mcp-config", "--mcp-config", "/arm.json"]));
        assert!(!without.contains(&"--allowedTools".to_owned()));
    }

    #[test]
    fn a_simulated_run_has_a_folder_of_its_own_and_a_key_that_is_none() {
        let folder = tempfile::tempdir().unwrap();
        let setup = Setup::new(&claude(""), &Arm::default(), &own(folder.path(), Some("http://127.0.0.1:1"))).unwrap();
        assert_eq!(value(&setup, "ANTHROPIC_API_KEY").as_deref(), Some(cc_sim::key::DUMMY));
        assert_eq!(value(&setup, "ANTHROPIC_BASE_URL").as_deref(), Some("http://127.0.0.1:1"));
        let configuration = PathBuf::from(value(&setup, "CLAUDE_CONFIG_DIR").unwrap());
        assert!(configuration.starts_with(folder.path()));
        let state: Value = serde_json::from_slice(&std::fs::read(configuration.join(".claude.json")).unwrap()).unwrap();
        let project = &state["projects"][folder.path().to_str().unwrap()];
        assert_eq!(project["hasTrustDialogAccepted"], true);
        // The real one uses the login that whoever measures has, where they have it.
        let real = Setup::new(&claude(""), &Arm::default(), &own(folder.path(), None)).unwrap();
        assert!(!real.variables.iter().any(|(name, value)| name == "CLAUDE_CONFIG_DIR" && value.is_some()));
        assert!(!real.variables.iter().any(|(name, _)| name == "ANTHROPIC_API_KEY"));
    }

    #[test]
    fn a_run_says_which_folder_of_the_user_it_read_and_not_where_it_is() {
        let home = tempfile::tempdir().unwrap();
        let (usual, work) = (home.path().join(".claude"), home.path().join("work"));
        std::fs::create_dir_all(&usual).unwrap();
        std::fs::create_dir_all(work.join(".claude")).unwrap();
        let sealer = Sealer::new([1; 32]);
        let there = |path: &Path| Some(UserFolder::at(path, &sealer).unwrap());
        let of = |text: &str, env: &[(&str, &Path)], cold: bool, shell: Option<&Path>| {
            let env = env.iter().map(|(name, path)| ((*name).to_owned(), path.display().to_string())).collect();
            let ours = |name: &str| match name {
                "HOME" => Some(home.path().into()),
                "CLAUDE_CONFIG_DIR" => shell.map(OsString::from),
                _ => None,
            };
            user_folder(&claude(text), &Arm { env, ..Arm::default() }, cold, &ours, &sealer)
        };
        assert_eq!(of("", &[], false, None), there(&usual));
        assert_eq!(of("", &[], false, Some(&work)), there(&work));
        assert_eq!(of("", &[("CLAUDE_CONFIG_DIR", &work)], false, None), there(&work));
        assert_eq!(of("", &[("HOME", &work)], false, None), there(&work.join(".claude")));
        // Who moves the folder wins over who moves the home.
        assert_eq!(of("", &[("HOME", &work)], false, Some(&usual)), there(&usual));
        assert_eq!(of("", &[], true, Some(&work)), Some(UserFolder::Made));
        assert_eq!(of("simulate = \"x\"", &[("HOME", &work)], false, None), Some(UserFolder::Made));
        assert_eq!(of("", &[("CLAUDE_CONFIG_DIR", &work)], true, None), there(&work));
        // Nobody knows.
        assert_eq!(of("", &[], false, Some(Path::new("work"))), None);
        assert_eq!(of("", &[], false, Some(&home.path().join("nothing"))), None);
        assert_eq!(of("settings = { env = { CLAUDE_CONFIG_DIR = \"/x\" } }", &[], false, None), None);
    }

    #[test]
    fn another_text_is_another_configuration() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("a.md");
        let sealer = Sealer::new([1; 32]);
        let print = |text: &str, claude: &Claude| {
            std::fs::write(&file, text).unwrap();
            describe(claude, &Arm::default(), None, false, &sealer).unwrap().configuration
        };
        let one =
            Claude { files: [("CLAUDE.md".to_owned(), file.clone())].into(), ..claude("simulate = \"/dev/null\"") };
        assert_eq!(print("a", &one), print("a", &one));
        assert_ne!(print("a", &one), print("b", &one));
        assert_ne!(print("a", &one), print("a", &Claude { tools: Some(vec![]), ..one.clone() }));
        // Another lab with the same is the same.
        let other = folder.path().join("b.md");
        std::fs::write(&other, "a").unwrap();
        let moved = Claude { files: [("CLAUDE.md".to_owned(), other)].into(), ..one.clone() };
        assert_eq!(print("a", &one), print("a", &moved));
        // The model is said by itself.
        assert_eq!(print("a", &one), print("a", &Claude { model: Some("claude-x-1".into()), ..one.clone() }));
    }
}
