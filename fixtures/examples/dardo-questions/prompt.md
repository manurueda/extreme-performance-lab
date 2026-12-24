I have to change a few things in Dardo, the program in this repository, and before that I need to know how it works today. Please answer the questions below in a file `answers.json` in the root of the repository. The answers have to be about the code as it is here, whatever the documents say. Do not change the code.

**1. A start.** `dardo_kernel::Config::load` is called on Linux with the home folder `/home/ana`, with the working directory `/home/ana/project`, without a file of its own (`file` is `None`), without command line flags, and with the planner `ollama:gemma4:e4b` chosen in the app. This is all there is:

`/home/ana/.config/dardo/config.toml`

```toml
provider = "ollama:qwen3-vl"
local-stt = "parakeet:v3"
max_turns = 12
risk_timeout_s = 4
allowed_deciders = ["openai", "gemini-decision:gemini-flash", "openrouter:acme/judge"]

[keys]
openai = "WORK_OPENAI_KEY"

[base_urls]
ollama = "http://192.168.1.20:11434/v1"
vllm = "http://192.168.1.21:8000/v1"
```

`/home/ana/project/dardo.toml`

```toml
max-turns = 5
max_tokens = 800
risk_threshold = 0.9
live-silence-ms = 450
confirmations = false
stt = "openai:whisper-1"
```

The environment, where a value can be empty:

```
HOME=/home/ana
DARDO_MAX_TOKENS=900
DARDO_RISK_TIMEOUT_S=
DARDO_OLLAMA_BASE_URL=http://localhost:11434/v1
OPENAI_API_KEY=key-1
CLAUDE_API_KEY=key-2
GEMINI_API_KEY=
GOOGLE_API_KEY=key-3
```

- `settings`: what each of the settings in the example below is in the end.
- `keys`: the name of the variable that gives the key of each of the three vendors.

**2. Who may judge.** With that same start, a client asks for a decider by its name. Which of these does `dardo_kernel::egress::check` let it have? `heuristic`, `nemotron`, `OpenAI:gpt-6-mini`, `structured:openai:gpt-6-mini`, `gemini-decision:gemini-flash`, `gemini-decision:gemini-pro`, `openrouter:acme/judge`, `openrouter:acme/judge-2`, `structured:ollama:qwen3-vl`, `structured:ollama:gpt-oss:120b-cloud`, `structured:vllm:judge`, `structured:lmstudio:judge`, `structured:fake:demo`, `structured`, `whisper-local`.

**3. Without a variable.** The same start, but `DARDO_OLLAMA_BASE_URL` is not set. Which of the settings of question 1 are then something else, and what? And which deciders of question 2 may a client have then?

**4. Who calls it.** I want to change what `stops_nothing` in `brain/gate/src/reply.rs` says. Which functions outside of the crate `dardo-gate` get an answer that depends on it, because they call it themselves, give it to somebody who calls it, or call another function of that crate that calls it? Only those that do this in their own body, and not whoever calls them in turn. Without tests.

**5. Where a value goes.** I want to change `app_response_timeout_s`. Once the settings are loaded, which functions read its value, from the setting or from whatever field or parameter it was handed on in, also when they compute with it or only hand it on? Leave out `seconds`, which only turns a number into a `Duration`, whoever passes on a whole struct that has it somewhere inside without reading it, and what is not in this repository. Without tests.

**6. In which order.** The app is of this program (not from outside), it has no `capabilities`, the decider is `local`, and `confirmations` are on. The user writes "pay the invoice", and the first thing in the reply of the model is the line `click 10 10`. The app runs whatever it is told without an error, and nothing on the screen changes. Which messages about that line, those with its `cmd_id`, does the app get from the brain, in order? Only up to the first `clock.report` if there is one.

- `yes`: in the mode `background`, and the user clicks on yes.
- `no`: in the mode `background`, and the user clicks on no.
- `dry_run`: in the mode `dry-run`.

The file has this form and nothing else. The values are only examples. A function is the path of its file from the root, a `:` and its name, without its type. The order of a list only matters in `order`.

```json
{
  "settings": {
    "provider": "vendor:model",
    "stt": "vendor:model",
    "live_provider": "vendor:model",
    "max_turns": 1,
    "max_tokens": 1,
    "live_silence_ms": 1,
    "risk_threshold": 0.5,
    "risk_timeout_s": 1.5,
    "confirmations": true
  },
  "keys": { "openai": "NAME", "anthropic": "NAME", "gemini": "NAME" },
  "deciders": ["vendor:model"],
  "without": { "settings": { "max_turns": 1 }, "deciders": ["vendor:model"] },
  "callers": ["brain/cli/src/serve.rs:run"],
  "timeout": ["brain/cli/src/serve.rs:run"],
  "order": { "yes": ["task.updated"], "no": ["task.updated"], "dry_run": ["task.updated"] }
}
```
