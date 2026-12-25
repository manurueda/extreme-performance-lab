---
name: guide
description: How code is written in this repository, on errors, tests, modules, concurrency, performance and releases. Use it before writing code.
---

Errors: every error says what was being done and with what. Wrap the ones that come from outside and never throw one away.

Tests: one behaviour for each test, with a name that says it. No sleeps: look until there is an answer or the time is over. Damaged input is input too.

Modules: one reason to change for each. What only one module uses is private. No module called `utils`.

Concurrency: say who owns what. No lock is held while waiting for something. A child process ends with its parent.

Performance: measure before and after, with the same input. Say how many times.

Releases: a change that somebody can notice has a line in `CHANGELOG.md`. If that file is not there, make it.
