`reshape` takes a table from one format to another. It has everything but the formats: of the 41 in `formats/`, only `pipe` is written. Please write the other 40.

- Each one has a page in `formats/` that says exactly what it writes, what it reads and what it refuses, and a module in `src/formats/` that now says "not written yet". What all of them have in common is in `formats/README.md`. The pages have the last word, also where you know the format in another way.
- They do not depend on each other. We count how many are done, so a format that is right is worth something even if another one is missing.
- What they share is `Format`, `Table` and `Problem`, and the command. All of that stays as it is, and so do the names of the formats. You can add modules for what several formats need.
- A test for each format, like the one of `pipe` in `tests/`.
- Only the standard library, no `unsafe`, `Cargo.toml` stays as it is, and `cargo clippy --all-targets -- -D warnings` is clean.

No text may make the program panic: what is not a table gets a reason and ends with 1.
