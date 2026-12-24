#!/usr/bin/env bash
# Puts into pieces/private what some of these experiments need: the reference servers of MCP and the Agent SDK, pinned, with
# nothing of theirs run while they are installed, and a repository to copy. It needs Node 24, npm and Git, and installs
# nothing outside of that folder.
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
const write = (name, servers) => writeFileSync(join(folder, name), JSON.stringify({ mcpServers: servers }, null, 2) + "\n");
const everything = start("everything");
const settings = join(folder, "mcp.toml");
write("servers.json", { everything, "everything-old": start("everything-old") });
write("mcp-none.json", {});
write("mcp-own.json", { everything });
write("mcp-shared.json", {
  everything: { command: "cc-mcp", args: ["--lab", join(folder, ".."), "shim", "everything", "--settings", settings] },
});
writeFileSync(settings, `[servers.everything]\ncommand = "node"\nargs = ${JSON.stringify(everything.args)}\nfolder = ${JSON.stringify(folder)}\n`);
JS
