Dardo can keep recordings of what the user says, if they want. They are in a folder of the user, and `brain/data/src/recordings.rs` looks after them: it throws away the old ones, throws away the oldest when they are too many, and deletes all of them when the user asks.

Somebody put a song into that folder, and it went with the recordings. Every `.wav` and every `.tmp` in there is taken for one of ours. Please fix it: whatever is not a recording stays, whatever we do with the folder.

- A recording is called after the moment when it began, as `2026-12-23 00.41.07.123.wav`: always digits in those places, and nothing before or after.
- While it is written it has another name: that one, a `.`, some letters or digits, and `.tmp`. If a program ends in the middle such a file stays there, and we still have to clean it up.
- Files of somebody else do not count for how much there is, neither for the answer nor for the limit, however large they are.
- The list, `voice.jsonl`, goes as it does today, and so does the folder when there is nothing left in it.

What is public in `dardo-data` stays as it is. Change the tests that called a file `half.wav.x7.tmp`, which is not a name that we give. Only this crate matters here: `cargo test --locked -p dardo-data`.
