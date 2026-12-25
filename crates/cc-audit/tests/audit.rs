//! The program and the library with homes and projects that the tests make. Nothing of whoever runs them is looked at.

use cc_audit::hooks::Behind;
use cc_audit::instructions::{Kind, Sure, findings};
use cc_audit::inventory::Inventory;
use cc_audit::mcp::ServerState;
use cc_audit::memory::When;
use cc_audit::places::Origin;
use cc_audit::settings::State;
use cc_audit::skills::Listed;
use cc_audit::{Audit, Places, audit, context::Context, diff::diff};
use lab_core::Observed;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// A home, a project, the folder of an organisation and a lab, all in a temporary folder.
struct World {
    folder: tempfile::TempDir,
}

impl World {
    fn new() -> Self {
        let world = Self { folder: tempfile::tempdir().unwrap() };
        for folder in ["home/.claude", "home/work/app", "managed", "lab", "bin"] {
            std::fs::create_dir_all(world.path(folder)).unwrap();
        }
        world.write("lab/lab.toml", "");
        world
    }

    fn path(&self, name: &str) -> PathBuf {
        std::fs::canonicalize(self.folder.path()).unwrap().join(name)
    }

    fn write(&self, name: &str, text: &str) -> &Self {
        let path = self.path(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
        self
    }

    fn json(&self, name: &str, value: Value) -> &Self {
        self.write(name, &value.to_string())
    }

    fn program(&self, name: &str, text: &str) -> &Self {
        self.write(name, text);
        std::fs::set_permissions(self.path(name), std::fs::Permissions::from_mode(0o755)).unwrap();
        self
    }

    fn places(&self) -> Places {
        let environment = BTreeMap::from([("PATH".to_owned(), self.path("bin").display().to_string())]);
        let mut places = Places::of(&self.path("home/work/app"), Some(&self.path("home")), environment).unwrap();
        places.managed = self.path("managed");
        places
    }

    fn audit(&self) -> Audit {
        audit(&self.places(), None).unwrap()
    }

    fn run(&self, arguments: &[&str], environment: &[(&str, &str)]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_cc-audit"))
            .args(arguments)
            .arg("--project")
            .arg(self.path("home/work/app"))
            .arg("--managed")
            .arg(self.path("managed"))
            .arg("--lab")
            .arg(self.path("lab"))
            .env_clear()
            .env("HOME", self.path("home"))
            .env("PATH", self.path("bin"))
            .envs(environment.iter().copied())
            .current_dir(self.path("lab"))
            .output()
            .unwrap()
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).unwrap()
}

fn setting<'a>(inventory: &'a Inventory, key: &str) -> &'a cc_audit::settings::Setting {
    inventory.settings.iter().find(|one| one.key == key).unwrap_or_else(|| panic!("no {key}"))
}

#[test]
fn an_empty_home_is_an_answer() {
    let world = World::new();
    let all = world.audit().inventory;
    assert!(all.installations.is_empty() && all.settings.is_empty() && all.hooks.is_empty() && all.servers.is_empty());
    assert!(all.mind.model.value().is_none() && !all.mind.fast.on);
    assert_eq!(all.permissions.mode, "default");
    for command in ["claude", "context", "instructions", "hooks", "mcp", "backlog"] {
        let output = world.run(&[command], &[]);
        assert!(output.status.success(), "{command}: {}", text(&output.stderr));
        assert!(!output.stdout.is_empty(), "{command}");
        assert!(world.run(&[command, "--json"], &[]).status.success(), "{command} --json");
    }
}

#[test]
fn every_level_has_its_place_and_the_highest_one_wins() {
    let world = World::new();
    world
        .json("managed/managed-settings.json", json!({"cleanupPeriodDays": 10, "language": "a"}))
        .json("managed/managed-settings.d/20-b.json", json!({"language": "c"}))
        .json("managed/managed-settings.d/10-a.json", json!({"language": "b", "permissions": {"deny": ["Bash(rm *)"]}}))
        .json("managed/managed-settings.d/.hidden.json", json!({"language": "no"}))
        .json("home/work/app/.claude/settings.local.json", json!({"language": "local", "theme": "local"}))
        .json("home/work/app/.claude/settings.json", json!({"theme": "project", "editorMode": "project"}))
        .json(
            "home/.claude/settings.json",
            json!({
                "theme": "user", "editorMode": "user", "verbose": true, "model": "claude-opus-4-7",
                "permissions": {"allow": ["Bash(rm -rf x)", "Read"]}, "newKeyOfTomorrow": 7,
            }),
        );
    let all = world.audit().inventory;
    let is = |key: &str| (setting(&all, key).value.clone().unwrap(), setting(&all, key).from.clone());
    assert_eq!(is("language"), (json!("c"), vec![Origin::Managed]));
    assert_eq!(is("theme"), (json!("local"), vec![Origin::Local]));
    assert_eq!(is("editorMode"), (json!("project"), vec![Origin::Project]));
    assert_eq!(is("verbose"), (json!(true), vec![Origin::User]));
    assert_eq!(setting(&all, "theme").others.len(), 2);
    assert!(!setting(&all, "newKeyOfTomorrow").known);
    assert_eq!(all.mind.model, Observed::Known("claude-opus-4-7".to_owned()));
    assert_eq!(all.mind.effort.value().map(String::as_str), Some("xhigh"));
    // The deny of the organisation is looked at before what the user allows.
    let allow = all.permissions.rules.iter().find(|rule| rule.rule == "Bash(rm -rf x)").unwrap();
    assert!(allow.notes[0].contains("never counts"), "{allow:?}");
}

#[test]
fn the_first_source_of_an_organisation_is_the_only_one_unless_it_says_so() {
    let world = World::new();
    world
        .json("home/.claude/remote-settings.json", json!({"language": "remote"}))
        .json("managed/managed-settings.json", json!({"theme": "file"}));
    let all = world.audit().inventory;
    assert!(all.settings.iter().all(|one| one.key != "theme"));
    assert!(all.sources.iter().any(|one| matches!(&one.state, State::Ignored(_))));
    world.json("managed/managed-settings.json", json!({"theme": "file", "managedSourcesBehavior": "merge"}));
    assert_eq!(setting(&world.audit().inventory, "theme").value, Some(json!("file")));
    // One that says nothing does not count as the first.
    world
        .json("home/.claude/remote-settings.json", json!({}))
        .json("managed/managed-settings.json", json!({"theme": "x"}));
    assert_eq!(setting(&world.audit().inventory, "theme").value, Some(json!("x")));
}

#[test]
fn a_broken_file_is_said_and_the_rest_goes_on() {
    let world = World::new();
    world
        .write("home/work/app/.claude/settings.json", "{\"model\": \"opus\", // no\n}")
        .write("home/.claude.json", "[1, 2")
        .write("home/work/app/.mcp.json", "")
        .json("home/.claude/settings.json", json!({"model": "opus"}));
    let all = world.audit().inventory;
    let project = all.sources.iter().find(|one| one.from == Origin::Project).unwrap();
    assert!(matches!(&project.state, State::Broken(why) if why.contains("line 1")));
    assert_eq!(all.mind.model, Observed::Known("opus".to_owned()));
    assert!(!all.mind.model_pinned);
    assert_eq!(all.problems.len(), 3, "{:?}", all.problems);
}

#[test]
fn fast_mode_is_said_aloud() {
    let world = World::new();
    world.json("home/.claude/settings.json", json!({"fastMode": true}));
    let output = world.run(&["claude"], &[]);
    assert!(text(&output.stderr).contains("FAST MODE IS ON"));
    assert!(text(&output.stdout).starts_with("FAST MODE IS ON"));
    let off = world.run(&["claude", "--settings", "{\"fastMode\": false}"], &[]);
    assert!(!text(&off.stdout).contains("FAST MODE IS ON"));
    assert!(text(&off.stderr).contains("asks for fast mode"));
    let variable = world.run(&["claude"], &[("CLAUDE_CODE_DISABLE_FAST_MODE", "1")]);
    assert!(!text(&variable.stderr).contains("FAST MODE IS ON"));
}

#[test]
fn installations_say_their_method_and_their_version() {
    let world = World::new();
    world
        .program("home/.local/share/claude/versions/2.1.358", "#!/bin/sh\nexit 9\n")
        .json("npm/node_modules/@anthropic-ai/claude-code/package.json", json!({"version": "2.1.300"}))
        .program("npm/node_modules/@anthropic-ai/claude-code/cli.js", "#!/bin/sh\nexit 9\n")
        .program("bin/claude", "#!/bin/sh\n[ \"$1\" = --version ] && echo '2.1.200 (Claude Code)'\n");
    std::fs::create_dir_all(world.path("home/.local/bin")).unwrap();
    std::fs::create_dir_all(world.path("other")).unwrap();
    let link = |from: &str, to: &str| std::os::unix::fs::symlink(world.path(from), world.path(to)).unwrap();
    link("home/.local/share/claude/versions/2.1.358", "home/.local/bin/claude");
    link("npm/node_modules/@anthropic-ai/claude-code/cli.js", "other/claude");
    let mut places = world.places();
    let path = format!("{}:{}", world.path("bin").display(), world.path("other").display());
    places.environment.insert("PATH".to_owned(), path);
    let all = audit(&places, None).unwrap().inventory.installations;
    let versions: Vec<_> = all.iter().map(|one| one.version.value().unwrap().as_str()).collect();
    assert_eq!(versions, ["2.1.200", "2.1.300", "2.1.358"]);
    let methods: Vec<_> = all.iter().map(|one| serde_json::to_value(one.method).unwrap()).collect();
    assert_eq!(methods, ["unknown", "npm", "native"]);
    assert!(all[0].first && !all[2].first && all[2].updates_itself);
}

/// Says that it is this version, and that it has these options after those that we know, without `--effort`.
fn claude(world: &World, version: &str, more: &str) {
    let known = cc_audit::known::OPTIONS.iter().filter(|name| name.starts_with("--") && **name != "--effort");
    let known: String = known.map(|name| format!("  {name} <x>  What it does\n")).collect();
    let help = format!("Usage: claude [options]\n\nOptions:\n{known}{more}");
    let text =
        format!("#!/bin/sh\n[ \"$1\" = --version ] && echo '{version} (Claude Code)' || /bin/cat <<'END'\n{help}END\n");
    world.program("bin/claude", &text);
}

#[test]
fn another_version_than_the_one_that_we_know_is_said() {
    let world = World::new();
    let commands: String = cc_audit::known::OPTIONS
        .iter()
        .filter(|name| !name.starts_with('-'))
        .map(|name| format!("  {name}  What it does\n"))
        .collect();
    let known = cc_audit::inventory::DOCUMENTED;
    claude(&world, known, &format!("  -e, --effort <level>  How much\n\nCommands:\n{commands}"));
    let before = world.audit().inventory;
    let options = before.options.value().unwrap();
    assert_eq!(options.names.len(), cc_audit::known::OPTIONS.len());
    assert!(options.new.is_empty() && options.gone.is_empty() && before.another_one().is_empty(), "{options:?}");

    claude(&world, "9.0.1", &format!("  --teleport-home  Back\n\nCommands:\n{commands}"));
    let after = world.audit().inventory;
    let options = after.options.value().unwrap();
    assert_eq!(
        (&options.new[..], &options.gone[..]),
        (&["--teleport-home".to_owned()][..], &["--effort".to_owned()][..])
    );
    let said = text(&world.run(&["claude"], &[]).stdout);
    for words in ["the one that starts is 9.0.1", "do not know: --teleport-home", "any more: --effort"] {
        assert!(said.contains(words), "{said}");
    }
    let changes = diff(&before, &after);
    let what: Vec<_> = changes.changes.iter().map(|one| (one.what.as_str(), one.matters)).collect();
    let option = |name: &str| format!("option of Claude Code: {name}");
    let (gone, new) = (option("--effort"), option("--teleport-home"));
    assert_eq!(what, [("Claude Code", true), (gone.as_str(), false), (new.as_str(), false)]);
}

#[test]
fn instructions_load_in_their_order_with_what_they_import() {
    let world = World::new();
    let app = "home/work/app";
    world
        .write("managed/CLAUDE.md", "managed\n")
        .write("home/.claude/CLAUDE.md", "user, see @more.md\n")
        .write("home/.claude/more.md", "one @a.md\n")
        .write("home/.claude/a.md", "@b.md")
        .write("home/.claude/b.md", "@c.md")
        .write("home/.claude/c.md", "@d.md")
        .write("home/.claude/d.md", "too deep")
        .write("home/.claude/rules/tone.md", "short\n")
        .write("home/work/CLAUDE.md", "above\n")
        .write(&format!("{app}/CLAUDE.md"), "<!-- a comment -->\nproject @docs/x.md and @../../outside.md `@no.md`\n")
        .write(&format!("{app}/docs/x.md"), "x\n")
        .write(&format!("{app}/no.md"), "no\n")
        .write("home/outside.md", "outside\n")
        .write(&format!("{app}/CLAUDE.local.md"), "local\n")
        .write(&format!("{app}/AGENTS.md"), "agents\n")
        .write(&format!("{app}/.claude/rules/api.md"), "---\npaths:\n  - src/api/**\n---\napi\n")
        .write(&format!("{app}/.claude/rules/old.md"), "old\n")
        .write(&format!("{app}/web/CLAUDE.md"), "web\n")
        .write(&format!("{app}/node_modules/x/CLAUDE.md"), "not ours\n")
        .json("home/.claude/settings.json", json!({"claudeMdExcludes": ["**/rules/old.md"]}));
    let all = world.audit().inventory;
    let start: Vec<_> =
        all.instructions.iter().filter(|one| one.when == When::Start).map(|one| one.file.as_str()).collect();
    let managed = world.path("managed/CLAUDE.md").display().to_string();
    let c = "~/.claude/c.md";
    let expected = [
        &managed,
        "~/.claude/CLAUDE.md",
        "~/.claude/more.md",
        "~/.claude/a.md",
        "~/.claude/b.md",
        c,
        "~/.claude/rules/tone.md",
        "~/work/CLAUDE.md",
        "./CLAUDE.md",
        "./docs/x.md",
        "./CLAUDE.local.md",
    ];
    assert_eq!(start, expected);
    let find = |file: &str| all.instructions.iter().find(|one| one.file == file).unwrap();
    assert!(matches!(find("./.claude/rules/api.md").when, When::Needed(_)));
    assert!(matches!(find("./.claude/rules/old.md").when, When::Never(_)));
    assert!(matches!(find("./AGENTS.md").when, When::Never(_)));
    assert!(matches!(find("./web/CLAUDE.md").when, When::Needed(_)));
    assert!(matches!(find("~/outside.md").when, When::Unknown(_)));
    assert_eq!(find("./docs/x.md").imported_by.as_deref(), Some("./CLAUDE.md"));
    assert!(find("./CLAUDE.md").sent_bytes < find("./CLAUDE.md").bytes);
    assert!(all.instructions.iter().all(|one| !one.file.contains("node_modules") && one.file != "./no.md"));

    // Without any CLAUDE.md of the project, AGENTS.md is the one that counts, and that of the user does not matter.
    let other = World::new();
    other.write("home/.claude/CLAUDE.md", "user").write("home/work/app/AGENTS.md", "agents");
    let all = other.audit().inventory;
    assert_eq!(all.instructions.iter().filter(|one| one.when == When::Start).count(), 2);
}

#[test]
fn the_memory_of_a_project_is_of_its_main_checkout() {
    let world = World::new();
    std::fs::create_dir_all(world.path("home/work/.git")).unwrap();
    let key: String = world.path("home/work").display().to_string();
    let key: String = key.chars().map(|one| if one.is_ascii_alphanumeric() { one } else { '-' }).collect();
    world
        .write(&format!("home/.claude/projects/{key}/memory/MEMORY.md"), &"- a line\n".repeat(300))
        .write(&format!("home/.claude/projects/{key}/memory/topic.md"), "more\n")
        .json("home/work/.claude/settings.local.json", json!({"theme": "of the checkout"}));
    let all = world.audit().inventory;
    let index = all.instructions.iter().find(|one| one.file.ends_with("MEMORY.md")).unwrap();
    assert_eq!((index.when.clone(), index.sent_bytes), (When::Start, 200 * 9));
    assert!(all.instructions.iter().any(|one| one.file.ends_with("topic.md") && matches!(one.when, When::Needed(_))));
    assert_eq!(setting(&all, "theme").from, [Origin::Local]);
}

#[test]
fn skills_and_agents_have_opposite_orders() {
    let world = World::new();
    let skill = |body: &str| format!("---\ndescription: does things\n---\n{body}\n");
    let agent = "---\nname: helper\ndescription: helps\ntools: Read, Bash(git log *, x)\n---\nbody\n";
    world
        .write("home/.claude/skills/ship/SKILL.md", &skill("user"))
        .write("home/work/app/.claude/skills/ship/SKILL.md", &skill("project"))
        .write("home/work/app/.claude/skills/quiet/SKILL.md", "---\ndisable-model-invocation: yes\n---\nx\n")
        .write("home/work/app/.claude/skills/broken/SKILL.md", "---\ndescription: a: b: c\n---\nx\n")
        .write("home/work/app/.claude/skills/api/SKILL.md", "---\ndescription: d\npaths: src/**\n---\nx\n")
        .write("home/work/app/.claude/commands/go.md", "Go on\n")
        .write("home/.claude/agents/a.md", agent)
        .write("home/work/app/.claude/agents/deep/b.md", agent)
        .write("home/work/app/.claude/agents/README.md", "not an agent\n")
        .json("home/.claude.json", json!({"skillUsage": {"ship": {"usageCount": 4, "lastUsedAt": 1}}}))
        .json("home/.claude/settings.json", json!({"skillOverrides": {"go": "name-only"}}));
    let all = world.audit().inventory;
    let find = |name: &str, from: Origin| all.skills.iter().find(|one| one.name == name && one.from == from).unwrap();
    assert_eq!(find("ship", Origin::User).listed, Listed::Whole);
    assert_eq!(find("ship", Origin::User).listed_chars, 4 + 11);
    assert_eq!(find("ship", Origin::User).used, Some(4));
    assert_eq!(find("ship", Origin::Project).hidden_by, Some(Origin::User));
    assert!(matches!(find("quiet", Origin::Project).listed, Listed::No(_)));
    assert!(matches!(find("api", Origin::Project).listed, Listed::Later(_)));
    assert!(!find("broken", Origin::Project).notes.is_empty());
    let go = find("go", Origin::Project);
    assert!(go.command && go.listed == Listed::Name && go.listed_chars == 2);
    assert_eq!(all.agents.len(), 2);
    let user = all.agents.iter().find(|one| one.from == Origin::User).unwrap();
    assert_eq!(user.hidden_by, Some(Origin::Project));
    assert_eq!(user.tools, Some(2));
}

/// A plugin with one of each thing, and the record that says that it is installed.
fn with_plugin(world: &World) {
    let root = "home/.claude/plugins/cache/m/kit/1.0.0";
    world
        .json(
            &format!("{root}/.claude-plugin/plugin.json"),
            json!({
                "name": "kit", "version": "1.0.0", "commands": ["./extra.md", "../../../../../CLAUDE.md"],
                "mcpServers": {"inline": {"command": "node", "args": ["${CLAUDE_PLUGIN_ROOT}/s.js"]}},
            }),
        )
        .write(&format!("{root}/skills/lift/SKILL.md"), "---\ndescription: lifts\n---\nx\n")
        .write(&format!("{root}/commands/unused.md"), "replaced by the manifest\n")
        .write(&format!("{root}/extra.md"), "extra\n")
        .write(&format!("{root}/agents/worker.md"), "---\nname: worker\ndescription: w\nhooks: {}\n---\nx\n")
        .json(
            &format!("{root}/hooks/hooks.json"),
            json!({"hooks": {"Stop": [
                {"hooks": [{"type": "command", "command": "${CLAUDE_PLUGIN_ROOT}/scripts/done.sh"}]}
            ]}}),
        )
        .write(&format!("{root}/scripts/done.sh"), "#!/bin/sh\necho '{\"decision\": \"block\"}'\n")
        .json(&format!("{root}/.mcp.json"), json!({"mcpServers": {"shared": {"command": "kit-server"}}}))
        .json(
            "home/.claude/plugins/installed_plugins.json",
            json!({"version": 2, "plugins": {
                "kit@m": [{"scope": "user", "installPath": world.path(root), "version": "1.0.0"}],
            }}),
        );
}

#[test]
fn a_plugin_brings_its_things_only_when_it_is_on() {
    let world = World::new();
    with_plugin(&world);
    world.write("home/.claude/CLAUDE.md", "of the user\n");
    world.json("home/.claude/settings.json", json!({"enabledPlugins": {"kit@m": true, "ghost@m": true}}));
    let all = world.audit().inventory;
    let kit = all.plugins.iter().find(|one| one.id == "kit@m").unwrap();
    assert!(kit.on && kit.version.as_deref() == Some("1.0.0"));
    let brings = BTreeMap::from([("skills", 1), ("commands", 1), ("agents", 1), ("hooks", 1), ("MCP servers", 2)]);
    assert_eq!(kit.brings, brings.into_iter().map(|(name, many)| (name.to_owned(), many)).collect());
    assert!(kit.notes.iter().any(|note| note.contains("leads out")), "{:?}", kit.notes);
    assert!(!all.plugins.iter().find(|one| one.id == "ghost@m").unwrap().on);
    assert!(
        all.skills.iter().any(|one| one.name == "kit:lift") && all.skills.iter().any(|one| one.name == "kit:extra")
    );
    assert!(all.agents.iter().any(|one| one.name == "kit:worker" && !one.notes.is_empty()));
    // Its script was read, and it decides.
    assert_eq!(all.hooks[0].behind, Behind::Never);
    assert_eq!(all.servers.len(), 2);

    world.json("home/work/app/.claude/settings.json", json!({"enabledPlugins": {"kit@m": false}}));
    let all = world.audit().inventory;
    assert!(all.hooks.is_empty() && all.servers.is_empty() && all.skills.is_empty());
    assert_eq!(all.plugins.iter().find(|one| one.id == "kit@m").unwrap().from, Some(Origin::Project));
}

#[test]
fn what_skills_and_plugins_need_is_looked_for() {
    let world = World::new();
    with_plugin(&world);
    let root = "home/.claude/plugins/cache/m/kit/1.0.0";
    let other = "home/.claude/plugins/cache/m/quiet/1.0.0";
    world
        .program("bin/jq", "")
        .write("bin/plain", "nobody may start it")
        .program(&format!("{root}/bin/kit-cli"), "")
        .json(
            &format!("{root}/.claude-plugin/plugin.json"),
            json!({
                "name": "kit",
                "dependencies": ["quiet", "gone@else", {"name": "quiet", "marketplace": "m", "version": "^1.2"}, 3],
                "lspServers": {"rust": {"command": "rust-analyzer"}},
            }),
        )
        .write(
            &format!("{root}/skills/lift/SKILL.md"),
            "---\nallowed-tools: Read, Bash(kit-cli *) Bash(jq:*) Bash(plain *) mcp__shared__go mcp__plugin_kit_shared__go\n---\nRun `secret-prose`.\n",
        )
        .json(&format!("{other}/.claude-plugin/plugin.json"), json!({"name": "quiet"}))
        .json(
            "home/.claude/plugins/installed_plugins.json",
            json!({"plugins": {
                "kit@m": [{"installPath": world.path(root)}], "quiet@m": [{"installPath": world.path(other)}],
            }}),
        )
        .json("home/.claude/settings.json", json!({"enabledPlugins": {"kit@m": true, "quiet@m": false}}))
        .json("home/work/app/.mcp.json", json!({"mcpServers": {"my.box": {"command": "x"}}}))
        .write(
            "home/.claude/skills/own/SKILL.md",
            "---\nallowed-tools:\n  - mcp__my_box__open\n  - mcp__claude_ai_Mail__send\n  - mcp__none\n  - Bash(kit-cli)\nhooks:\n  Stop:\n    - hooks:\n        - {type: command, command: '\"$CLAUDE_SKILL_DIR\"/end.sh; kit-cli; $TOOLS/x'}\n        - {type: mcp_tool, server: my.box, tool: t}\n---\nx\n",
        )
        .program("home/.claude/skills/own/end.sh", "");
    let all = world.audit().inventory;
    let needs = |needs: &[cc_audit::needs::Need]| -> Vec<(String, String, Option<bool>)> {
        needs.iter().map(|one| (one.name.clone(), one.named_in.clone(), one.there.value().copied())).collect()
    };
    let is = |name: &str, named_in: &str, there| (name.to_owned(), named_in.to_owned(), there);
    let skill = |name: &str| all.skills.iter().find(|one| one.name == name).unwrap();
    let tools = "allowed-tools";
    assert_eq!(
        needs(&skill("kit:lift").needs),
        [
            is("kit-cli", tools, Some(true)),
            is("jq", tools, Some(true)),
            is("plain", tools, Some(false)),
            // Its tools have another name, and it says which one.
            is("shared", tools, None),
            is("plugin_kit_shared", tools, Some(true)),
        ]
    );
    assert!(matches!(&skill("kit:lift").needs[3].there, Observed::Unknown(why) if why.contains("plugin_kit_shared")));
    let stop = "a hook of Stop";
    assert_eq!(
        needs(&skill("own").needs),
        [
            // Nobody has accepted that server yet.
            is("my_box", tools, Some(false)),
            is("claude_ai_Mail", tools, None),
            is("none", tools, Some(false)),
            is("kit-cli", tools, Some(true)),
            is("$CLAUDE_SKILL_DIR/end.sh", stop, Some(true)),
            // Only the commands of Claude find what a plugin has in `bin`.
            is("kit-cli", stop, Some(false)),
            is("$TOOLS/x", stop, None),
            is("my.box", stop, Some(false)),
        ]
    );
    let kit = all.plugins.iter().find(|one| one.id == "kit@m").unwrap();
    assert_eq!(
        needs(&kit.needs),
        [
            // It is there, and nobody may execute it.
            is("${CLAUDE_PLUGIN_ROOT}/scripts/done.sh", stop, Some(false)),
            is("kit-server", "its MCP server shared", Some(false)),
            is("rust-analyzer", "its LSP server rust", Some(false)),
            is("quiet", "dependencies", Some(false)),
            is("gone@else", "dependencies", Some(false)),
            is("quiet@m", "dependencies", Some(false)),
        ]
    );
    let output = world.run(&["claude"], &[]);
    let said = text(&output.stdout);
    assert!(said.contains("What skills and plugins need") && said.contains("rust-analyzer"), "{said}");
    assert!(!said.contains("secret-prose"));

    world.json("home/.claude/settings.json", json!({"enabledPlugins": {"kit@m": true, "quiet@m": true}}));
    let all = world.audit().inventory;
    let kit = all.plugins.iter().find(|one| one.id == "kit@m").unwrap();
    assert_eq!(kit.needs[3].there, Observed::Known(true));
    assert!(kit.needs[5].there == Observed::Known(true) && kit.needs[5].note.as_ref().unwrap().contains("^1.2"));

    // Without a PATH nobody knows, and that is no "no".
    let mut places = world.places();
    places.environment.clear();
    let all = audit(&places, None).unwrap().inventory;
    let lift = all.skills.iter().find(|one| one.name == "kit:lift").unwrap();
    assert!(!lift.needs[1].there.is_known(), "{:?}", lift.needs[1]);
}

/// The events of a session with these tools, and the experiment that it was of.
fn record(world: &World, run: &str, version: &str, tools: &[&str], experiment: Option<Value>) {
    let at = json!({"v": 1, "mono_ns": 5, "utc": "2026-12-24T10:00:00Z", "source": "cli"});
    let line = |more: Value| {
        let mut line = at.clone();
        line.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        format!("{line}\n")
    };
    let begins = line(json!({"kind": "run_started", "arm": "some"}));
    let session = line(json!({"kind": "session_started", "claude_version": version, "tool_names": tools}));
    world.write(&format!("lab/data/runs/{run}/events.jsonl"), &format!("{begins}not JSON\n{session}"));
    if let Some(experiment) = experiment {
        world.json(&format!("lab/data/runs/{run}/experiment.json"), experiment);
    }
}

#[test]
fn the_tools_of_claude_code_come_from_the_last_record() {
    let world = World::new();
    let ask = || -> Value {
        let output = world.run(&["claude", "--json"], &[]);
        assert!(output.status.success(), "{}", text(&output.stderr));
        serde_json::from_slice(&output.stdout).unwrap()
    };
    assert!(ask()["native_tools"]["unknown"].as_str().unwrap().contains("cc-profiler run"));

    record(&world, "r-20261201T000000-aaaaaaaa", "2.1.350", &["Bash", "Read", "mcp__box__open", "Old"], None);
    let export = |name: &str| {
        let folder = world.path(name).display().to_string();
        let output = world.run(&["export", &folder], &[]);
        assert!(output.status.success(), "{}", text(&output.stderr));
        folder
    };
    let before = export("lab/before");
    record(&world, "r-20261202T000000-aaaaaaaa", "2.1.358", &["Read", "New", "Bash"], None);
    // These say less than there is: one was given only some, one says nothing that we understand, and one has no names.
    let only_some = lab_core::read_toml::<Value>(&experiment(&world, "tools = [\"Read\"]")).unwrap();
    record(&world, "r-20261203T000000-aaaaaaaa", "2.1.358", &["Read"], Some(only_some));
    record(&world, "r-20261204T000000-aaaaaaaa", "2.1.358", &["Read"], Some(json!({"future": true})));
    record(&world, "r-20261205T000000-aaaaaaaa", "2.1.358", &[], None);
    let tools = &ask()["native_tools"]["known"];
    assert_eq!(tools["names"], json!(["Bash", "New", "Read"]));
    assert_eq!((&tools["claude_version"], &tools["run"]), (&json!("2.1.358"), &json!("r-20261202T000000-aaaaaaaa")));
    assert!(tools["when"].as_str().unwrap().starts_with("2026-12-24T10:00:00"));
    let all = lab_core::read_toml::<Value>(&experiment(&world, "effort = \"high\"")).unwrap();
    record(&world, "r-20261206T000000-aaaaaaaa", "2.1.358", &["Read", "New", "Bash"], Some(all));
    assert_eq!(ask()["native_tools"]["known"]["run"], "r-20261206T000000-aaaaaaaa");

    let after = export("lab/after");
    let output = world.run(&["diff", &before, &after, "--json"], &[]);
    assert_eq!(output.status.code(), Some(1), "{}", text(&output.stderr));
    let found: cc_audit::diff::Diff = serde_json::from_slice(&output.stdout).unwrap();
    let tools: Vec<_> = found.changes.iter().filter(|one| one.what.starts_with("tool of Claude Code")).collect();
    assert_eq!(tools.len(), 2);
    assert_eq!((tools[0].what.as_str(), tools[0].after.as_deref()), ("tool of Claude Code: New", Some("in 2.1.358")));
    assert_eq!((tools[1].what.as_str(), tools[1].before.as_deref()), ("tool of Claude Code: Old", Some("in 2.1.350")));
    assert!(tools[0].before.is_none() && tools[1].after.is_none() && found.repeat_baselines);

    // An inventory from before there were tools in it is still read, and no tool came or went.
    let mut old = serde_json::to_value(cc_audit::export::read(Path::new(&before)).unwrap()).unwrap();
    old.as_object_mut().unwrap().remove("native_tools");
    let old: Inventory = serde_json::from_value(old).unwrap();
    let found = diff(&old, &cc_audit::export::read(Path::new(&after)).unwrap());
    assert!(!found.changes.iter().any(|one| one.what.starts_with("tool of")));
    assert!(found.notes.iter().any(|note| note.contains("no tools of Claude Code")), "{:?}", found.notes);
}

/// An experiment whose arm `some` says this of Claude Code.
fn experiment(world: &World, claude: &str) -> PathBuf {
    let text = format!(
        r#"
        id = "EXP-9001"
        title = "x"
        line = "runtime"
        hypothesis = "x"
        impact = "low"
        owner = "x"
        rollback = "x"
        workload = {{ kind = "claude", tasks = ["EP-01"] }}
        metrics = {{ primary = "tvc_ms" }}

        [[arm]]
        name = "all"
        role = "baseline"

        [[arm]]
        name = "some"
        claude = {{ {claude} }}
        "#
    );
    world.write("lab/one.toml", &text).path("lab/one.toml")
}

#[test]
fn hooks_say_whether_claude_waits_and_who_turned_them_off() {
    let world = World::new();
    let log = json!({"type": "command", "command": "cat >> /tmp/log"});
    world
        .json(
            "home/.claude/settings.json",
            json!({"hooks": {
                "PreToolUse": [{"matcher": "Bash", "hooks": [
                    {"type": "command", "command": "\"$CLAUDE_PROJECT_DIR\"/.claude/hooks/rm.sh", "timeout": 5},
                    log,
                ]}],
                "Stop": [{"hooks": [{"type": "command", "command": "say done", "async": true}]}],
            }}),
        )
        .json(
            "home/work/app/.claude/settings.json",
            json!({"hooks": {
                "PreToolUse": [{"matcher": "Bash", "hooks": [log]}],
            }}),
        )
        .write("home/work/app/.claude/hooks/rm.sh", "read input\nexit 2\n")
        .json("managed/managed-settings.json", json!({"hooks": {"Tomorrow": [{"hooks": [log]}]}}));
    let all = world.audit().inventory.hooks;
    let find = |from: Origin, part: &str| all.iter().find(|one| one.from == from && one.runs.contains(part)).unwrap();
    let guard = find(Origin::User, "rm.sh");
    assert_eq!((guard.behind, guard.limit_s, guard.limit_written, guard.waits), (Behind::Never, 5.0, true, true));
    assert_eq!((find(Origin::Project, "cat").behind, find(Origin::Project, "cat").limit_s), (Behind::Could, 600.0));
    // The same one in two files runs once, and the highest one is the one that stays.
    assert!(find(Origin::Project, "cat").off.is_none());
    assert!(find(Origin::User, "cat").off.as_ref().unwrap().contains("project"));
    assert_eq!((find(Origin::User, "say").behind, find(Origin::User, "say").waits), (Behind::Already, false));
    assert!(find(Origin::Managed, "cat").file.ends_with("managed-settings.json"));
    assert!(find(Origin::Managed, "cat").notes[0].contains("does not name"));

    world.json("home/work/app/.claude/settings.local.json", json!({"disableAllHooks": true}));
    let all = world.audit().inventory.hooks;
    assert!(all.iter().all(|one| one.off.is_some() == (one.from != Origin::Managed)));
}

#[test]
fn events_say_what_hooks_cost() {
    let world = World::new();
    let line = |at: u64, took: f64| {
        json!({"v": 1, "mono_ns": at * 1_000_000, "utc": "2026-12-24T00:00:00Z", "source": "otel", "session_id": "s",
               "kind": "hook_finished", "hook_event": "PreToolUse", "duration_ms": took})
        .to_string()
    };
    let events = format!("{}\nbroken\n{}\n", line(100, 40.0), line(300, 60.0));
    world.write("lab/events.jsonl", &events);
    let file = world.path("lab/events.jsonl");
    let output = world.run(&["hooks", "--json", "--events", file.to_str().unwrap()], &[]);
    let cost: Value = serde_json::from_str(text(&output.stdout).lines().last().unwrap()).unwrap();
    assert_eq!(cost["broken_lines"], 1);
    assert_eq!(cost["waited_ms"]["estimated"]["value"], 100.0);
    assert_eq!(cost["hooks"][0]["ms_p50"], json!({"known": 50.0}));
    assert_eq!(world.run(&["hooks", "--events", "/nowhere"], &[]).status.code(), Some(2));
}

#[test]
fn servers_say_where_they_come_from_and_which_one_wins() {
    let world = World::new();
    let project = world.path("home/work/app").display().to_string();
    world
        .json("home/.claude.json", json!({
            "mcpServers": {
                "docs": {"type": "http", "url": "https://mcp.example.com/mcp", "headersHelper": "x"},
                "both": {"command": "npx", "args": ["-y", "@acme/both"]},
                "rejected": {"url": "https://a.example"},
            },
            "projects": {project: {"mcpServers": {"both": {"command": "npx", "args": ["-y", "@acme/both@2.0.0"]}}}},
        }))
        .json("home/work/app/.mcp.json", json!({"mcpServers": {
            "yes": {"command": "yes", "env": {"TOKEN": "${NOBODY_SAYS}"}}, "no": {"command": "no"}, "new": {"command": "new"},
        }}))
        .json("home/.claude/settings.json", json!({
            "enabledMcpjsonServers": ["yes"], "disabledMcpjsonServers": ["no"], "deniedMcpServers": [{"serverName": "docs"}],
        }));
    let all = world.audit().inventory.servers;
    let find = |name: &str, from: Origin| all.iter().find(|one| one.name == name && one.from == from).unwrap();
    assert_eq!(find("both", Origin::Local).state, ServerState::On);
    assert_eq!(find("both", Origin::Local).version.as_deref(), Some("2.0.0"));
    assert!(matches!(&find("both", Origin::User).state, ServerState::Off(why) if why.contains("local")));
    assert!(matches!(&find("docs", Origin::User).state, ServerState::Off(why) if why.contains("denied")));
    assert_eq!(find("docs", Origin::User).owner.as_deref(), Some("mcp.example.com"));
    assert!(matches!(&find("rejected", Origin::User).state, ServerState::Off(why) if why.contains("type")));
    assert_eq!(find("yes", Origin::Project).state, ServerState::On);
    assert!(find("yes", Origin::Project).notes.iter().any(|note| note.contains("NOBODY_SAYS")));
    assert!(matches!(find("no", Origin::Project).state, ServerState::Off(_)));
    assert!(matches!(find("new", Origin::Project).state, ServerState::Waiting(_)));
    let table = text(&world.run(&["mcp", "--markdown"], &[]).stdout);
    assert!(table.contains("| name | from | state |") && table.contains("| decision |"), "{table}");
}

#[test]
fn the_context_is_counted_from_the_largest() {
    let world = World::new();
    world
        .write("home/work/app/CLAUDE.md", &"word ".repeat(1000))
        .write("home/.claude/CLAUDE.md", "small\n")
        .write("home/.claude/skills/a/SKILL.md", "---\ndescription: 1234567890\n---\nbody\n")
        .write("home/work/app/.claude/rules/r.md", "---\npaths: x\n---\nlater\n");
    let context = Context::of(&world.audit().inventory);
    assert_eq!(context.surfaces[0].surface, "instructions");
    assert_eq!(context.start_bytes, 5001 + 6 + 11);
    assert_eq!(context.start_tokens, 5018_u64.div_ceil(4));
    assert_eq!(context.items[0].what, "./CLAUDE.md");
    assert!(context.items.iter().any(|item| item.bytes.value().is_none() && item.surface == "Claude Code itself"));
    assert!(context.method.contains("4 bytes"));
}

#[test]
fn instructions_are_compared_with_each_other_and_with_what_is_there() {
    let world = World::new();
    let lines = [
        "# Rules",
        "- Run the whole test suite before each commit to main.",
        "- Use npm for packages.",
        "- Always write the changelog entry in the release notes file.",
        "- Keep every line under 100 characters in source files.",
        "- Read `src/gone.rs` and `src/here.rs` first.",
        "- The tool mcp__ghost__find is the way to look.",
        "- Run `npm run missing` and `npm run there`.",
        "- See [the guide](docs/none.md).",
        "- Never run `git push --force` here.",
        "- Always run prettier on the files that change.",
    ];
    let rule = "---\npaths: db/**\n---\n- Never delete customer data in production.\n";
    world
        .write("home/work/app/CLAUDE.md", &(lines.join("\n") + "\n"))
        .write(
            "home/.claude/CLAUDE.md",
            "- run the whole test suite before each commit to main\n- Use pnpm for packages.\n- Never write the changelog \
             entry in the release notes file.\n- Keep every line under 120 characters in source files.\n- See `src/any.rs`.\n",
        )
        .write("home/work/app/.claude/rules/db.md", rule)
        .write("home/work/app/src/here.rs", "")
        .json("home/work/app/package.json", json!({"scripts": {"there": "x"}}))
        .json("home/work/app/.claude/settings.json", json!({
            "permissions": {"deny": ["Bash(git push --force *)"]},
            "hooks": {"PostToolUse": [{"matcher": "Edit", "hooks": [{"type": "command", "command": "prettier --write ."}]}]},
        }));
    let audit = world.audit();
    let found = findings(&audit, &world.places());
    let has = |kind: Kind, line: usize, part: &str| {
        let place = |one: &cc_audit::instructions::Finding| {
            one.places.iter().any(|place| place.line == line && !place.file.contains(".claude/CLAUDE.md"))
        };
        let there = found.iter().any(|one| one.kind == kind && one.what.contains(part) && place(one));
        assert!(there, "{kind:?} {line} {part}: {found:#?}");
    };
    has(Kind::Duplicate, 2, "2 times");
    has(Kind::Contradiction, 3, "npm");
    has(Kind::Contradiction, 4, "forbids");
    has(Kind::Contradiction, 5, "number");
    has(Kind::Missing, 6, "src/gone.rs");
    has(Kind::Missing, 7, "ghost");
    has(Kind::Missing, 8, "missing");
    has(Kind::Missing, 9, "docs/none.md");
    has(Kind::AlreadyDone, 10, "git push");
    has(Kind::AlreadyDone, 11, "prettier");
    has(Kind::SometimesThere, 4, "protects");
    assert!(found.iter().all(|one| !one.what.contains("here.rs") && !one.what.contains("any.rs")));
    assert_eq!(found.iter().filter(|one| one.kind == Kind::Missing).count(), 4, "{found:#?}");
    assert!(found.iter().filter(|one| one.kind == Kind::Contradiction).all(|one| one.sure != Sure::High));
    // It proposes, and does not touch.
    assert_eq!(std::fs::read_to_string(world.path("home/work/app/.claude/rules/db.md")).unwrap(), rule);
}

#[test]
fn good_instructions_have_nothing_to_look_at() {
    let world = World::new();
    world
        .write(
            "home/work/app/CLAUDE.md",
            "# App\n\nUse `cargo test` for tests. Write to `src/main.rs`.\n\n- Never commit without a green build.\n- Always \
             run the build before you commit.\n- Ask `Explore` about `origin/main` and `and/or`.\n- Mail ada@example.com \
             or @ada.\n\n```sh\ncargo test\n```\n",
        )
        .write("home/work/app/src/main.rs", "");
    let found = findings(&world.audit(), &world.places());
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn an_inventory_can_be_verified_and_compared() {
    let world = World::new();
    world
        .json("home/.claude/settings.json", json!({"theme": "dark", "env": {"KEY": "one"}}))
        .write("home/work/app/CLAUDE.md", "first\n");
    let folder = |name: &str| world.path(&format!("lab/private/{name}")).display().to_string();
    let (one, two) = (folder("one"), folder("two"));
    let export = world.run(&["export", &one], &[]);
    assert!(export.status.success(), "{}", text(&export.stderr));
    let mode = std::fs::metadata(Path::new(&one).join("inventory.json")).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
    let kept = cc_audit::export::read(Path::new(&one)).unwrap();
    assert!(cc_audit::machine::environment(&kept.machine.unwrap()).unwrap().arch.is_some());
    assert_eq!(world.run(&["export", &one], &[]).status.code(), Some(2), "it is not replaced");
    assert_eq!(world.run(&["verify", &one], &[]).status.code(), Some(0));
    assert_eq!(world.run(&["diff", &one, &one], &[]).status.code(), Some(0));

    // Only how it looks: the baselines hold.
    world.json("home/.claude/settings.json", json!({"theme": "light", "env": {"KEY": "one"}}));
    let verify = world.run(&["verify", &one], &[]);
    assert_eq!(verify.status.code(), Some(1));
    assert!(text(&verify.stdout).contains("~/.claude/settings.json"));
    assert!(world.run(&["export", &two], &[]).status.success());
    let output = world.run(&["diff", &one, &two, "--json"], &[]);
    assert_eq!(output.status.code(), Some(1));
    let answer: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        (&answer["repeat_baselines"], &answer["changes"][0]["what"]),
        (&json!(false), &json!("settings: theme"))
    );

    // A value that is never shown changed: it is not said which, but it is said.
    world.json("home/.claude/settings.json", json!({"theme": "light", "env": {"KEY": "two"}}));
    let three = folder("three");
    assert!(world.run(&["export", &three], &[]).status.success());
    let answer: Value = serde_json::from_slice(&world.run(&["diff", &two, &three, "--json"], &[]).stdout).unwrap();
    assert_eq!(answer["repeat_baselines"], true);
    assert_eq!(answer["changes"][0]["what"], "file: ~/.claude/settings.json");

    // The same number of bytes, and other words.
    world.write("home/work/app/CLAUDE.md", "other\n");
    let four = folder("four");
    assert!(world.run(&["export", &four], &[]).status.success());
    let answer: Value = serde_json::from_slice(&world.run(&["diff", &three, &four, "--json"], &[]).stdout).unwrap();
    assert_eq!(answer["changes"][0]["what"], "instructions: ./CLAUDE.md");

    // Somebody edits what was exported.
    let markdown = Path::new(&one).join("inventory.md");
    std::fs::write(&markdown, "nothing").unwrap();
    let verify = world.run(&["verify", &one], &[]);
    assert_eq!(verify.status.code(), Some(2));
    assert!(text(&verify.stderr).contains("inventory.md"));
    // By default it goes to the private folder of the lab.
    assert!(world.run(&["export"], &[]).status.success());
    assert_eq!(std::fs::read_dir(world.path("lab/private/inventories")).unwrap().count(), 1);
}

#[test]
fn a_diff_without_a_key_says_what_it_cannot_see() {
    let world = World::new();
    let one = world.audit().inventory;
    world.json("home/.claude/settings.json", json!({"tomorrow": true}));
    let two = world.audit().inventory;
    let diff = diff(&one, &two);
    assert!(diff.repeat_baselines, "nobody knows whether an unknown key matters");
    assert!(diff.notes[0].contains("fingerprints"));
}

#[test]
fn the_backlog_can_be_read_as_experiments() {
    let world = World::new();
    let long: String =
        (0..900).map(|at| format!("- Instruction number {at} about thing{at} and part{at}.\n")).collect();
    let servers: serde_json::Map<_, _> = (0..4).map(|at| (format!("s{at}"), json!({"command": "x"}))).collect();
    world
        .write("home/work/app/CLAUDE.md", &format!("{long}Use tabs.\nUse spaces.\n"))
        .json("home/.claude.json", json!({"mcpServers": servers}))
        .json(
            "home/.claude/settings.json",
            json!({
                "model": "claude-opus-5-5", "effortLevel": "high", "fastMode": true,
                "hooks": {"PostToolUse": [{"hooks": [{"type": "command", "command": "cat >> log"}]}]},
            }),
        )
        .write("lab/experiments/EXP-0041.toml", "id = \"EXP-0041\"");
    for at in 0..30 {
        let skill = format!("---\ndescription: {}\n---\nx\n", "a long description ".repeat(20));
        world.write(&format!("home/.claude/skills/k{at}/SKILL.md"), &skill);
    }
    let folder = world.path("lab/drafts");
    let output = world.run(&["backlog", "--write", folder.to_str().unwrap()], &[]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert!(text(&output.stderr).contains("FAST MODE IS ON"));
    let mut files: Vec<_> = std::fs::read_dir(&folder).unwrap().map(|one| one.unwrap().path()).collect();
    files.sort();
    assert_eq!(files.len(), 6, "{files:?}");
    let mut last = None;
    for (at, file) in files.iter().enumerate() {
        assert!(file.ends_with(format!("EXP-{:04}.toml", 42 + at)), "{file:?}");
        let experiment: lab_core::experiment::Experiment = lab_core::read_toml(file).unwrap();
        assert_eq!(experiment.problems(), Vec::<String>::new());
        let lab_core::experiment::Workload::Claude { claude, .. } = &experiment.workload else {
            panic!("{experiment:?}")
        };
        assert_eq!((claude.model.as_deref(), claude.effort.as_deref()), (Some("claude-opus-5-5"), Some("high")));
        // Without this nothing would be allowed, and every run would fail.
        assert_eq!(claude.permission_mode.as_deref(), Some("bypassPermissions"));
        // Fast mode is off in every arm, whatever the settings of here say.
        for arm in &experiment.arms {
            assert_eq!(claude.with(&arm.claude).settings.unwrap()["fastMode"], false);
        }
        assert!(last.is_none_or(|last| last >= experiment.impact), "the ones that matter most go first");
        last = Some(experiment.impact);
    }
    assert_eq!(
        world.run(&["backlog", "--first", "42", "--write", folder.to_str().unwrap()], &[]).status.code(),
        Some(2)
    );
}

#[test]
fn the_machine_is_the_one_of_cc_host() {
    let world = World::new();
    let output = world.run(&["machine", "--json"], &[]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let machine: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(machine["environment"]["memory_bytes"].as_u64().unwrap() > 1 << 20, "{machine}");
    let said = text(&world.run(&["machine"], &[]).stdout);
    assert!(said.starts_with("Before measuring here"));
    let memory = said.lines().find(|line| line.contains("memory available bytes")).unwrap();
    assert!(memory.ends_with("iB"), "{memory}");

    let mut one = world.audit().inventory;
    one.machine = Some(machine.clone());
    let mut other = one.clone();
    assert!(diff(&one, &other).changes.is_empty());
    let mut changed = machine;
    changed["environment"]["os"] = json!("another one");
    changed["environment"]["load_1m"] = json!(99.0);
    other.machine = Some(changed);
    let diff = diff(&one, &other);
    assert!(diff.repeat_baselines);
    assert_eq!(diff.changes.iter().map(|one| one.what.as_str()).collect::<Vec<_>>(), ["machine: os"]);
}

#[test]
fn wrong_arguments_and_missing_files_end_with_two() {
    let world = World::new();
    for arguments in [
        &["nothing"][..],
        &["diff", "a"],
        &["diff", "a", "b"],
        &["verify", "a"],
        &["claude", "--settings", "gone.json"],
    ] {
        assert_eq!(world.run(arguments, &[]).status.code(), Some(2), "{arguments:?}");
    }
    world.write("lab/new.json", "{\"v\": 99}");
    let output = world.run(&["diff", "new.json", "new.json"], &[]);
    assert!(text(&output.stderr).contains("newer"), "{}", text(&output.stderr));
}
