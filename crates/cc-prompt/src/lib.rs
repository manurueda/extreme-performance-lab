//! Prepares experiments with prompts and instructions, and judges what comes out of them.
//!
//! It never calls a model. It writes variants, packets and sheets; `cc-bench` runs what has to run, and a person or
//! this program looks at the result. It only writes where somebody tells it to, and never over something.
//!
//! - [`units`]: a file of instructions in parts that can be taken out or moved.
//! - [`ablate`]: a variant for each part, and the experiment that compares them.
//! - [`prefix`]: up to where several requests begin the same, and what breaks that.
//! - [`lint`]: what is said twice, what contradicts itself and what points to nothing.
//! - [`split`]: which tasks are to develop with and which are kept apart.
//! - [`mod@collect`]: what two arms of an experiment made, brought together for a review.
//! - [`review`]: two results side by side, without saying whose they are.
//! - [`done`]: the reviews that were done, and what is still missing.
//! - [`recall`]: numbered facts in a prompt, to see which ones get lost.
//! - [`version`]: versions of prompts and configuration, and how to go back.

pub mod ablate;
pub mod collect;
pub mod diff;
pub mod done;
pub mod files;
pub mod lint;
pub mod prefix;
pub mod recall;
pub mod review;
pub mod split;
pub mod units;
pub mod version;

/// How [`tokens`] is worked out, for whoever reads the number.
pub const TOKENS_METHOD: &str = "from the characters: 3.5 for each token, and 1 if it is not ASCII";

/// About how many tokens a text has. Only the provider can count them; this can be off by a third.
pub fn tokens(text: &str) -> u64 {
    let other = text.chars().filter(|one| !one.is_ascii()).count();
    let ascii = text.bytes().filter(u8::is_ascii).count();
    (ascii as f64 / 3.5 + other as f64).ceil() as u64
}

#[cfg(test)]
mod tests {
    #[test]
    fn tokens_are_about_right() {
        assert_eq!(super::tokens(""), 0);
        assert_eq!(super::tokens(&"abcdefg".repeat(100)), 200);
        assert_eq!(super::tokens("日本語"), 3);
    }
}
