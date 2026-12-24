//! Uses of tools that somebody has written down, to try a server with. Whoever writes one here allows that use.

use anyhow::{Context, Result};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A file of cases.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cases {
    /// Each of them.
    #[serde(rename = "case", default)]
    pub cases: Vec<Case>,
}

/// One use of a tool.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    /// Which tool.
    pub tool: String,
    /// With what.
    #[serde(default = "nothing")]
    pub arguments: Value,
    /// What to change in both answers before they are compared, because it is different each time and does not matter.
    #[serde(default, rename = "change")]
    pub changes: Vec<Change>,
}

fn nothing() -> Value {
    Value::Object(serde_json::Map::new())
}

/// Something that does not matter in an answer. It has to say one thing to do.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Change {
    /// Where: `/structuredContent/items/*/time`. A `*` is any place. Without it, everywhere.
    pub at: String,
    /// It does not count at all.
    pub drop: bool,
    /// The order of this list does not count.
    pub sort: bool,
    /// Numbers with so many digits behind the point.
    pub digits: Option<u8>,
    /// This expression, inside of texts…
    pub find: Option<String>,
    /// …is the same as this.
    pub put: Option<String>,
}

impl Case {
    /// The answer without what does not matter.
    pub fn normal(&self, answer: &Value) -> Result<Value> {
        let mut answer = answer.clone();
        // Many servers answer with JSON inside of a text, and there spaces and order do not mean anything.
        if let Some(Value::Array(content)) = answer.get_mut("content") {
            for one in content {
                if let Some(text) = one["text"].as_str()
                    && text.trim_start().starts_with(['{', '['])
                    && let Ok(value) = serde_json::from_str(text)
                {
                    one["text"] = value;
                }
            }
        }
        for change in &self.changes {
            change.make(&mut answer).with_context(|| format!("a change of the case of {}", self.tool))?;
        }
        Ok(answer)
    }
}

impl Change {
    fn make(&self, answer: &mut Value) -> Result<()> {
        let find = self.find.as_deref().map(Regex::new).transpose().context("`find` is no expression")?;
        let what = usize::from(self.drop) + usize::from(self.sort) + usize::from(self.digits.is_some());
        anyhow::ensure!(what + usize::from(find.is_some()) == 1, "it needs one of `drop`, `sort`, `digits` or `find`");
        let path: Vec<&str> = self.at.split('/').skip(1).collect();
        if self.drop {
            anyhow::ensure!(!path.is_empty(), "to drop something, say where it is with `at`");
            drop_at(answer, &path);
            return Ok(());
        }
        each_at(answer, &path, &mut |value| {
            if self.sort {
                if let Value::Array(all) = value {
                    all.sort_by_cached_key(crate::rpc::canonical);
                }
            } else {
                deep(value, &mut |value| match (value, self.digits, &find) {
                    (Value::Number(number), Some(digits), _) => {
                        if let Some(float) = number.as_f64() {
                            let factor = 10f64.powi(i32::from(digits));
                            *number = serde_json::Number::from_f64((float * factor).round() / factor)
                                .unwrap_or_else(|| number.clone());
                        }
                    }
                    (Value::String(text), _, Some(find)) => {
                        *text = find.replace_all(text, self.put.as_deref().unwrap_or_default()).into_owned();
                    }
                    _ => {}
                });
            }
        });
        Ok(())
    }
}

fn inside<'a>(value: &'a mut Value, step: &str) -> Vec<&'a mut Value> {
    match value {
        Value::Object(all) => {
            if step == "*" {
                all.values_mut().collect()
            } else {
                all.get_mut(step).into_iter().collect()
            }
        }
        Value::Array(all) => {
            if step == "*" {
                all.iter_mut().collect()
            } else {
                step.parse::<usize>().ok().and_then(|at| all.get_mut(at)).into_iter().collect()
            }
        }
        _ => Vec::new(),
    }
}

fn each_at(value: &mut Value, path: &[&str], what: &mut dyn FnMut(&mut Value)) {
    match path.split_first() {
        None => what(value),
        Some((step, rest)) => inside(value, step).into_iter().for_each(|one| each_at(one, rest, what)),
    }
}

fn drop_at(value: &mut Value, path: &[&str]) {
    match path {
        [] => {}
        [last] => match value {
            Value::Object(all) if *last == "*" => all.clear(),
            Value::Object(all) => drop(all.remove(*last)),
            Value::Array(all) if *last == "*" => all.clear(),
            Value::Array(all) => {
                if let Some(at) = last.parse::<usize>().ok().filter(|at| *at < all.len()) {
                    all.remove(at);
                }
            }
            _ => {}
        },
        [step, rest @ ..] => inside(value, step).into_iter().for_each(|one| drop_at(one, rest)),
    }
}

fn deep(value: &mut Value, what: &mut dyn FnMut(&mut Value)) {
    what(value);
    match value {
        Value::Object(all) => all.values_mut().for_each(|one| deep(one, what)),
        Value::Array(all) => all.iter_mut().for_each(|one| deep(one, what)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn normal(changes: &str, answer: Value) -> Value {
        let cases: Cases = toml::from_str(&format!("[[case]]\ntool = 'a'\n{changes}")).unwrap();
        cases.cases[0].normal(&answer).unwrap()
    }

    #[test]
    fn only_what_somebody_says_is_changed() {
        let answer = json!({"a": [{"t": 1.26, "n": 2}, {"t": 3, "n": 1}], "b": "took 15 ms"});
        assert_eq!(normal("", answer.clone()), answer);
        assert_eq!(
            normal("change = [{ at = '/a/*/t', drop = true }]", answer.clone())["a"],
            json!([{"n": 2}, {"n": 1}])
        );
        assert_eq!(
            normal("change = [{ at = '/a/*/t', drop = true }, { at = '/a', sort = true }]", answer.clone())["a"],
            json!([{"n": 1}, {"n": 2}])
        );
        assert_eq!(normal("change = [{ digits = 1 }]", answer.clone())["a"][0]["t"], 1.3);
        assert_eq!(normal("change = [{ find = '[0-9]+ ms', put = 'N ms' }]", answer)["b"], "took N ms");
    }

    #[test]
    fn json_inside_of_a_text_is_json() {
        let with = |text: &str| normal("", json!({"content": [{"type": "text", "text": text}]}));
        assert_eq!(with(r#"{"a": 1, "b": 2}"#), with(r#"{"b":2,"a":1}"#));
        assert_ne!(with("a  b"), with("a b"));
    }

    #[test]
    fn a_change_says_one_thing() {
        for bad in ["{ at = '/a' }", "{ drop = true }", "{ at = '/a', drop = true, sort = true }", "{ find = '(' }"] {
            let cases: Cases = toml::from_str(&format!("[[case]]\ntool = 'a'\nchange = [{bad}]")).unwrap();
            assert!(cases.cases[0].normal(&json!({})).is_err(), "{bad}");
        }
    }
}
