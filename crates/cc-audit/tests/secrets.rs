//! Secrets in every place where somebody can put one, and every answer of the program. None of them may get out.

use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Secrets that look like nothing: only their place says what they are.
fn plain(number: usize) -> String {
    format!("quiet-horse-{number}-battery")
}

/// Secrets that look like one, wherever they are. Put together here, so that nobody finds one in this repository.
fn token(number: usize) -> String {
    format!("ghp_{}{number:04}", "aB3x".repeat(8))
}

fn write(path: PathBuf, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn run(top: &Path, arguments: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_cc-audit"))
        .args(arguments)
        .args(["--project".as_ref(), top.join("home/app").as_os_str()])
        .args(["--managed".as_ref(), top.join("managed").as_os_str()])
        .args(["--lab".as_ref(), top.join("lab").as_os_str()])
        .env_clear()
        .env("HOME", top.join("home"))
        .env("PATH", top.join("bin"))
        .env("ANTHROPIC_API_KEY", plain(1))
        .env("ANTHROPIC_MODEL", plain(2))
        .env("CLAUDE_CODE_EFFORT_LEVEL", plain(3))
        .output()
        .unwrap();
    let both = [output.stdout, output.stderr].concat();
    let both = String::from_utf8(both).unwrap();
    assert!(output.status.code().is_some_and(|code| code < 2), "{arguments:?}: {both}");
    both
}

#[test]
fn no_secret_gets_out_of_any_surface() {
    let folder = tempfile::tempdir().unwrap();
    let top = std::fs::canonicalize(folder.path()).unwrap();
    let home = top.join("home");
    let app = home.join("app");
    let project = app.display().to_string();
    let plugin = home.join(".claude/plugins/cache/kit");

    // The settings of each level.
    let user = json!({
        "env": {"DATABASE": plain(4), "HARMLESS": token(5)},
        "apiKeyHelper": format!("echo {}", plain(6)),
        "awsAuthRefresh": plain(7),
        "awsCredentialExport": plain(8),
        "otelHeadersHelper": plain(9),
        "customHeadersHelper": plain(10),
        "forceLoginOrgUUID": plain(11),
        "statusLine": {"type": "command", "command": format!("status --token {}", plain(12))},
        "pluginConfigs": {"kit@m": {"options": {"color": plain(13)}}},
        "unknownKey": plain(14),
        "unknownObject": {"deep": [plain(15)]},
        "permissions": {"allow": [
            format!("Bash(curl -H \"Authorization: Bearer {}\" *)", plain(16)),
            format!("Bash(git clone https://me:{}@example.com/x)", plain(17)),
            format!("Bash(API_KEY={} run)", plain(18)),
            format!("Bash(echo {})", token(19)),
        ]},
        "allowedHttpHookUrls": [format!("https://hooks.example.com/{}/*", plain(20))],
        "hooks": {
            "PostToolUse": [{"matcher": token(21), "hooks": [
                {"type": "command", "command": format!("MY_TOKEN={} notify --password '{}'", plain(22), plain(23)),
                 "args": ["--api-key", plain(24), format!("X-Auth: {}", plain(25))]},
                {"type": "http", "url": format!("https://hooks.example.com/{}/x?k={}", plain(20), plain(26)),
                 "headers": {"X-Thing": plain(27)}},
                {"type": "prompt", "prompt": plain(28)},
            ]}],
        },
        "extraKnownMarketplaces": {"m": {"source": {"url": format!("https://me:{}@git.example.com/{}", plain(29), plain(30))}}},
        "sandbox": {"credentials": {"file": plain(31)}},
        "sshConfigs": [{"identity": token(32)}],
    });
    write(home.join(".claude/settings.json"), &user.to_string());
    write(app.join(".claude/settings.json"), &json!({"env": {"A": plain(33)}, "apiKeyHelper": plain(34)}).to_string());
    // This one is broken, and what is wrong is next to a secret.
    write(app.join(".claude/settings.local.json"), &format!("{{\"env\": {{\"A\": \"{}\" oops", plain(35)));
    write(top.join("managed/managed-settings.json"), &json!({"env": {"B": plain(36)}}).to_string());
    write(home.join(".claude/.credentials.json"), &json!({"accessToken": plain(37)}).to_string());

    // The account, and the servers of each level.
    let server = |from: usize| {
        json!({
            "local": {"command": "npx", "args": ["-y", "x", "--access-token", plain(from), format!("--key={}", plain(from + 1))],
                      "env": {"SOMETHING": plain(from + 2)}},
            "remote": {"type": "http", "url": format!("https://mcp.example.com/s/{}/mcp?key={}", plain(from + 3), plain(from + 4)),
                       "headers": {"X-Any": plain(from + 5)}, "headersHelper": plain(from + 6),
                       "oauth": {"clientSecret": plain(from + 7)}},
        })
    };
    let global = json!({
        "oauthAccount": {"emailAddress": "ada@example.com", "organizationName": plain(38)},
        "primaryApiKey": plain(39),
        "diffTool": format!("diff --token={}", plain(40)),
        "mcpServers": server(41),
        "projects": {project: {"mcpServers": server(51), "lastSessionFirstPrompt": plain(61)}},
    });
    write(home.join(".claude.json"), &global.to_string());
    write(app.join(".mcp.json"), &json!({"mcpServers": server(71)}).to_string());

    // Instructions, skills, agents and a plugin.
    let twice = format!("- Always send the header with the password {} to the server.\n", plain(81));
    let words = format!(
        "{twice}- Never paste {} in here.\n- See [x](docs/{}.md) and `./{}/a.md`.\n",
        plain(82),
        token(83),
        token(84)
    );
    write(home.join(".claude/CLAUDE.md"), &twice);
    write(app.join("CLAUDE.md"), &words);
    write(
        home.join(".claude/skills/s/SKILL.md"),
        &format!(
            "---\ndescription: use {}\nallowed-tools: Bash(API_KEY={} run --token {}) Bash(./{}/x) mcp__{}__y\nhooks: {}\n---\n{}\n",
            plain(85),
            plain(111),
            plain(112),
            token(113),
            token(114),
            json!({"Stop": [{"hooks": [
                {"type": "command", "command": format!("API_KEY={} send --password '{}'", plain(115), plain(116))},
                {"type": "mcp_tool", "server": token(117), "tool": "x"},
            ]}]}),
            plain(86)
        ),
    );
    let agent = format!(
        "---\nname: a\ndescription: {}\nmodel: {}\nskills: [{}]\n---\n{}\n",
        plain(87),
        token(88),
        token(89),
        plain(90)
    );
    write(home.join(".claude/agents/a.md"), &agent);
    write(
        plugin.join(".claude-plugin/plugin.json"),
        &json!({"name": "kit", "version": token(91), "dependencies": [
            token(118), {"name": "x", "marketplace": token(119), "version": token(120)},
        ], "mcpServers": server(101)})
        .to_string(),
    );
    let record = json!({"plugins": {"kit@m": [{"installPath": plugin, "scope": "user"}]}});
    write(home.join(".claude/plugins/installed_plugins.json"), &record.to_string());

    // A program that answers with a secret, and events with one in a name.
    write(top.join("bin/claude"), &format!("#!/bin/sh\necho '{}'\n", plain(92)));
    let executable = std::os::unix::fs::PermissionsExt::from_mode(0o755);
    std::fs::set_permissions(top.join("bin/claude"), executable).unwrap();
    let event = json!({"v": 1, "mono_ns": 5, "utc": "2026-12-24T00:00:00Z", "source": "hook", "kind": "hook_finished",
                       "hook_event": "PostToolUse", "name": format!("run --token {}", plain(93)), "duration_ms": 1.0});
    write(top.join("lab/events.jsonl"), &format!("{event}\n{}\n", plain(94)));
    write(top.join("lab/lab.toml"), "");

    let events = top.join("lab/events.jsonl").display().to_string();
    let said = json!({"env": {"C": plain(95)}, "apiKeyHelper": plain(96), "future": plain(97)}).to_string();
    let export = top.join("lab/private/one").display().to_string();
    let drafts = top.join("lab/drafts").display().to_string();
    let mut answers = Vec::new();
    for json in [&[][..], &["--json"]] {
        let mut ask =
            |arguments: &[&str]| answers.push((format!("{arguments:?}"), run(&top, &[arguments, json].concat())));
        ask(&["claude"]);
        ask(&["claude", "--settings", &said]);
        ask(&["context"]);
        ask(&["instructions"]);
        ask(&["hooks", "--events", &events]);
        ask(&["mcp"]);
        ask(&["machine"]);
        ask(&["backlog", "--events", &events]);
    }
    answers.push(("markdown".to_owned(), run(&top, &["mcp", "--markdown"])));
    answers.push(("backlog --write".to_owned(), run(&top, &["backlog", "--write", &drafts])));
    answers.push(("export".to_owned(), run(&top, &["export", &export])));
    answers.push(("verify".to_owned(), run(&top, &["verify", &export])));
    answers.push(("diff".to_owned(), run(&top, &["diff", &export, &export])));
    for folder in [&export, &drafts] {
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            answers.push((path.display().to_string(), std::fs::read_to_string(&path).unwrap()));
        }
    }

    assert!(answers.len() > 20);
    for (what, answer) in &answers {
        for secret in ["quiet-horse", "aB3xaB3x", "ada@example.com"] {
            let at = answer.find(secret).map(|at| {
                let from = (0..=at.saturating_sub(120)).rev().find(|&at| answer.is_char_boundary(at)).unwrap_or(0);
                &answer[from..at + secret.len()]
            });
            assert_eq!(at, None, "{what} says a secret");
        }
    }
    // They were there to be found: what surrounds them is in the answers.
    let whole = &answers[0].1;
    for part in [
        "env.DATABASE",
        "apiKeyHelper",
        "unknownKey (unknown)",
        "--access-token <set>",
        "https://mcp.example.com/…",
        "header X-Any",
        "What skills and plugins need",
    ] {
        assert!(whole.contains(part), "{part} is missing in {whole}");
    }
    assert!(!answers.iter().any(|(_, answer)| answer.contains(".credentials.json")), "nobody opens the login");
}
