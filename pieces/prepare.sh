#!/usr/bin/env bash
# Puts into pieces/private what some of these experiments need: the reference servers of MCP and the Agent SDK, pinned, with
# nothing of theirs run while they are installed, and a repository to copy. It needs Node 24, npm and Git, and installs
# nothing outside of that folder. Python 3 is only for EXP-P18.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
private="$here/private"
mkdir -p "$private/servers" "$private/volume"

cp "$here/../.github/real-tools/package.json" "$here/../.github/real-tools/package-lock.json" "$private/servers"
(cd "$private/servers" && npm ci --ignore-scripts --no-audit --no-fund)
mkdir -p "$private/sdk"
(cd "$private/sdk" && npm install --prefix . --ignore-scripts --no-audit --no-fund @anthropic-ai/claude-agent-sdk@0.3.358)

# A repository of Rust with some thousands of files, always the same ones.
if [ ! -d "$private/volume/repository" ]; then
  git -c advice.detachedHead=false clone --quiet --depth 1 --branch 0.99.0 https://github.com/rust-lang/cargo "$private/volume/repository"
fi
[ "$(git -C "$private/volume/repository" rev-parse HEAD)" = 797e8a9bca276c1c9f9f738d2a20f484fa4eea9d ] ||
  { echo "the repository in $private/volume is not the one of the others" >&2; exit 1; }

# Where everything is, with whole paths: sessions of Claude Code run in folders of their own.
node - "$private" <<'JS'
const { readFileSync, writeFileSync } = require("node:fs");
const { join } = require("node:path");
const folder = process.argv[2];
const start = (name) => {
  const where = join(folder, "servers/node_modules", name);
  const { bin } = JSON.parse(readFileSync(join(where, "package.json"), "utf8"));
  return { command: "node", args: [join(where, typeof bin === "string" ? bin : Object.values(bin)[0]), "stdio"] };
};
// Servers of ours, that do the same for everybody: one that works 2 ms for each call, one after another, and the archive
// of EP-06, as it is there and written again in Rust.
const archive = join(folder, "../../fixtures/EP-06");
const ours = {
  busy: { command: "cc-mcp", args: ["test-server", "--era", "legacy", "--busy", "2"] },
  archive: { command: "python3", args: ["-I", join(archive, "start/archive/server.py")] },
  "archive-rust": { command: "cc-mcp", args: ["archive-server", "--records", join(archive, "source/records.jsonl")] },
};
const http = { command: "cc-mcp", args: [...ours.busy.args, "--http", "0", "--until-input-ends"] };
const write = (name, servers) => writeFileSync(join(folder, name), JSON.stringify({ mcpServers: servers }, null, 2) + "\n");
const everything = start("everything");
const settings = join(folder, "mcp.toml");
const shared = (name) => ({ command: "cc-mcp", args: ["--lab", join(folder, ".."), "shim", name, "--settings", settings] });
write("servers.json", {
  everything,
  "everything-old": start("everything-old"),
  ...ours,
  "busy-http": http,
  "busy-shared": shared("busy"),
  "busy-pool": shared("busy-pool"),
  "archive-shared": shared("archive"),
});
write("mcp-none.json", {});
write("mcp-own.json", { everything });
write("mcp-shared.json", { everything: shared("everything") });
const share = (name, { command, args }, more = "") =>
  `[servers.${name}]\ncommand = "${command}"\nargs = ${JSON.stringify(args)}\nfolder = ${JSON.stringify(folder)}\n${more}`;
writeFileSync(settings, [
  share("everything", everything),
  share("busy", ours.busy),
  share("busy-pool", ours.busy, "processes = 4\n"),
  share("archive", ours.archive),
].join("\n"));
JS
