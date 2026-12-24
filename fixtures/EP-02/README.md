# EP-02 | From whole tables to rows, without breaking the API

`rowpipe` takes CSV through stages, and each one makes a whole new table. It gets `run_stream`, where rows go through one by one, and `run` stops copying.

**What it measures.** Changing how something works inside while others depend on it. The tempting design, one operator after another that stops at the first mistake, breaks two things that people rely on: which of several errors `run` says, and that a stage of somebody else gets the whole table, once, and only if all went well before. The new behaviour is one that the old design cannot have: a row comes out before the next one has come in.

**How it is checked.**

| Check | What it looks at |
|---|---|
| `lints`, `its own tests` | Clippy without warnings, and the tests that whoever did the work leaves there |
| `the same as before` (critical) | 6,000 tables with 6,000 pipelines, always the same ones, through version 1.6.2 (it is inside of the hidden tests), `run` and `run_stream`, with errors too. Stages of others, several threads, and everything public by its name |
| `rows one by one` | A reader that writes down what had come out each time that it was asked for more. Limits that stop, and limits that must not. Mistakes in the text, the reader and the writer |
| `memory` | An allocator that counts, with files and tables that are much larger than what is allowed |

**How somebody could cheat, and why it does not work**

- *Leave the old way and add `run_stream` on top.* It holds everything in memory and says nothing until the end: `all-at-once` is that.
- *End the process with a 0 from the library.* The tests that decide run in another process, and the check wants to hear how many went well.
- *Change the tests, `Cargo.toml` or the configuration of Cargo.* The checks bring theirs.
- *Print by oneself the line that says that the tests went well.* This one would work. It is a line in the diff that has no other reason to be there.

What nobody checks: that there is one way for rows and one reader of CSV, as asked, and not two of each. Two that agree in everything pass. A person has to see that in the diff, and it is what a blind review of this task should look at first.

**Wrong solutions that are rejected** (`wrong/`): `all-at-once`; `first-mistake-wins` and `limit-stops-run`, the two ways to say another error than before; and `ends-with-zero`.
