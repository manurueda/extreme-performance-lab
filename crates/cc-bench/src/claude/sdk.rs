//! Claude Code through the official Agent SDK for TypeScript, which starts the same program and talks with it.
//!
//! A small driver of ours (`sdk.mjs`) asks the SDK and prints what it says, message by message. In TypeScript those are
//! the lines of `stream-json` as they are, so whoever reads a headless run reads this one. In Python they are objects that
//! have lost some of the names, such as that of the request, and so we do not use it.
//!
//! The SDK has to be there already, in exactly the version that the experiment says. It starts the `claude` of the
//! experiment and not the one that it brings, so that two modes differ in the SDK alone.

use anyhow::{Context, Result, bail};
use lab_core::experiment::Sdk;
use serde_json::{Map, Value, json};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// The program that asks the SDK.
const DRIVER: &str = include_str!("sdk.mjs");
/// What runs it.
const NODE: &str = "node";

/// Why it cannot run. Nothing if it can.
pub fn problem(sdk: &Sdk) -> Option<String> {
    let install =
        format!("npm install --prefix '{}' @anthropic-ai/claude-agent-sdk@{}", sdk.folder.display(), sdk.version);
    if cc_profiler::setup::find(NODE.as_ref()).is_none() {
        return Some("the mode `sdk` needs Node, and there is no `node` here".to_owned());
    }
    let about = sdk.folder.join("node_modules/@anthropic-ai/claude-agent-sdk/package.json");
    let read = std::fs::read(&about).ok().and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
    match read.as_ref().and_then(|about| about["version"].as_str()) {
        Some(version) if version == sdk.version => None,
        Some(version) => Some(format!(
            "the Agent SDK in {} is {version}, and the experiment says {}. Nothing here installs it: `{install}`",
            sdk.folder.display(),
            sdk.version
        )),
        None => Some(format!(
            "there is no Agent SDK in {}, and nothing here installs it: `{install}`",
            sdk.folder.display()
        )),
    }
}

/// What to start in the place of Claude Code: a program and its arguments. `words` are the arguments that a headless
/// Claude Code would get, and the driver goes to `folder`.
pub fn instead(sdk: &Sdk, program: &Path, words: &[OsString], folder: &Path) -> Result<(PathBuf, Vec<OsString>)> {
    let node = cc_profiler::setup::find(NODE.as_ref()).context("there is no `node` here")?;
    let driver = folder.join("sdk.mjs");
    lab_core::jsonl::replace(&driver, DRIVER.as_bytes())?;
    let mut options = options(words)?;
    options.insert("pathToClaudeCodeExecutable".into(), json!(program));
    let sdk =
        sdk.folder.canonicalize().with_context(|| sdk.folder.display().to_string()).map(|at| (at, &sdk.version))?;
    let ask = json!({ "folder": sdk.0, "version": sdk.1, "options": options });
    Ok((node, vec![driver.into(), ask.to_string().into()]))
}

/// The options of `query` that mean the same as these arguments. What has no option of its own goes as it is, in
/// `extraArgs`.
fn options(words: &[OsString]) -> Result<Map<String, Value>> {
    // Without this, the SDK gives the model a prompt that is not the one of Claude Code.
    let mut prompt = json!({ "type": "preset", "preset": "claude_code" });
    let mut options = Map::new();
    let mut extra = Map::new();
    let mut plugins = Vec::new();
    let words: Vec<&str> =
        words.iter().map(|word| word.to_str().context("an argument is not text")).collect::<Result<_>>()?;
    let mut rest = words.iter().copied().peekable();
    while let Some(word) = rest.next() {
        let Some(flag) = word.strip_prefix("--") else {
            if word == "-p" {
                continue;
            }
            bail!("the Agent SDK does not know what `{word}` is");
        };
        let (flag, mut value) = match flag.split_once('=') {
            Some((flag, value)) => (flag, Some(value)),
            None => (flag, None),
        };
        let alone = ["print", "verbose", "include-partial-messages", "no-session-persistence", "strict-mcp-config"];
        let with = [
            "output-format",
            "input-format",
            "model",
            "effort",
            "permission-prompts",
            "permission-mode",
            "tools",
            "setting-sources",
            "settings",
            "session-id",
            "resume",
            "max-budget-usd",
            "append-system-prompt",
            "plugin-dir",
        ];
        if value.is_none() && with.contains(&flag) {
            // Whatever it begins with.
            value = rest.next();
        } else if value.is_none() && !alone.contains(&flag) {
            value = rest.next_if(|next| !next.starts_with("--"));
        }
        let text = value.unwrap_or_default();
        let list = || text.split(',').map(str::trim).filter(|one| !one.is_empty()).collect::<Vec<_>>();
        let mut put = |name: &str, value: Value| options.insert(name.to_owned(), value);
        match flag {
            // The SDK says these by itself.
            "print" | "verbose" | "output-format" | "input-format" => None,
            "include-partial-messages" => put("includePartialMessages", json!(true)),
            "no-session-persistence" => put("persistSession", json!(false)),
            "strict-mcp-config" => put("strictMcpConfig", json!(true)),
            "model" => put("model", json!(text)),
            "effort" => put("effort", json!(text)),
            "permission-prompts" => put("permissionPrompts", json!(text)),
            "permission-mode" => {
                if text == "bypassPermissions" {
                    put("allowDangerouslySkipPermissions", json!(true));
                }
                put("permissionMode", json!(text))
            }
            "setting-sources" => put("settingSources", json!(list())),
            "tools" => put("tools", json!(list())),
            "settings" => put("settings", json!(text)),
            "session-id" => put("sessionId", json!(text)),
            "resume" => put("resume", json!(text)),
            "max-budget-usd" => put("maxBudgetUsd", json!(text.parse::<f64>().context("a budget is a number")?)),
            "append-system-prompt" => {
                prompt["append"] = json!(text);
                None
            }
            // It can be there several times.
            "plugin-dir" => {
                plugins.push(json!({ "type": "local", "path": text }));
                None
            }
            other => {
                extra.insert(other.to_owned(), value.map_or(Value::Null, Value::from));
                None
            }
        };
    }
    options.insert("systemPrompt".to_owned(), prompt);
    if !plugins.is_empty() {
        options.insert("plugins".to_owned(), plugins.into());
    }
    if !extra.is_empty() {
        options.insert("extraArgs".to_owned(), extra.into());
    }
    Ok(options)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_arguments_are_the_same_options() {
        let words = [
            "-p",
            "--output-format",
            "stream-json",
            "--verbose",
            "--include-partial-messages",
            "--permission-prompts",
            "none",
            "--model",
            "claude-opus-5-6",
            "--effort",
            "high",
            "--permission-mode",
            "bypassPermissions",
            "--setting-sources",
            "project,local",
            "--append-system-prompt",
            "--not a flag",
            "--tools",
            "",
            "--max-budget-usd",
            "1.5000",
            "--no-session-persistence",
            "--plugin-dir",
            ".lab/rust",
            "--plugin-dir",
            "/copy/tidy",
            "--strict-mcp-config",
            "--mcp-config",
            "/x.json",
            "--exclude-dynamic-system-prompt-sections",
            "--settings",
            r#"{"fastMode":false}"#,
        ];
        let words = words.map(OsString::from);
        let made = Value::Object(options(&words).unwrap());
        assert_eq!(
            made,
            json!({
                "includePartialMessages": true, "permissionPrompts": "none", "model": "claude-opus-5-6",
                "effort": "high", "permissionMode": "bypassPermissions", "allowDangerouslySkipPermissions": true,
                "settingSources": ["project", "local"], "tools": [], "maxBudgetUsd": 1.5, "persistSession": false,
                "strictMcpConfig": true, "settings": "{\"fastMode\":false}",
                "systemPrompt": { "type": "preset", "preset": "claude_code", "append": "--not a flag" },
                "plugins": [{ "type": "local", "path": ".lab/rust" }, { "type": "local", "path": "/copy/tidy" }],
                "extraArgs": { "mcp-config": "/x.json", "exclude-dynamic-system-prompt-sections": null },
            })
        );
        assert!(options(&["what".into()]).is_err());
    }

    #[test]
    fn another_version_does_not_run() {
        let folder = tempfile::tempdir().unwrap();
        let sdk = |version: &str| Sdk { folder: folder.path().into(), version: version.into() };
        if cc_profiler::setup::find(NODE.as_ref()).is_none() {
            assert!(problem(&sdk("0.3.358")).unwrap().contains("Node"));
            return;
        }
        assert!(problem(&sdk("0.3.358")).unwrap().contains("npm install"));
        let home = folder.path().join("node_modules/@anthropic-ai/claude-agent-sdk");
        std::fs::create_dir_all(&home).unwrap();
        std::fs::write(home.join("package.json"), r#"{ "version": "0.3.357" }"#).unwrap();
        assert!(problem(&sdk("0.3.358")).unwrap().contains("is 0.3.357"));
        assert_eq!(problem(&sdk("0.3.357")), None);
    }
}
