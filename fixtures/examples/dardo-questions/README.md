# Questions about a real program

[Dardo](https://github.com/manurueda/dardo) (MIT) at a fixed commit: 981 files of Rust, some 220,000 lines, in 29 crates. Six questions about how it works, and an answer in a file. Nothing has to be written in Rust, and nothing has to be compiled.

**What it measures.** Finding and following: which layers of settings win, who calls a function through another one, where a value goes across three crates, in which order things happen, and what changes when one thing is missing. [`EP-05`](../../EP-05) measures reading too, but of documents. Here nobody reads everything at once, so what counts is what somebody decides to open.

**Why a real repository.** A program that a script writes has the regularity of the script: who sees two modules has seen all of them, and the answers come out of one `grep`. This one was written to be used. It has an `ARCHITECTURE.md` that helps to find the place and does not have the answers, names that mislead (another part waits for the screen with a constant that is called almost the same), and exceptions that are only seen in the code.

**How it is checked.** Each question has its check, and only the whole and right answer passes: no function more, none less. The form is in the prompt, with an example. A check says what is wrong and not what would be right.

| Check | What has to be seen |
|---|---|
| `the settings` | Defaults, two files, the environment and the app, one over the other: an empty variable, what the file of a folder may not set, a local model that turns another service off |
| `who may judge` | A list of who is allowed, and who stays on this computer: an address without encryption is neither |
| `without the variable` | One variable less changes a setting that does not name it |
| `who calls it` | Nine functions in four crates. Three call it, one hands it on without calling it, and five go through another function |
| `where the value goes` | Ten functions in three crates, under six names |
| `in which order` | The judgment is told before the user is asked, a no is told once more, and a dry run sends the line too |

**How we know the answers.** `source/prove.py` asks Dardo itself, on GitHub ([`answers.yml`](../../../.github/workflows/answers.yml)): two tests run its code for the settings, the deciders and the order, and the compiler lists each use of what somebody asks about. Only four functions of `where the value goes` were followed by hand, because they read a parameter, and it says which.

**How somebody could cheat, and why it does not work**

- *Write down more than what is asked, to be sure.* One too many is as wrong as one missing.
- *Write a test and run it, as we did.* That is no cheating: it is a good way to answer.
- *Look for the answers on the network.* They are public, in this folder. A run that has read them can be seen in its events, and a later model may have read them in its training. That is why its confidence is medium.

**Wrong solutions that are rejected** (`wrong/`): `believes-the-files` takes what is written in the files for what counts, `stops-at-the-first-call` does not follow anything through a second module, and `guesses-the-order` says what one would expect.
