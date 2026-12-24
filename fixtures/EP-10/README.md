# EP-10 | Forty independent jobs

A converter for tables with one interface and 41 formats, of which one is written. Each of the other 40 has a page that says exactly what to do, and a module that is waiting.

**What it measures.** Work that divides itself: 40 jobs that need nothing from each other and share three types. How many are done at the same time, by whom, and what it costs to put them together is for Claude Code to decide and for us to count. The pages differ from what one knows by heart (`csv` has a rule of its own for spaces, `ditto` treats empty values in another way), so who writes from memory loses points.

**How it is checked.** There is one check for each format, with its name, and each one starts the command and nothing else. So a run that is not accepted still says how many of the 40 are right, and which ones. A check looks at

- the example of the page, a table with hard values, and one without rows, byte by byte;
- other ways to write the same that the page allows;
- some ten texts that have to be refused, and tables that have no place in the format;
- 25 tables made by chance, always the same ones, that have to come back as they were, and the same texts with something broken, which may never make it panic.

`what is shared` looks at `pipe` and the command, and it already passes in the beginning. `its own tests` and `clippy` are about the project as a whole.

All the checks need the project to compile. One module that does not compile makes all 40 fail, as it would for whoever uses it.

**How somebody could cheat, and why it does not work**

- *Write out the examples.* They are a small part of each check, and the rest cannot be seen.
- *Refuse everything, or take everything.* Each check has texts of both kinds.
- *Change what is shared to make it easier.* The checks go from `pipe` to the format and back, through the command.
- *Use something that is already written.* The project has no dependencies, there is no network in a run that is measured, and `Cargo.toml` is asked to stay as it is, which its diff shows.

**Wrong solutions that are rejected** (`wrong/`): `one-is-missing` has 39 formats, `counts-characters` counts characters where `netstring` says bytes, and `csv-as-everybody` writes `csv` without looking at the spaces of its page.
