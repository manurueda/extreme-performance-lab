//! The machine under Claude Code, as `cc-host` sees it, with what there is to say about it before measuring.

use crate::clean;
use lab_core::environment::Environment;
use lab_core::lab::Lab;
use serde_json::Value;

/// Everything that `cc-host` knows of this machine. It changes nothing and deletes nothing.
pub fn take(lab: &Lab) -> anyhow::Result<Value> {
    let mut machine = cc_host::inventory::take(lab)?;
    // Which Claude Code there is has its own answer, with where it comes from.
    if let Some(tools) = machine.pointer_mut("/environment/tools").and_then(Value::as_object_mut) {
        tools.remove("claude");
    }
    Ok(filter(machine))
}

fn filter(value: Value) -> Value {
    match value {
        Value::String(text) => clean::text(&text).into(),
        Value::Array(all) => all.into_iter().map(filter).collect(),
        Value::Object(fields) => {
            Value::Object(fields.into_iter().map(|(name, one)| (clean::text(&name), filter(one))).collect())
        }
        other => other,
    }
}

/// Where a run would happen, out of that.
pub fn environment(machine: &Value) -> Option<Environment> {
    serde_json::from_value(machine.get("environment")?.clone()).ok()
}

/// What can make a measurement say something else than it should, in words.
pub fn remarks(machine: &Value) -> Vec<String> {
    let text = |path: &str| machine.pointer(path).and_then(Value::as_str);
    let number = |path: &str| machine.pointer(path).and_then(Value::as_f64);
    let list = |path: &str| machine.pointer(path).and_then(Value::as_array).map_or(0, Vec::len);
    let mut all = Vec::new();
    if text("/environment/power") == Some("battery") {
        all.push("it runs from its battery, and that can make it slower".to_owned());
    }
    if text("/environment/power_mode") == Some("low") {
        all.push("it is in low power mode".to_owned());
    }
    if let Some(heat @ ("fair" | "serious" | "critical")) = text("/environment/thermal") {
        all.push(format!("its heat is {heat}: it may have slowed down already"));
    }
    if let Some(pressure @ ("warning" | "critical")) = text("/environment/memory_pressure") {
        all.push(format!("it is short of memory ({pressure})"));
    }
    let cores = ["/environment/performance_cores", "/environment/efficiency_cores"];
    let cores: f64 = cores.iter().filter_map(|path| number(path)).sum();
    if let Some(load) = number("/environment/load_1m").filter(|load| cores > 0.0 && *load > cores / 2.0) {
        all.push(format!("it is busy: {load:.1} programs want a processor, and it has {cores}"));
    }
    if let Some(free) = number("/free_bytes").filter(|free| *free < 20e9) {
        all.push(format!("the disk of the lab has {:.1} GB free", free / 1e9));
    }
    if let Some(files) = number("/limits/open_files").filter(|files| *files < 1024.0) {
        all.push(format!("a program can only open {files} files at once"));
    }
    if list("/network/proxies") > 0 {
        all.push("traffic goes through a proxy".to_owned());
    }
    if let Some(busy) = number("/spotlight/cpu_percent").filter(|busy| *busy >= 20.0) {
        all.push(format!("Spotlight is using {busy:.0}% of a processor"));
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn it_only_speaks_when_there_is_something_to_say() {
        let calm = json!({"environment": {"power": "ac", "performance_cores": 8, "load_1m": 1.0}, "free_bytes": 5e11});
        assert!(remarks(&calm).is_empty());
        let tired = json!({
            "environment": {"power": "battery", "power_mode": "low", "thermal": "serious", "memory_pressure": "warning",
                            "performance_cores": 4, "load_1m": 9.0},
            "free_bytes": 1e9, "limits": {"open_files": 256}, "network": {"proxies": ["HTTPS_PROXY"]},
            "spotlight": {"cpu_percent": 80.0},
        });
        assert_eq!(remarks(&tired).len(), 9);
        assert!(remarks(&json!({})).is_empty());
        assert_eq!(environment(&calm).unwrap().performance_cores, Some(8));
    }
}
