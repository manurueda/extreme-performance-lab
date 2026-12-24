//! What changes between two texts, line by line, as `diff -u` writes it.

use std::fmt::Write;

/// Lines around a change.
const AROUND: usize = 3;
/// How large a table we fill to find what two texts have in common. With more, what is in the middle is shown as if all
/// of it had changed, which is true and less short.
const LARGEST_TABLE: usize = 4_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line<'a> {
    Same(&'a str),
    Gone(&'a str),
    New(&'a str),
}

/// The changes from one text to another. Nothing if they are the same.
pub fn unified(before: &str, after: &str) -> String {
    let (one, two): (Vec<&str>, Vec<&str>) = (split(before), split(after));
    let lines = compare(&one, &two);
    let changed: Vec<usize> =
        lines.iter().enumerate().filter(|(_, line)| !matches!(line, Line::Same(_))).map(|(at, _)| at).collect();
    let mut text = String::new();
    let mut next = 0;
    while let Some(&first) = changed.get(next) {
        // Changes that are close go together.
        let mut last = first;
        while let Some(&more) = changed.get(next).filter(|&&more| more <= last + 2 * AROUND + 1) {
            last = more;
            next += 1;
        }
        let from = first.saturating_sub(AROUND);
        let until = (last + AROUND + 1).min(lines.len());
        hunk(&mut text, &lines, from, until);
    }
    text
}

fn split(text: &str) -> Vec<&str> {
    text.split_inclusive('\n').collect()
}

fn hunk(text: &mut String, lines: &[Line<'_>], from: usize, until: usize) {
    let count = |lines: &[Line<'_>]| {
        let old = lines.iter().filter(|line| !matches!(line, Line::New(_))).count();
        let new = lines.iter().filter(|line| !matches!(line, Line::Gone(_))).count();
        (old, new)
    };
    let (old_before, new_before) = count(&lines[..from]);
    let (old, new) = count(&lines[from..until]);
    // Without lines, it is the one before that counts.
    let start = |before: usize, here: usize| if here == 0 { before } else { before + 1 };
    let _ = writeln!(text, "@@ -{},{old} +{},{new} @@", start(old_before, old), start(new_before, new));
    for line in &lines[from..until] {
        let (mark, line) = match line {
            Line::Same(line) => (' ', line),
            Line::Gone(line) => ('-', line),
            Line::New(line) => ('+', line),
        };
        text.push(mark);
        text.push_str(line);
        if !line.ends_with('\n') {
            text.push_str("\n\\ No newline at end of file\n");
        }
    }
}

fn compare<'a>(one: &[&'a str], two: &[&'a str]) -> Vec<Line<'a>> {
    let head = one.iter().zip(two).take_while(|(a, b)| a == b).count();
    let (rest_one, rest_two) = (&one[head..], &two[head..]);
    let tail = rest_one.iter().rev().zip(rest_two.iter().rev()).take_while(|(a, b)| a == b).count();
    let (a, b) = (&rest_one[..rest_one.len() - tail], &rest_two[..rest_two.len() - tail]);

    let mut lines: Vec<_> = one[..head].iter().map(|line| Line::Same(line)).collect();
    let width = b.len() + 1;
    if (a.len() + 1).saturating_mul(width) > LARGEST_TABLE {
        lines.extend(a.iter().map(|line| Line::Gone(line)));
        lines.extend(b.iter().map(|line| Line::New(line)));
    } else {
        // How many lines the rests of both have in common, from each place on.
        let mut common = vec![0_u32; (a.len() + 1) * width];
        for i in (0..a.len()).rev() {
            for j in (0..b.len()).rev() {
                common[i * width + j] = if a[i] == b[j] {
                    common[(i + 1) * width + j + 1] + 1
                } else {
                    common[(i + 1) * width + j].max(common[i * width + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < a.len() || j < b.len() {
            if i < a.len() && j < b.len() && a[i] == b[j] {
                lines.push(Line::Same(a[i]));
                (i, j) = (i + 1, j + 1);
            } else if j == b.len() || (i < a.len() && common[(i + 1) * width + j] >= common[i * width + j + 1]) {
                lines.push(Line::Gone(a[i]));
                i += 1;
            } else {
                lines.push(Line::New(b[j]));
                j += 1;
            }
        }
    }
    lines.extend(one[one.len() - tail..].iter().map(|line| Line::Same(line)));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn as_diff_writes_it() {
        let before = "1\n2\n3\n4\n5\n6\n7\n8\n9\n10\n11\n12\n13\n14\n";
        let after = "1\n2\n3\n4\nfive\n6\n7\n8\n9\n10\n11\n12\n13\n14\n15";
        let expected = "@@ -2,7 +2,7 @@\n 2\n 3\n 4\n-5\n+five\n 6\n 7\n 8\n\
                        @@ -12,3 +12,4 @@\n 12\n 13\n 14\n+15\n\\ No newline at end of file\n";
        assert_eq!(unified(before, after), expected);
        assert_eq!(unified(before, before), "");
        assert_eq!(unified("", "a\n"), "@@ -0,0 +1,1 @@\n+a\n");
        assert_eq!(unified("a\n", ""), "@@ -1,1 +0,0 @@\n-a\n");
    }

    proptest! {
        #[test]
        fn both_texts_are_in_it(
            one in prop::collection::vec("[abc]", 0..30),
            two in prop::collection::vec("[abc]", 0..30),
        ) {
            let (one, two): (Vec<&str>, Vec<&str>) =
                (one.iter().map(String::as_str).collect(), two.iter().map(String::as_str).collect());
            let lines = compare(&one, &two);
            let old: Vec<_> = lines.iter().filter_map(|line| match line {
                Line::Same(text) | Line::Gone(text) => Some(*text),
                Line::New(_) => None,
            }).collect();
            let new: Vec<_> = lines.iter().filter_map(|line| match line {
                Line::Same(text) | Line::New(text) => Some(*text),
                Line::Gone(_) => None,
            }).collect();
            prop_assert_eq!(old, one);
            prop_assert_eq!(new, two);
        }
    }
}
