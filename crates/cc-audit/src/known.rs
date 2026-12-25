//! The keys of the settings that the documentation of Claude Code 2.1.358 has. What is not here is not dropped: it is
//! listed as unknown, because the next version has more.

/// Where a key counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Counts {
    /// In any file.
    Anywhere,
    /// Not in what a project shares.
    NotProject,
    /// In what is of the user, on the command line, and in what is managed.
    UserOrManaged,
    /// Only in what is managed.
    Managed,
    /// Only in `~/.claude.json`.
    Global,
}

/// What we know of a key.
#[derive(Debug, Clone, Copy)]
pub struct Key {
    /// Its name. What is inside of it is known too, unless it is one of [`CLOSED`].
    pub name: &'static str,
    /// Where it counts.
    pub counts: Counts,
    /// Whether the documentation says that it changes speed, context or cost.
    pub performance: bool,
    /// What it can be, if there is a list.
    pub values: &'static [&'static str],
    /// Something to say to whoever uses it.
    pub note: &'static str,
}

const fn key(name: &'static str, counts: Counts, performance: bool) -> Key {
    Key { name, counts, performance, values: &[], note: "" }
}

const fn one_of(name: &'static str, counts: Counts, performance: bool, values: &'static [&'static str]) -> Key {
    Key { name, counts, performance, values, note: "" }
}

const fn noted(name: &'static str, note: &'static str) -> Key {
    Key { name, counts: Counts::Anywhere, performance: false, values: &[], note }
}

use Counts::{Anywhere as A, Global as G, Managed as M, NotProject as N, UserOrManaged as U};

/// The modes of the permissions.
pub const MODES: &[&str] = &["default", "acceptEdits", "plan", "auto", "dontAsk", "bypassPermissions", "manual"];
/// The efforts that a file can ask for.
pub const EFFORTS: &[&str] = &["low", "medium", "high", "xhigh"];

/// Those with a list of what they can have inside: anything else there is unknown.
const CLOSED: [&str; 4] = ["permissions", "sandbox", "worktree", "attribution"];

/// All of them.
pub const KEYS: &[Key] = &[
    key("$schema", A, false),
    key("model", A, true),
    one_of("effortLevel", A, true, EFFORTS),
    key("maxEffortLevel", A, true),
    key("modelSettings", A, true),
    key("fastMode", A, true),
    key("fastModePerSessionOptIn", A, false),
    key("alwaysThinkingEnabled", A, true),
    key("showThinkingSummaries", A, false),
    key("autoCompactEnabled", A, true),
    key("autoCompactWindow", A, true),
    key("idleCompaction", A, true),
    one_of("promptCacheTtl", A, true, &["5m", "1h"]),
    key("subagentPromptCacheTtl", A, true),
    key("outputStyle", A, true),
    key("fallbackModel", A, true),
    key("advisorModel", A, true),
    key("availableModels", A, false),
    one_of("availableModelsMatch", M, false, &["prefix", "exact"]),
    key("deniedModels", M, false),
    key("modelPicker", U, false),
    key("modelOverrides", A, false),
    key("env", A, true),
    key("hooks", A, true),
    key("disableAllHooks", A, true),
    key("allowManagedHooksOnly", M, true),
    key("disableCommandPluginSources", M, false),
    key("allowedHttpHookUrls", A, false),
    key("httpHookAllowedEnvVars", A, false),
    key("sandbox", A, false),
    key("sandbox.enabled", A, true),
    key("sandbox.filesystem", A, false),
    key("sandbox.network", A, false),
    key("sandbox.credentials", A, false),
    key("permissions", A, false),
    one_of("permissions.defaultMode", A, true, MODES),
    key("permissions.allow", A, true),
    key("permissions.ask", A, true),
    key("permissions.deny", A, true),
    key("permissions.additionalDirectories", A, false),
    key("permissions.blockReadsOutsideWorkingDirectories", A, false),
    key("permissions.blockWritesOutsideWorkingDirectories", A, false),
    one_of("permissions.disableBypassPermissionsMode", A, false, &["disable"]),
    one_of("permissions.disableAutoMode", A, false, &["disable"]),
    one_of("disableAutoMode", A, false, &["disable"]),
    key("permissions.denyInsteadOfPrompting", U, true),
    key("autoMode", U, true),
    key("useAutoModeDuringPlan", N, false),
    key("skillListingBudgetFraction", A, true),
    key("skillListingMaxDescChars", A, true),
    key("skillOverrides", A, true),
    key("disableBundledSkills", A, true),
    key("disableSkillShellExecution", A, false),
    key("enabledPlugins", A, true),
    key("extraKnownMarketplaces", A, false),
    key("pluginConfigs", U, false),
    key("strictPluginOnlyCustomization", M, true),
    key("syncClaudeAiSkills", A, true),
    key("syncClaudeAiPlugins", A, true),
    key("allowedMcpServers", A, true),
    key("deniedMcpServers", A, true),
    key("enabledMcpjsonServers", A, true),
    key("disabledMcpjsonServers", A, true),
    key("enableAllProjectMcpServers", A, true),
    key("managedMcpServers", M, true),
    key("disableClaudeAiConnectors", A, true),
    key("claudeMdExcludes", A, true),
    key("claudeMd", M, true),
    key("autoMemoryEnabled", A, true),
    key("autoMemoryDirectory", A, true),
    key("plansDirectory", A, false),
    key("bashOutputMaxChars", A, true),
    key("includeGitInstructions", A, true),
    key("precomputeCompactionEnabled", A, true),
    key("statusLine", A, true),
    key("fileSuggestion", A, true),
    key("respectGitignore", A, true),
    key("bashEditDiffEnabled", U, true),
    key("processWrapper", U, true),
    key("worktree", A, false),
    key("worktree.sparsePaths", A, true),
    key("worktree.symlinkDirectories", A, true),
    key("worktree.baseRef", A, false),
    key("worktree.bgIsolation", A, false),
    key("worktree.location", U, false),
    key("promptSuggestionEnabled", A, true),
    key("awaySummaryEnabled", A, true),
    key("enableWorkflows", A, true),
    key("disableWorkflows", A, true),
    key("workflowSizeGuideline", A, true),
    key("workflowKeywordTriggerEnabled", A, true),
    key("ultracode", A, true),
    key("attribution", A, false),
    key("attribution.commit", A, false),
    key("attribution.pr", A, false),
    key("attribution.sessionUrl", A, false),
    noted("includeCoAuthoredBy", "it is deprecated: use `attribution`"),
    key("cleanupPeriodDays", A, false),
    key("desktopSessionCleanupPeriodDays", U, false),
    key("apiKeyHelper", A, false),
    key("awsAuthRefresh", A, false),
    key("awsCredentialExport", A, false),
    key("gcpAuthRefresh", A, false),
    key("customHeadersHelper", U, false),
    key("otelHeadersHelper", A, false),
    key("forceLoginMethod", A, false),
    key("forceLoginOrgUUID", A, false),
    key("forceLoginGatewayUrl", A, false),
    key("enforceAnthropicSignIn", A, false),
    key("allowedProviders", M, false),
    key("autoUpdatesChannel", A, false),
    key("minimumVersion", A, false),
    key("requiredMinimumVersion", M, false),
    key("requiredMaximumVersion", M, false),
    one_of("managedSourcesBehavior", M, false, &["first-wins", "merge"]),
    key("wslInheritsWindowsSettings", M, false),
    key("prependPlugins", A, false),
    key("theme", A, false),
    key("editorMode", A, false),
    key("tui", A, false),
    key("verbose", A, false),
    key("viewMode", A, false),
    key("language", A, false),
    key("timeZone", A, false),
    key("timeFormat", A, false),
    key("voice", A, false),
    key("voiceEnabled", A, false),
    key("spinnerTipsEnabled", A, false),
    key("spinnerVerbs", A, false),
    key("spinnerTipsOverride", A, false),
    key("remoteControlAtStartup", A, false),
    key("disableRemoteControl", A, false),
    key("enableArtifact", A, false),
    noted("disableArtifact", "it is deprecated: use `enableArtifact`"),
    key("crossSessionInbound", A, false),
    key("isolatePeerMachines", A, false),
    key("teammateMode", A, false),
    key("disableAgentView", A, false),
    key("agent", A, true),
    key("sshConfigs", U, false),
    key("sshHostAllowlist", U, false),
    key("sshHostCommands", U, false),
    key("autoConnectIde", G, false),
    key("diffTool", G, false),
    key("copyOnSelect", G, false),
    key("copyFullResponse", G, false),
    key("claudeInChromeDefaultEnabled", G, true),
    key("prStatusFooterEnabled", G, false),
    key("leftArrowOpensAgents", G, false),
    key("externalEditorContext", G, false),
    key("defaultToAgentsView", G, false),
    key("showNotificationPreviews", G, false),
    key("skipDangerousModePermissionPrompt", N, false),
    noted("keybindingFlavor", "it has no effect"),
    noted("teammateDefaultModel", "it is gone since 2.1.234"),
    noted("permissionExplainerEnabled", "it is gone since 2.1.257"),
    noted("taskOutputMaxChars", "it is gone since 2.1.277"),
    noted("skipAutoPermissionPrompt", "it has no effect since 2.1.353"),
    noted("feedbackDrafts", "it is gone since December 2026"),
];

/// What we know of the key at this path, if anything.
pub fn find(path: &[String]) -> Option<&'static Key> {
    let exact = |name: &str| KEYS.iter().find(|key| key.name == name);
    let top = path.first()?;
    if let Some(second) = path.get(1)
        && let Some(key) = exact(&format!("{top}.{second}"))
    {
        return Some(key);
    }
    exact(top).filter(|_| path.len() == 1 || !CLOSED.contains(&top.as_str()))
}

/// The options and the commands that `claude --help` of 2.1.358 tells. The documentation says that there are more.
pub const OPTIONS: &[&str] = &[
    "--add-dir",
    "--agent",
    "--agents",
    "--allow-account-switch",
    "--allow-dangerously-skip-permissions",
    "--allowed-tools",
    "--allowedTools",
    "--append-system-prompt",
    "--autocompact",
    "--ax-screen-reader",
    "--background",
    "--bare",
    "--betas",
    "--bg",
    "--brief",
    "--chrome",
    "--cloud",
    "--continue",
    "--dangerously-skip-permissions",
    "--debug",
    "--debug-file",
    "--desktop",
    "--disable-slash-commands",
    "--disallowed-tools",
    "--disallowedTools",
    "--effort",
    "--environment",
    "--exclude-dynamic-system-prompt-sections",
    "--fallback-model",
    "--file",
    "--fork-session",
    "--forward-subagent-text",
    "--from-pr",
    "--help",
    "--ide",
    "--include-hook-events",
    "--include-partial-messages",
    "--input-format",
    "--json-schema",
    "--max-budget-usd",
    "--mcp-config",
    "--model",
    "--name",
    "--no-chrome",
    "--no-session-persistence",
    "--output-format",
    "--permission-mode",
    "--permission-prompts",
    "--plugin-dir",
    "--plugin-url",
    "--print",
    "--prompt-suggestions",
    "--remote-control",
    "--remote-control-session-name-prefix",
    "--replay-user-messages",
    "--restricted",
    "--resume",
    "--safe-mode",
    "--session-id",
    "--setting-sources",
    "--settings",
    "--strict-mcp-config",
    "--system-prompt",
    "--system-prompt-snapshot",
    "--teleport",
    "--tmux",
    "--tools",
    "--verbose",
    "--version",
    "--worktree",
    "accept-program",
    "agents",
    "attach",
    "auth",
    "auto-mode",
    "doctor",
    "gateway",
    "import",
    "install",
    "kill",
    "logs",
    "mcp",
    "plugin",
    "plugins",
    "purge",
    "respawn",
    "rm",
    "setup-token",
    "stop",
    "ultrareview",
    "update",
    "upgrade",
];

/// The commands of a session that the documentation names. There are more.
pub const COMMANDS: &[&str] = &[
    "autocompact",
    "clear",
    "compact",
    "config",
    "context",
    "doctor",
    "effort",
    "fast",
    "heapdump",
    "import",
    "init",
    "mcp",
    "memory",
    "model",
    "permissions",
    "plugin",
    "reload-skills",
    "resume",
    "rewind",
    "skill-doctor",
    "status",
    "subtask",
];

/// The agents that Claude Code brings.
pub const AGENTS: &[&str] =
    &["Explore", "Plan", "general-purpose", "statusline-setup", "claude-code-guide", "web-fetch", "claude"];

#[cfg(test)]
mod tests {
    use super::*;

    fn known(path: &str) -> bool {
        find(&path.split('.').map(str::to_owned).collect::<Vec<_>>()).is_some()
    }

    #[test]
    fn what_is_inside_of_a_key_is_known_unless_there_is_a_list() {
        assert!(known("model") && known("env.ANYTHING") && known("permissions.allow"));
        assert!(known("sandbox.network.allowedDomains") && known("permissions"));
        assert!(!known("permissions.telepathy") && !known("sandbox.x") && !known("tomorrow"));
    }

    #[test]
    fn no_key_is_there_twice() {
        let names: std::collections::BTreeSet<_> = KEYS.iter().map(|key| key.name).collect();
        assert_eq!(names.len(), KEYS.len());
    }
}
