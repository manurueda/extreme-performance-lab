//! The heading of a skill, a rule or an agent: YAML between two lines with `---`.

use serde_json::{Map, Value};

/// A heading that is longer than this is not read.
const LONGEST: usize = 64 << 10;

/// What a file says about itself, and the rest of it.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Heading {
    fields: Map<String, Value>,
    /// How many lines the heading has, with both of its `---`.
    pub lines: usize,
    /// Where the body begins, in bytes.
    pub body: usize,
    /// Why Claude Code would not take its fields.
    pub problem: Option<&'static str>,
}

impl Heading {
    /// The first line has to be `---`. If it is not, there is no heading.
    pub fn of(text: &str) -> Self {
        let mut lines = text.split_inclusive('\n');
        let Some(first) = lines.next().filter(|line| line.trim_end() == "---") else { return Self::default() };
        let (mut body, mut count) = (first.len(), 1);
        let begins = body;
        for line in lines {
            count += 1;
            let ends = body;
            body += line.len();
            if line.trim_end() != "---" {
                continue;
            }
            let mut heading = Self { lines: count, body, ..Self::default() };
            let yaml = &text[begins..ends];
            if yaml.len() > LONGEST {
                heading.problem = Some("its heading is too long");
            } else if !yaml.trim().is_empty() {
                match serde_saphyr::from_str::<Value>(yaml) {
                    Ok(Value::Object(fields)) => heading.fields = fields,
                    Ok(Value::Null) => {}
                    _ => heading.problem = Some("its heading is not YAML, so it loads without any of its fields"),
                }
            }
            return heading;
        }
        Self { problem: Some("its heading has no end"), ..Self::default() }
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.fields.get(name).filter(|value| !value.is_null())
    }

    /// A text. A number or a yes counts as one, because YAML decides that by itself.
    pub fn text(&self, name: &str) -> Option<String> {
        match self.get(name)? {
            Value::String(text) => Some(text.clone()),
            one @ (Value::Number(_) | Value::Bool(_)) => Some(one.to_string()),
            _ => None,
        }
    }

    /// Yes or no, in any of the ways that Claude Code takes.
    pub fn flag(&self, name: &str) -> Option<bool> {
        match self.text(name)?.to_lowercase().as_str() {
            "true" | "yes" | "on" | "1" => Some(true),
            "false" | "no" | "off" | "0" => Some(false),
            _ => None,
        }
    }

    /// A list, or a text with commas. The commas inside of brackets do not cut.
    pub fn list(&self, name: &str) -> Vec<String> {
        match self.get(name) {
            Some(Value::Array(all)) => all.iter().filter_map(|one| one.as_str().map(str::to_owned)).collect(),
            Some(Value::String(text)) => split(text),
            _ => Vec::new(),
        }
    }
}

fn split(text: &str) -> Vec<String> {
    let mut depth = 0_i32;
    let cut = |one: char| {
        match one {
            '(' | '{' | '[' => depth += 1,
            ')' | '}' | ']' => depth -= 1,
            _ => {}
        }
        one == ',' && depth <= 0
    };
    text.split(cut).map(|one| one.trim().to_owned()).filter(|one| !one.is_empty()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_reads_what_people_write() {
        let text = "---\nname: x\ndescription: >\n  two\n  lines\npaths: \"src/*.{ts,tsx}, lib/**\"\ntools: [Read, Bash]\nuser-invocable: no\n---\nbody\n";
        let heading = Heading::of(text);
        assert_eq!(heading.text("name").as_deref(), Some("x"));
        assert_eq!(heading.text("description").as_deref().map(str::trim), Some("two lines"));
        assert_eq!(heading.list("paths"), ["src/*.{ts,tsx}", "lib/**"]);
        assert_eq!(heading.list("tools"), ["Read", "Bash"]);
        assert_eq!(heading.flag("user-invocable"), Some(false));
        assert_eq!(&text[heading.body..], "body\n");
        assert_eq!(heading.lines, 9);
        assert_eq!(heading.problem, None);
    }

    #[test]
    fn damaged_headings_are_said_and_do_no_harm() {
        assert_eq!(Heading::of("# x\n---\na: b\n---\n"), Heading::default());
        assert!(Heading::of("---\nname: x\n").problem.unwrap().contains("no end"));
        assert!(Heading::of("---\ndescription: a: b: c\n---\n").problem.is_some());
        assert!(Heading::of("---\n- a\n---\n").problem.is_some());
        // Each name is ten times the one before: written out it would fill the memory.
        let mut bomb = String::from("---\na0: &a0 [x, x, x, x, x, x, x, x, x, x]\n");
        for at in 1..12 {
            let before = format!("*a{}, ", at - 1).repeat(10);
            bomb.push_str(&format!("a{at}: &a{at} [{}]\n", before.trim_end_matches(", ")));
        }
        bomb.push_str("---\n");
        assert!(Heading::of(&bomb).problem.is_some());
        assert!(Heading::of(&format!("---\na: {}\n---\n", "x".repeat(LONGEST))).problem.is_some());
    }
}
