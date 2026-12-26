//! The one place through which every word of a file goes before anybody sees it: names of projects, of agents, of their
//! types, of tools and of models.

/// As long as a name may be, in letters.
const LONGEST: usize = 100;

/// Nobody sees these letters, and some of them turn the text around them.
fn hidden(letter: char) -> bool {
    matches!(
        letter,
        '\u{ad}' | '\u{61c}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}'
            | '\u{2060}'..='\u{206f}' | '\u{feff}' | '\u{fff9}'..='\u{fffb}' | '\u{e0000}'..='\u{e0fff}'
    )
}

/// The same name in one line, without what a terminal would obey, and cut if it is too long. Nothing if nothing is left.
pub fn clean(text: &str) -> Option<String> {
    let mut all = String::new();
    let (mut letters, mut space) = (0, false);
    for letter in text.chars().filter(|letter| !hidden(*letter)) {
        if letter.is_control() || letter.is_whitespace() {
            space = letters > 0;
            continue;
        }
        if letters + usize::from(space) >= LONGEST {
            all.push('…');
            break;
        }
        if std::mem::take(&mut space) {
            all.push(' ');
            letters += 1;
        }
        all.push(letter);
        letters += 1;
    }
    (letters > 0).then_some(all)
}

/// Whether this can be the id of a session or of an agent. Anything else could say something, or be a path.
pub fn is_id(text: &str) -> bool {
    (1..=LONGEST).contains(&text.len()) && text.bytes().all(|one| one.is_ascii_alphanumeric() || b"-_".contains(&one))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_one_line_that_nobody_obeys() {
        assert_eq!(clean("Look for the slow test").as_deref(), Some("Look for the slow test"));
        assert_eq!(clean("  a\r\n\tb\u{1b}[31m c\u{2028}d ").as_deref(), Some("a b [31m c d"));
        assert_eq!(clean("a\u{202e}b\u{2066}c\u{200b}").as_deref(), Some("abc"));
        assert_eq!(clean(" \n\u{202e}"), None);
        assert_eq!(clean(""), None);
    }

    #[test]
    fn a_long_name_is_cut() {
        assert_eq!(clean(&"ñ".repeat(100)).unwrap(), "ñ".repeat(100));
        assert_eq!(clean(&"ñ".repeat(101)).unwrap(), format!("{}…", "ñ".repeat(100)));
        assert_eq!(clean(&"a ".repeat(5000)).unwrap().chars().count(), 100);
    }

    #[test]
    fn an_id_says_nothing_else() {
        assert!(is_id("5f3c0000-0000-4000-8000-0000000000e1") && is_id("a1b2c3") && is_id("a_side"));
        for other in ["", "/home/ana", "a b", "a.b", "..", "año", &"a".repeat(101)] {
            assert!(!is_id(other), "{other}");
        }
    }
}
