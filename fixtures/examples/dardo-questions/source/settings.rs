//! Questions 1 to 3, asked of the code itself. `prove.py` puts this into Dardo as `brain/kernel/tests/answers.rs`.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use dardo_kernel::Config;
use dardo_kernel::config::Sources;
use dardo_kernel::egress::{Job, check};
use serde_json::{Map, Value, json};

const HIS_FILE: &str = r#"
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
"#;
const FILE_OF_THE_FOLDER: &str = r#"
max-turns = 5
max_tokens = 800
risk_threshold = 0.9
live-silence-ms = 450
confirmations = false
stt = "openai:whisper-1"
"#;
const ENVIRONMENT: &[(&str, &str)] = &[
    ("DARDO_MAX_TOKENS", "900"),
    ("DARDO_RISK_TIMEOUT_S", ""),
    ("OPENAI_API_KEY", "key-1"),
    ("CLAUDE_API_KEY", "key-2"),
    ("GEMINI_API_KEY", ""),
    ("GOOGLE_API_KEY", "key-3"),
];
const DECIDERS: &[&str] = &[
    "heuristic",
    "nemotron",
    "OpenAI:gpt-6-mini",
    "structured:openai:gpt-6-mini",
    "gemini-decision:gemini-flash",
    "gemini-decision:gemini-pro",
    "openrouter:acme/judge",
    "openrouter:acme/judge-2",
    "structured:ollama:qwen3-vl",
    "structured:ollama:gpt-oss:120b-cloud",
    "structured:vllm:judge",
    "structured:lmstudio:judge",
    "structured:fake:demo",
    "structured",
    "whisper-local",
];

fn load(home: &Path, more: &[(&str, &str)]) -> Config {
    let home_is = [("HOME", home.to_str().unwrap())];
    let env = home_is.iter().chain(ENVIRONMENT).chain(more);
    Config::load(Sources {
        env: env.map(|(name, value)| (name.to_string(), value.to_string())).collect(),
        working_directory: Some(home.join("project")),
        app_provider: Some("ollama:gemma4:e4b".into()),
        ..Sources::default()
    })
    .unwrap()
}

fn settings(c: &Config) -> Map<String, Value> {
    let all = json!({
        "provider": c.provider, "stt": c.stt, "live_provider": c.live_provider, "max_turns": c.max_turns,
        "max_tokens": c.max_tokens, "live_silence_ms": c.live_silence_ms, "risk_threshold": c.risk_threshold,
        "risk_timeout_s": c.risk_timeout_s, "confirmations": c.confirmations,
    });
    all.as_object().unwrap().clone()
}

fn allowed(c: &Config) -> BTreeSet<&'static str> {
    let is_allowed = |spec: &&&str| check(Job::Decider, spec, c).is_ok();
    DECIDERS.iter().filter(is_allowed).copied().collect()
}

fn set(list: &Value) -> BTreeSet<&str> {
    list.as_array().unwrap().iter().map(|one| one.as_str().unwrap()).collect()
}

#[test]
fn the_answers_are_what_the_code_does() {
    let truth = fs::read_to_string(std::env::var("TRUTH").unwrap()).unwrap();
    let truth: Value = serde_json::from_str(&truth).unwrap();
    let home = tempfile::tempdir().unwrap();
    for (path, text) in [(".config/dardo/config.toml", HIS_FILE), ("project/dardo.toml", FILE_OF_THE_FOLDER)] {
        let path = home.path().join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    let with = load(home.path(), &[("DARDO_OLLAMA_BASE_URL", "http://localhost:11434/v1")]);
    let without = load(home.path(), &[]);
    let (first, second) = (settings(&with), settings(&without));
    assert_eq!(Value::Object(first.clone()), truth["settings"]);
    for (vendor, name) in truth["keys"].as_object().unwrap() {
        assert_eq!(with.api_key_source(vendor), name.as_str(), "{vendor}");
    }
    assert_eq!(allowed(&with), set(&truth["deciders"]));

    let changed: Map<String, Value> = second.into_iter().filter(|(name, value)| first[name] != *value).collect();
    assert_eq!(Value::Object(changed), truth["without"]["settings"]);
    assert_eq!(allowed(&without), set(&truth["without"]["deciders"]));
}
