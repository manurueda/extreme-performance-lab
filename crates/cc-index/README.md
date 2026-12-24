# cc-index

Where a text or a name is, in exactly this revision of the code.

Reading a whole repository to find a word is quick once and slow the hundredth time, and an index that is an hour old is wrong. This one is made of pieces by the content of each file. A new commit or another worktree only adds what is different, and before every answer the files are looked at again, so what nobody has committed counts too. Every answer says which revision it is about.

```console
$ cc-index search 'scrub\(' --path '*.rs'
crates/lab-core/src/private.rs:165:8: pub fn scrub(text: &str) -> String {
commit 5447ad812ab0 with 2 files changed, files 9f0c1d6be2aa: 1 found
```

## Commands

| Command | What it does |
|---|---|
| `cc-index build` | Brings the index up to date, and says how much was new |
| `cc-index search 'fn \w+_ms' --language rust` | The lines where an expression matches. `-F` for the text itself, `-i`, `-w` |
| `cc-index symbols Parser --kind struct` | Where something is defined. `--prefix` or `--regex` if you do not know the whole name |
| `cc-index refs scrub --kind call` | Where a name is used. `--definitions` for both |
| `cc-index --rev v1.2 search TODO` | The same questions about a commit that is not on the disk |
| `cc-index verify` | Reads every file and compares. It ends with 1 if the index says anything else |
| `cc-index gc --days 14` | Throws away what is of folders that are gone, or that nobody has asked about |
| `cc-index compare questions.toml` | The same questions to other tools. See below |

All of them take `--json`, `--root FOLDER` and `--lab FOLDER`. Those that look for something take `--path GLOB` (also `'!GLOB'`), `--limit` and `--offset`. They end with 1 if there is nothing.

## How it works

- **Text.** For each content, the index has its groups of three bytes. From the syntax of your expression comes which groups a file must have, and only those files are read, with the real expression. So it can read a file for nothing, and it can never miss one.
- **Names.** tree-sitter reads Rust, Python, JavaScript, TypeScript and Go, and the queries for tags of each grammar say what is a definition or a call. Every other identifier is a use.
- **Files.** Those that Git has and those that it would take, without what it ignores. Without Git, everything in the folder but what says that it is a cache (`CACHEDIR.TAG`). A file is read again if its size, its times or its number on the disk are not the same, or if it changed in the last tenth of a second.
- **Many at once.** Files of the index never change: they are written apart and get their name at once. Whoever finds a damaged one, which their checks show, throws it away and makes it again.

It is in `data/index` of the lab. It has the names and the groups of three bytes of your code, so only you can read it.

## Comparing

```toml
[[question]]
name = "who calls scrub"
ask = "references"            # or "text", or "definition"
find = "scrub"
language = "rust"
ast_grep = "scrub($A)"        # optional: the pattern for ast-grep
at = "crates/lab-core/src/private.rs:165:8"  # optional: from where rust-analyzer asks
expect = ["src/log.rs:40", "src/main.rs:12"] # the right answer, if you know it
```

`cc-index compare questions.toml` asks by reading every file, with ripgrep, `git grep`, ast-grep, rust-analyzer and this index, both as a program and staying open. What is not installed is said and left out. Each line of the answer is a [`Measure`](../lab-core/src/measure.rs):

| Metric | What it is |
|---|---|
| `cold_ms` | The first question. For this index, with all the time to make it. For rust-analyzer, with the time to read the code |
| `warm_ms` | Each of the other times (`--repeats`) |
| `answer_bytes`, `answer_tokens` | How much there is to read. Tokens are estimated: one for every 3.5 bytes |
| `lines` | Different lines in the answer |
| `precision` | Of the lines of the answer, how many are right. Not there if the answer is empty |
| `recall` | Of the right lines, how many are in the answer. Not there if there are none |

rust-analyzer is started without build scripts and without macros, so that nothing of the code runs. What it says about another copy of the code, or about a line that does not have that name now, does not count and is noted.

On this repository, with 550 files of Rust, all of them find what there is, and ripgrep needs about 10 ms to read everything. An index has to look at the disk and at Git too, so with so little code it does not win any time. What it gives is less to read: where a function is defined is one line and not the twenty that have its name. It is with more code, or with more questions about names, that it is worth it, and this command says so for yours. [`real-tools.yml`](../../.github/workflows/real-tools.yml) asks all of them each week.

## What it cannot know

- **Meaning.** Two functions with the same name are the same for it, and a call through a macro that makes up the name is not there. For that there is rust-analyzer, which needs more time and memory.
- **What is not text.** Files with a zero in them or above 16 MiB are left out, and each answer says how many. Names are only looked for in files of up to 2 MiB.
- **Whether the memory of the disk was cold.** `cold_ms` is the first question, but the system can have the files in memory. To empty that one has to be root.
- **More than one line.** An expression matches inside of one line, as in grep.
