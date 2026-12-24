// Asks Claude Code through the official Agent SDK, and prints each message as `claude -p --output-format stream-json`
// would: they are the same objects. The prompt comes on standard input. The only argument is JSON with `folder` (where
// somebody installed the SDK), `version` (exactly which one) and `options` (as `query` takes them).
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";

const { folder, version, options } = JSON.parse(process.argv[2]);
const home = join(folder, "node_modules", "@anthropic-ai", "claude-agent-sdk");
const about = JSON.parse(readFileSync(join(home, "package.json"), "utf8"));
if (about.version !== version) {
  console.error(`the Agent SDK is ${about.version} and not ${version}`);
  process.exit(2);
}
const { query } = await import(pathToFileURL(join(home, about.main ?? "sdk.mjs")).href);

let prompt = "";
process.stdin.setEncoding("utf8");
for await (const piece of process.stdin) prompt += piece;

const write = (line) => new Promise((done, failed) => process.stdout.write(line + "\n", (problem) => (problem ? failed(problem) : done())));
let good = false;
for await (const message of query({ prompt, options: { ...options, stderr: (text) => process.stderr.write(text) } })) {
  await write(JSON.stringify(message));
  if (message.type === "result") good = !message.is_error;
}
process.exitCode = good ? 0 : 1;
