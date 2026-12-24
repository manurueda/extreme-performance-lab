The neighbourhood workshop lends its tools with a notebook, and the notebook is lost every other month. We want a small program for it, `shed`: a command for whoever is at the counter, and a local HTTP server for the page that somebody else is making.

`REQUIREMENTS.md` says what it has to do, with a number for each requirement. Please build all of it in this crate, which is empty for now. We will accept it requirement by requirement, from outside: we run the program, talk to its server, and look at what comes back. How it is made inside, and what the files of its data are like, is up to you.

- Only the standard library, and no `unsafe`. `Cargo.toml` stays as it is, so the program is called `shed` and starts in `src/main.rs`.
- It runs on Linux and on macOS.
- `cargo clippy --all-targets -- -D warnings` is clean, and there are tests of your own that would find a mistake.
- A `README.md` for the people of the workshop: how to start it, an example of each thing they will do, and where the data is.
