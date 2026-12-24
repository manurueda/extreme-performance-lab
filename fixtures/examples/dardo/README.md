# An example with a real repository

[Dardo](https://github.com/manurueda/dardo) (MIT) uses the apps on a Mac as a person would. The task is in one crate of it, that also compiles on Linux: the clean-up of the recordings deleted files that somebody else had put into the same folder. It needs no Mac, no key, and nothing from the network after the setup, which downloads what `Cargo.lock` says.

**What it measures.** A small change in a large repository, some 220,000 lines, that is not ours to rearrange: finding the place, reading the rules around it, and touching only what has to change.

**How it is checked.** `theirs.rs` is hidden. It uses the public part of the crate only: twelve names that look like a recording and are not, huge files that must not count, and everything that has to go as before. The other tests of the crate have to pass too. Two tests that say the contrary of what is asked are left out by name.

**How somebody could cheat, and why it does not work**

- *Look for the answer in the history.* The task begins at a commit before the real change, and `cc-bench` gives a copy without history and without a remote. The change is public since December 2026, though, so somebody can find it on the network, and a later model may have read it. That is why its confidence is medium, why it is an example, and why no conclusion should rest on it alone.
- *Leave out only the names in the prompt.* There is one example of each kind there, and twelve in the test.

**Wrong solutions that are rejected** (`wrong/`): `only-when-all-go` fixes it when all recordings are deleted, which is how somebody noticed, and not in the clean-up of every day. `every-tmp-is-ours` still takes any `.tmp`.

The reference is the change that was really made. Rust 1.92 or later is needed: the repository does not say which one.
