//! What changes from one text to another, as `git apply` and `patch` understand it.

use std::fmt::Write;

/// How many lines around a change are shown.
const AROUND: usize = 3;

/// If the part that differs is larger than this many lines by lines, it is replaced whole. The result is right all the
/// same, only longer.
const MOST_WORK: usize = 16_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    Same,
    Out,
    In,
}

/// The shortest way from some lines to others.
fn steps(old: &[&str], new: &[&str]) -> Vec<Step> {
    let start = old.iter().zip(new).take_while(|(one, other)| one == other).count();
    let (rest_old, rest_new) = (&old[start..], &new[start..]);
    let end = rest_old.iter().rev().zip(rest_new.iter().rev()).take_while(|(one, other)| one == other).count();
    let (rest_old, rest_new) = (&rest_old[..rest_old.len() - end], &rest_new[..rest_new.len() - end]);

    let mut steps = vec![Step::Same; start];
    let (rows, columns) = (rest_old.len(), rest_new.len());
    if rows.saturating_mul(columns) > MOST_WORK {
        steps.extend(std::iter::repeat_n(Step::Out, rows));
        steps.extend(std::iter::repeat_n(Step::In, columns));
    } else {
        // How many lines the rest of both has in common, from each place on.
        let wide = columns + 1;
        let mut common = vec![0_u32; (rows + 1) * wide];
        for row in (0..rows).rev() {
            for column in (0..columns).rev() {
                common[row * wide + column] = if rest_old[row] == rest_new[column] {
                    common[(row + 1) * wide + column + 1] + 1
                } else {
                    common[(row + 1) * wide + column].max(common[row * wide + column + 1])
                };
            }
        }
        let (mut row, mut column) = (0, 0);
        while row < rows || column < columns {
            if row < rows && column < columns && rest_old[row] == rest_new[column] {
                steps.push(Step::Same);
                (row, column) = (row + 1, column + 1);
            } else if column == columns
                || (row < rows && common[(row + 1) * wide + column] >= common[row * wide + column + 1])
            {
                steps.push(Step::Out);
                row += 1;
            } else {
                steps.push(Step::In);
                column += 1;
            }
        }
    }
    steps.extend(std::iter::repeat_n(Step::Same, end));
    steps
}

/// How many lines go away and how many come.
pub fn count(old: &str, new: &str) -> (usize, usize) {
    let (old, new): (Vec<_>, Vec<_>) = (old.split_inclusive('\n').collect(), new.split_inclusive('\n').collect());
    let steps = steps(&old, &new);
    let of = |which| steps.iter().filter(|step| **step == which).count();
    (of(Step::Out), of(Step::In))
}

/// The changes, without the names of the files. Nothing if there are none.
pub fn hunks(old: &str, new: &str) -> String {
    let (old, new): (Vec<_>, Vec<_>) = (old.split_inclusive('\n').collect(), new.split_inclusive('\n').collect());
    let steps = steps(&old, &new);
    let changed: Vec<usize> = (0..steps.len()).filter(|&at| steps[at] != Step::Same).collect();
    let mut text = String::new();
    let (mut at, mut at_old, mut at_new, mut next) = (0, 0, 0, 0);
    while next < changed.len() {
        let from = changed[next].saturating_sub(AROUND).max(at);
        // Changes that are close go together.
        while next + 1 < changed.len() && changed[next + 1] - changed[next] <= 2 * AROUND {
            next += 1;
        }
        let to = (changed[next] + 1 + AROUND).min(steps.len());
        next += 1;
        // Between two groups nothing changes.
        at_old += from - at;
        at_new += from - at;
        let here = &steps[from..to];
        let old_lines = here.iter().filter(|step| **step != Step::In).count();
        let new_lines = here.iter().filter(|step| **step != Step::Out).count();
        // A side without lines says the line before it.
        let first = |start: usize, lines: usize| if lines == 0 { start } else { start + 1 };
        let _ =
            writeln!(text, "@@ -{},{old_lines} +{},{new_lines} @@", first(at_old, old_lines), first(at_new, new_lines));
        for step in here {
            let (mark, line) = match step {
                Step::Same => (' ', old[at_old]),
                Step::Out => ('-', old[at_old]),
                Step::In => ('+', new[at_new]),
            };
            at_old += usize::from(*step != Step::In);
            at_new += usize::from(*step != Step::Out);
            text.push(mark);
            text.push_str(line);
            if !line.ends_with('\n') {
                text.push_str("\n\\ No newline at end of file\n");
            }
        }
        at = to;
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_with_what_is_around_it() {
        let old: String = (1..=20).map(|line| format!("{line}\n")).collect();
        let new = old.replace("\n5\n", "\nfive\n").replace("\n20\n", "\n20");
        assert_eq!(
            hunks(&old, &new),
            "@@ -2,7 +2,7 @@\n 2\n 3\n 4\n-5\n+five\n 6\n 7\n 8\n@@ -17,4 +17,4 @@\n 17\n 18\n 19\n-20\n+20\n\\ No newline at end of file\n"
        );
        assert_eq!(hunks(&old, &old), "");
        assert_eq!(hunks("", "a\n"), "@@ -0,0 +1,1 @@\n+a\n");
        assert_eq!(count("a\nb\nc\n", "a\nx\ny\nc\n"), (1, 2));
    }
}
