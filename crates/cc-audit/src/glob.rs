//! Patterns for paths, as people write them in settings: `**`, `*`, `?`, `[a-z]` and `{a,b}`.

use regex::Regex;

/// The longest pattern that we take.
const LONGEST: usize = 4096;

/// The pattern as a regular expression for a whole path. Nothing if it is not one that we understand.
pub fn compile(glob: &str) -> Option<Regex> {
    if glob.len() > LONGEST {
        return None;
    }
    let mut expression = String::from("^");
    let mut rest = glob;
    let mut braces = 0;
    while let Some(one) = rest.chars().next() {
        if let Some(after) = rest.strip_prefix("**/") {
            expression.push_str("(?:.*/)?");
            rest = after;
            continue;
        }
        if let Some(after) = rest.strip_prefix("**") {
            expression.push_str(".*");
            rest = after;
            continue;
        }
        rest = &rest[one.len_utf8()..];
        match one {
            '*' => expression.push_str("[^/]*"),
            '?' => expression.push_str("[^/]"),
            '{' => {
                braces += 1;
                expression.push_str("(?:");
            }
            '}' if braces > 0 => {
                braces -= 1;
                expression.push(')');
            }
            ',' if braces > 0 => expression.push('|'),
            '[' if rest.contains(']') => {
                let (inside, after) = rest.split_once(']')?;
                let inside = inside.replace('\\', r"\\").replace('[', r"\[");
                let inside = inside.strip_prefix('!').map_or(inside.clone(), |others| format!("^{others}"));
                expression.push_str(&format!("[{inside}]"));
                rest = after;
            }
            other => expression.push_str(&regex::escape(&other.to_string())),
        }
    }
    expression.push('$');
    Regex::new(&expression).ok()
}

/// Whether any of the patterns is for this path.
pub fn any(globs: &[String], path: &str) -> bool {
    globs.iter().filter_map(|glob| compile(glob)).any(|glob| glob.is_match(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_mean_what_people_expect() {
        let fits = |glob: &str, path: &str| any(&[glob.to_owned()], path);
        assert!(fits("**/CLAUDE.md", "/a/b/CLAUDE.md"));
        assert!(fits("/a/**", "/a/b/c.md"));
        assert!(fits("src/*.{ts,tsx}", "src/x.tsx"));
        assert!(!fits("src/*.ts", "src/a/x.ts"));
        assert!(!fits("/a/*.md", "/a/xmd"));
        assert!(fits("[!a]?.rs", "bc.rs") && !fits("[!a]?.rs", "ac.rs"));
        assert!(!fits("{open", "open"));
    }
}
