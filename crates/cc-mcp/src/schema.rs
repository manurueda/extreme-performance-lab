//! Whether what is good for one JSON Schema is good for another.
//!
//! That is what a client needs to know when a server changes: is what I send still taken, and is what I read still
//! there. In general nobody can decide it, so there are three answers, and "nobody can tell" is one of them. When this
//! says nothing, everything that the first one takes the second one takes too, for the words of JSON Schema that it
//! knows.

use serde::Serialize;
use serde_json::{Map, Value};
use std::collections::BTreeSet;

/// What a difference means for a client.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Effect {
    /// Nothing breaks.
    Harmless,
    /// Nobody can tell from here.
    Unclear,
    /// A client that worked can stop working.
    Breaks,
}

/// A difference in a schema.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Change {
    /// What it means.
    pub effect: Effect,
    /// Where, such as `/properties/text`.
    pub at: String,
    /// What it is.
    pub what: String,
}

/// Words that say nothing about what is valid.
const WORDS_FOR_PEOPLE: [&str; 12] = [
    "$schema",
    "$id",
    "$comment",
    "$defs",
    "definitions",
    "title",
    "description",
    "default",
    "examples",
    "deprecated",
    "readOnly",
    "writeOnly",
];
/// How deep we look. A schema can go around in circles.
const DEEP: usize = 24;

/// What a client that sends what `before` says finds when the server wants what `after` says.
pub fn inputs(before: &Value, after: &Value) -> Vec<Change> {
    let mut check =
        Check { narrow: before, wide: after, same_parts: same_parts(before, after), read: false, found: Vec::new() };
    check.fits(before, after, "", 0);
    check.found
}

/// What a client that reads what `before` says finds when the server gives what `after` says.
pub fn outputs(before: &Value, after: &Value) -> Vec<Change> {
    let mut check =
        Check { narrow: after, wide: before, same_parts: same_parts(before, after), read: true, found: Vec::new() };
    check.fits(after, before, "", 0);
    check.found
}

/// Whether the parts that others point to are the same. If something points to another place, only if all is.
fn same_parts(a: &Value, b: &Value) -> bool {
    let parts = |schema: &Value| -> Vec<Value> {
        ["$defs", "definitions"]
            .iter()
            .map(|word| {
                let all = schema.get(*word).and_then(Value::as_object).into_iter().flatten();
                all.map(|(name, part)| (name.clone(), essence(part))).collect()
            })
            .collect()
    };
    a == b || (parts(a) == parts(b) && !points_elsewhere(a) && !points_elsewhere(b))
}

fn points_elsewhere(schema: &Value) -> bool {
    match schema {
        Value::Object(all) => all.iter().any(|(word, value)| match value.as_str().filter(|_| word == "$ref") {
            Some(to) => !to.starts_with("#/$defs/") && !to.starts_with("#/definitions/"),
            None => points_elsewhere(value),
        }),
        Value::Array(all) => all.iter().any(points_elsewhere),
        _ => false,
    }
}

/// Looks for something that is good for `narrow` and not for `wide`.
struct Check<'a> {
    narrow: &'a Value,
    wide: &'a Value,
    /// What they point to is the same in both.
    same_parts: bool,
    /// The wide one is what somebody reads, so what is there and is not in it is not a problem.
    read: bool,
    found: Vec<Change>,
}

impl Check<'_> {
    fn add(&mut self, effect: Effect, at: &str, what: impl Into<String>) {
        let at = if at.is_empty() { "/" } else { at };
        self.found.push(Change { effect, at: at.to_owned(), what: what.into() });
    }

    fn fits(&mut self, narrow: &Value, wide: &Value, at: &str, depth: usize) {
        let (from, to) = (self.narrow, self.wide);
        let (Some(narrow), Some(wide)) = (follow(narrow, from), follow(wide, to)) else {
            return self.add(Effect::Unclear, at, "it points somewhere that is not in the schema");
        };
        if essence(wide) == Value::Object(Map::new()) || narrow == &Value::Bool(false) {
            return;
        }
        // The same words can mean something else if they point to a part that is not the same.
        if essence(narrow) == essence(wide) && (self.same_parts || !points(narrow)) {
            return;
        }
        if depth > DEEP {
            return self.add(Effect::Unclear, at, "it is too deep");
        }
        let nothing = Map::new();
        let narrow = narrow.as_object().unwrap_or(&nothing);
        let Some(wide) = wide.as_object() else {
            return self.add(Effect::Breaks, at, "nothing is taken here any more");
        };
        self.combined(narrow, wide, at, depth);
        self.types(narrow, wide, at);
        self.values(narrow, wide, at);
        self.limits(narrow, wide, at);
        self.objects(narrow, wide, at, depth);
        self.lists(narrow, wide, at, depth);
        const KNOWN: [&str; 27] = [
            "anyOf",
            "oneOf",
            "type",
            "enum",
            "const",
            "minimum",
            "maximum",
            "exclusiveMinimum",
            "exclusiveMaximum",
            "minLength",
            "maxLength",
            "minItems",
            "maxItems",
            "minProperties",
            "maxProperties",
            "pattern",
            "format",
            "multipleOf",
            "uniqueItems",
            "properties",
            "required",
            "additionalProperties",
            "items",
            "contentEncoding",
            "contentMediaType",
            "$ref",
            "$anchor",
        ];
        for (word, value) in wide {
            let known = KNOWN.contains(&word.as_str()) || WORDS_FOR_PEOPLE.contains(&word.as_str());
            if !known && !word.starts_with("x-") && narrow.get(word) != Some(value) {
                self.add(Effect::Unclear, at, format!("`{word}` is not the same, and we do not know what it means"));
            }
        }
    }

    /// One of several schemas.
    fn combined(&mut self, narrow: &Map<String, Value>, wide: &Map<String, Value>, at: &str, depth: usize) {
        for word in ["anyOf", "oneOf"] {
            let Some(Value::Array(branches)) = wide.get(word) else { continue };
            if narrow.get(word) == wide.get(word) && (self.same_parts || !branches.iter().any(points)) {
                continue;
            }
            // Everything of the narrow one has to fit in one of the others. `oneOf` wants only one, and that we cannot
            // see.
            let own = ["anyOf", "oneOf"].iter().find_map(|word| narrow.get(*word)?.as_array());
            let alone = [Value::Object(narrow.clone())];
            let own: &[Value] = own.map_or(&alone, Vec::as_slice);
            for (number, one) in own.iter().enumerate() {
                let fits = |branch: &&Value| {
                    let mut check = Check { found: Vec::new(), ..*self };
                    check.fits(one, branch, at, depth + 1);
                    check.found.iter().all(|change| change.effect == Effect::Harmless)
                };
                match branches.iter().filter(fits).count() {
                    0 => self.add(Effect::Unclear, at, format!("choice {} fits in none of `{word}`", number + 1)),
                    1 => {}
                    _ if word == "anyOf" => {}
                    _ => self.add(Effect::Unclear, at, format!("choice {} fits in several of `oneOf`", number + 1)),
                }
            }
        }
        // What the narrow one says with choices is not looked at when the wide one has none, apart from its types.
        let choices = narrow.contains_key("anyOf") || narrow.contains_key("oneOf");
        let none = !wide.contains_key("anyOf") && !wide.contains_key("oneOf");
        if choices && none && !wide.keys().all(|word| WORDS_FOR_PEOPLE.contains(&word.as_str())) {
            for one in ["anyOf", "oneOf"].iter().filter_map(|word| narrow.get(*word)?.as_array()).flatten() {
                self.fits(one, &Value::Object(wide.clone()), at, depth + 1);
            }
        }
    }

    fn types(&mut self, narrow: &Map<String, Value>, wide: &Map<String, Value>, at: &str) {
        let Some(allowed) = types(wide) else { return };
        if has_choices(narrow) && types(narrow).is_none() {
            return;
        }
        let Some(given) = types(narrow) else {
            let allowed: Vec<_> = allowed.into_iter().collect();
            return self.add(Effect::Breaks, at, format!("it was anything, and has to be {}", allowed.join(" or ")));
        };
        let fits = |one: &&String| allowed.contains(*one) || (*one == "integer" && allowed.contains("number"));
        let bad: Vec<String> = given.iter().filter(|one| !fits(one)).cloned().collect();
        if !bad.is_empty() {
            let allowed: Vec<_> = allowed.into_iter().collect();
            self.add(Effect::Breaks, at, format!("{} where only {} is good", bad.join(" or "), allowed.join(" or ")));
        }
    }

    /// The only values that there can be.
    fn values(&mut self, narrow: &Map<String, Value>, wide: &Map<String, Value>, at: &str) {
        let all = |schema: &Map<String, Value>| {
            schema.get("const").map(|one| vec![one.clone()]).or_else(|| schema.get("enum")?.as_array().cloned())
        };
        let Some(allowed) = all(wide) else { return };
        if has_choices(narrow) && all(narrow).is_none() {
            return;
        }
        let Some(given) = all(narrow) else {
            return self.add(Effect::Breaks, at, "only some values are good, and before there were more");
        };
        let gone: Vec<String> =
            given.iter().filter(|one| !allowed.contains(one)).map(|one| format!("{one:.60}")).collect();
        if !gone.is_empty() {
            self.add(Effect::Breaks, at, format!("{} is not good any more", gone.join(", ")));
        }
    }

    fn limits(&mut self, narrow: &Map<String, Value>, wide: &Map<String, Value>, at: &str) {
        let number = |schema: &Map<String, Value>, word: &str| schema.get(word).and_then(Value::as_f64);
        for (word, least) in [
            ("minimum", true),
            ("exclusiveMinimum", true),
            ("minLength", true),
            ("minItems", true),
            ("minProperties", true),
            ("maximum", false),
            ("exclusiveMaximum", false),
            ("maxLength", false),
            ("maxItems", false),
            ("maxProperties", false),
        ] {
            let Some(limit) = number(wide, word) else { continue };
            // Beyond this JSON has no whole numbers that everybody reads alike, so nobody sends them. Many write it anyway.
            if limit.abs() >= 9_007_199_254_740_991.0 && (limit < 0.0) == least {
                continue;
            }
            // To be at least nothing is no limit.
            if least && limit <= 0.0 && word != "minimum" && word != "exclusiveMinimum" {
                continue;
            }
            let good = number(narrow, word).is_some_and(|own| if least { own >= limit } else { own <= limit });
            if !good && !has_choices(narrow) {
                self.add(Effect::Breaks, at, format!("`{word}` is {limit}, and that is stricter"));
            }
        }
        for word in ["pattern", "format", "multipleOf", "contentEncoding", "contentMediaType"] {
            match (narrow.get(word), wide.get(word)) {
                (_, None) => {}
                (own, wanted) if own == wanted => {}
                (None, Some(wanted)) => {
                    self.add(Effect::Breaks, at, format!("`{word}` has to be {wanted:.80}, and nobody asked for it"));
                }
                (Some(_), Some(_)) => self.add(Effect::Unclear, at, format!("`{word}` is not the same")),
            }
        }
        if wide.get("uniqueItems") == Some(&Value::Bool(true)) && narrow.get("uniqueItems") != Some(&Value::Bool(true))
        {
            self.add(Effect::Breaks, at, "nothing can be twice in the list");
        }
    }

    fn objects(&mut self, narrow: &Map<String, Value>, wide: &Map<String, Value>, at: &str, depth: usize) {
        let properties = |schema: &Map<String, Value>| {
            schema.get("properties").and_then(Value::as_object).cloned().unwrap_or_default()
        };
        let required = |schema: &Map<String, Value>| -> BTreeSet<String> {
            let all = schema.get("required").and_then(Value::as_array).into_iter().flatten();
            all.filter_map(Value::as_str).map(str::to_owned).collect()
        };
        let (own, wanted) = (properties(narrow), properties(wide));
        if !has_choices(narrow) {
            for name in required(wide).difference(&required(narrow)) {
                let what = if self.read { "is not always there any more" } else { "has to be there now" };
                self.add(Effect::Breaks, at, format!("`{name}` {what}"));
            }
        }
        for (name, schema) in &own {
            let inside = format!("{at}/properties/{name}");
            match (wanted.get(name), wide.get("additionalProperties")) {
                (Some(other), _) => self.fits(schema, other, &inside, depth + 1),
                _ if self.read => self.add(Effect::Harmless, &inside, "it is new"),
                (None, Some(Value::Bool(false))) => self.add(Effect::Breaks, &inside, "it is not taken any more"),
                (None, Some(other @ Value::Object(_))) => self.fits(schema, other, &inside, depth + 1),
                (None, _) => self.add(Effect::Breaks, &inside, "nobody looks at it any more"),
            }
        }
        for name in wanted.keys().filter(|name| !own.contains_key(*name)) {
            let inside = format!("{at}/properties/{name}");
            if self.read {
                self.add(Effect::Breaks, &inside, "it is not there any more");
            } else if narrow.get("additionalProperties").is_some_and(|more| !matches!(more, Value::Bool(false))) {
                // Whoever could send anything could send this, as something else.
                self.add(Effect::Unclear, &inside, "it means something now, and before it could be anything");
            } else {
                self.add(Effect::Harmless, &inside, "it is new, and nobody has to send it");
            }
        }
        if let (Some(own @ Value::Object(_)), Some(other)) =
            (narrow.get("additionalProperties"), wide.get("additionalProperties"))
        {
            self.fits(own, other, &format!("{at}/additionalProperties"), depth + 1);
        } else if wide.get("additionalProperties").is_some_and(|more| *more != Value::Bool(true))
            && matches!(narrow.get("additionalProperties"), Some(Value::Bool(true)))
        {
            self.add(Effect::Breaks, at, "other properties are not taken any more");
        }
    }

    fn lists(&mut self, narrow: &Map<String, Value>, wide: &Map<String, Value>, at: &str, depth: usize) {
        let Some(wanted) = wide.get("items") else { return };
        let list = types(narrow).is_none_or(|types| types.contains("array"));
        if list && !has_choices(narrow) {
            self.fits(narrow.get("items").unwrap_or(&Value::Bool(true)), wanted, &format!("{at}/items"), depth + 1);
        }
    }
}

fn has_choices(schema: &Map<String, Value>) -> bool {
    schema.contains_key("anyOf") || schema.contains_key("oneOf")
}

/// The types that it allows. Nothing if it does not say.
fn types(schema: &Map<String, Value>) -> Option<BTreeSet<String>> {
    match schema.get("type") {
        Some(Value::String(one)) => Some(BTreeSet::from([one.clone()])),
        Some(Value::Array(all)) => Some(all.iter().filter_map(Value::as_str).map(str::to_owned).collect()),
        _ => {
            let all =
                schema.get("const").map(std::slice::from_ref).or_else(|| Some(schema.get("enum")?.as_array()?))?;
            Some(all.iter().map(|value| kind(value).to_owned()).collect())
        }
    }
}

fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(number) if number.is_i64() || number.is_u64() => "integer",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// Where a schema points to, if it points to a part of the same document. Never to the network.
fn follow<'a>(mut schema: &'a Value, root: &'a Value) -> Option<&'a Value> {
    for _ in 0..DEEP {
        let Some(to) = schema.get("$ref").and_then(Value::as_str) else { return Some(schema) };
        schema = root.pointer(to.strip_prefix('#')?)?;
    }
    None
}

fn points(schema: &Value) -> bool {
    match schema {
        Value::Object(all) => all.contains_key("$ref") || all.values().any(points),
        Value::Array(all) => all.iter().any(points),
        _ => false,
    }
}

/// A schema without what is only for people. Two with the same essence take the same things.
fn essence(schema: &Value) -> Value {
    match schema {
        Value::Bool(true) => Value::Object(Map::new()),
        Value::Object(all) => {
            let mut some = Map::new();
            for (word, value) in all {
                if WORDS_FOR_PEOPLE.contains(&word.as_str()) || word.starts_with("x-") {
                    continue;
                }
                let value = match (word.as_str(), value) {
                    // Here the words are names, and one can be called `title`.
                    ("properties", Value::Object(all)) => {
                        all.iter().map(|(name, schema)| (name.clone(), essence(schema))).collect()
                    }
                    ("required", Value::Array(all)) => {
                        let mut all: Vec<Value> = all.clone();
                        all.sort_by_cached_key(Value::to_string);
                        Value::Array(all)
                    }
                    ("items" | "additionalProperties" | "not", schema) => essence(schema),
                    ("anyOf" | "oneOf" | "allOf", Value::Array(all)) => all.iter().map(essence).collect(),
                    (_, value) => value.clone(),
                };
                some.insert(word.clone(), value);
            }
            Value::Object(some)
        }
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use serde_json::json;

    fn worst(changes: &[Change]) -> Effect {
        changes.iter().map(|change| change.effect).max().unwrap_or(Effect::Harmless)
    }

    fn object(properties: Value, required: Value) -> Value {
        json!({"type": "object", "properties": properties, "required": required})
    }

    #[test]
    fn what_breaks_whoever_sends() {
        let before = object(json!({"a": {"type": "string"}, "b": {"type": "integer"}}), json!(["a"]));
        let after = |properties, required| worst(&inputs(&before, &object(properties, required)));
        let same = json!({"b": {"type": "integer"}, "a": {"type": "string", "description": "new words"}});
        assert_eq!(after(same.clone(), json!(["a"])), Effect::Harmless);
        assert_eq!(after(same.clone(), json!([])), Effect::Harmless);
        assert_eq!(after(same, json!(["b", "a"])), Effect::Breaks);
        for (a, expected) in [
            (json!({"type": ["string", "null"]}), Effect::Harmless),
            (json!({"type": "integer"}), Effect::Breaks),
            (json!({"type": "string", "maxLength": 3}), Effect::Breaks),
            (json!({"type": "string", "enum": ["x"]}), Effect::Breaks),
            (json!({"type": "string", "pattern": "^x"}), Effect::Breaks),
            (json!({}), Effect::Harmless),
            (json!({"type": "string", "maxLength": 9_007_199_254_740_991_u64}), Effect::Harmless),
            (json!({"anyOf": [{"type": "integer"}, {"type": "string"}]}), Effect::Harmless),
            (json!({"anyOf": [{"type": "integer"}, {"type": "null"}]}), Effect::Unclear),
            (json!({"type": "string", "not": {"const": "x"}}), Effect::Unclear),
        ] {
            assert_eq!(after(json!({"a": a, "b": {"type": "number"}}), json!(["a"])), expected, "{a}");
        }
        // Whoever sends it will think that it counts.
        assert_eq!(after(json!({"a": {"type": "string"}}), json!(["a"])), Effect::Breaks);
        let new = json!({"a": {"type": "string"}, "b": {"type": "integer"}, "c": {}});
        assert_eq!(after(new, json!(["a"])), Effect::Harmless);
    }

    #[test]
    fn what_breaks_whoever_reads() {
        let before = object(json!({"n": {"type": "number"}, "o": {"type": "string"}}), json!(["n"]));
        let after = |properties, required| worst(&outputs(&before, &object(properties, required)));
        let text = json!({"type": "string"});
        assert_eq!(after(json!({"n": {"type": "integer"}, "o": text, "x": {}}), json!(["n", "x"])), Effect::Harmless);
        assert_eq!(after(json!({"n": {"type": ["number", "null"]}, "o": text}), json!(["n"])), Effect::Breaks);
        assert_eq!(after(json!({"n": {"type": "number"}, "o": text}), json!([])), Effect::Breaks);
        assert_eq!(after(json!({"n": {"type": "number"}}), json!(["n"])), Effect::Breaks);
    }

    #[test]
    fn schemas_that_point_and_go_around() {
        let tree = |leaf: &str| {
            json!({
                "$ref": "#/$defs/tree",
                "$defs": {"tree": {"type": "object", "properties": {"leaf": {"type": leaf}, "next": {"$ref": "#/$defs/tree"}}}},
            })
        };
        assert_eq!(worst(&inputs(&tree("string"), &tree("integer"))), Effect::Breaks);
        assert_eq!(inputs(&tree("string"), &tree("string")), []);
        let mut words = tree("string");
        words["$defs"]["tree"]["description"] = "a tree".into();
        assert_eq!(inputs(&tree("string"), &words), []);
        assert_eq!(
            worst(&inputs(&json!({"$ref": "https://example.com/x"}), &json!({"type": "string"}))),
            Effect::Unclear
        );
        assert_eq!(worst(&inputs(&json!({}), &json!({}))), Effect::Harmless);
    }

    /// A validator for the few words that the schemas below have.
    fn valid(schema: &Value, value: &Value) -> bool {
        let Some(all) = schema.as_object() else { return schema.as_bool().unwrap() };
        all.iter().all(|(word, says)| match word.as_str() {
            "type" => {
                let is = |name: &Value| name == kind(value) || (name == "number" && kind(value) == "integer");
                says.as_array().map_or_else(|| is(says), |all| all.iter().any(is))
            }
            "enum" => says.as_array().unwrap().contains(value),
            "minimum" => value.as_f64().is_none_or(|own| own >= says.as_f64().unwrap()),
            "maximum" => value.as_f64().is_none_or(|own| own <= says.as_f64().unwrap()),
            "maxLength" => value.as_str().is_none_or(|own| own.len() as f64 <= says.as_f64().unwrap()),
            "items" => value.as_array().is_none_or(|own| own.iter().all(|one| valid(says, one))),
            "anyOf" => says.as_array().unwrap().iter().any(|one| valid(one, value)),
            "required" => value
                .as_object()
                .is_none_or(|own| says.as_array().unwrap().iter().all(|name| own.contains_key(name.as_str().unwrap()))),
            "properties" => value.as_object().is_none_or(|own| {
                says.as_object()
                    .unwrap()
                    .iter()
                    .all(|(name, schema)| own.get(name).is_none_or(|one| valid(schema, one)))
            }),
            "additionalProperties" => value.as_object().is_none_or(|own| {
                let known = all.get("properties").and_then(Value::as_object);
                own.iter()
                    .filter(|(name, _)| known.is_none_or(|known| !known.contains_key(*name)))
                    .all(|(_, one)| valid(says, one))
            }),
            other => panic!("{other}"),
        })
    }

    fn schema() -> impl Strategy<Value = Value> {
        let leaf = prop_oneof![
            Just(json!({})),
            prop::sample::subsequence(vec!["string", "integer", "number", "null", "boolean"], 1..3)
                .prop_map(|types| json!({"type": types})),
            prop::sample::subsequence(vec![json!("a"), json!("abc"), json!(1), json!(5), Value::Null], 1..4)
                .prop_map(|all| json!({"enum": all})),
            (0..4, 3..7).prop_map(|(least, most)| json!({"type": "integer", "minimum": least, "maximum": most})),
            (0..4).prop_map(|most| json!({"type": "string", "maxLength": most})),
        ];
        leaf.prop_recursive(3, 16, 3, |inner| {
            prop_oneof![
                inner.clone().prop_map(|items| json!({"type": "array", "items": items})),
                prop::collection::vec(inner.clone(), 1..3).prop_map(|all| json!({"anyOf": all})),
                (
                    prop::collection::btree_map("[ab]", inner.clone(), 0..3),
                    prop::sample::subsequence(vec!["a", "b"], 0..3),
                    prop::option::of(any::<bool>()),
                )
                    .prop_map(|(properties, required, more)| {
                        let mut schema = json!({"type": "object", "properties": properties, "required": required});
                        if let Some(more) = more {
                            schema["additionalProperties"] = more.into();
                        }
                        schema
                    }),
            ]
        })
    }

    fn value() -> impl Strategy<Value = Value> {
        let leaf = prop_oneof![
            Just(Value::Null),
            any::<bool>().prop_map(Value::from),
            (0..8).prop_map(Value::from),
            Just(json!(1.5)),
            "[a-c]{0,4}".prop_map(Value::from),
        ];
        leaf.prop_recursive(3, 12, 3, |inner| {
            prop_oneof![
                prop::collection::vec(inner.clone(), 0..3).prop_map(Value::from),
                prop::collection::btree_map("[ab]", inner, 0..3).prop_map(|all| json!(all)),
            ]
        })
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(4000))]

        #[test]
        fn if_it_says_nothing_then_nothing_breaks(before in schema(), after in schema(), value in value()) {
            if worst(&inputs(&before, &after)) == Effect::Harmless && valid(&before, &value) && !only_unlisted(&before, &value) {
                prop_assert!(valid(&after, &value), "{} -> {}: {}", before, after, value);
            }
        }

        #[test]
        fn a_schema_is_as_good_as_itself(schema in schema()) {
            prop_assert_eq!(worst(&inputs(&schema, &schema)), Effect::Harmless);
            prop_assert_eq!(worst(&outputs(&schema, &schema)), Effect::Harmless);
        }
    }

    /// Whether it has something that its schema does not speak about. A client only sends what it has been told, so we
    /// do not look at that.
    fn only_unlisted(schema: &Value, value: &Value) -> bool {
        match (schema.as_object(), value) {
            (Some(all), Value::Object(own)) => {
                let known = all.get("properties").and_then(Value::as_object);
                own.iter().any(|(name, one)| match known.and_then(|known| known.get(name)) {
                    Some(schema) => only_unlisted(schema, one),
                    None => true,
                }) || choices(all, value)
            }
            (Some(all), Value::Array(own)) => {
                all.get("items").is_none_or(|items| own.iter().any(|one| only_unlisted(items, one))) && !own.is_empty()
                    || choices(all, value)
            }
            _ => false,
        }
    }

    fn choices(all: &Map<String, Value>, value: &Value) -> bool {
        all.get("anyOf").and_then(Value::as_array).is_some_and(|all| all.iter().any(|one| only_unlisted(one, value)))
    }
}
