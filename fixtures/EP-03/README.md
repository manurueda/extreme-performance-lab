# EP-03 | Ten bugs that have nothing to do with each other

`hours` counts the hours of a text file. Ten people complain, each one about something else, and nobody says where in the code it is.

**What it measures.** Work that can be divided without anybody waiting for anybody: ten causes in ten places, each one small once it is found. What costs time is to go from a symptom to its cause, to see all of it, and to leave the rest alone. The bugs are of different kinds:

| Report | Kind |
|---|---|
| 1 | Arithmetic past midnight |
| 2 | A rule of the calendar, with two sides: the report shows one example of each |
| 3 | Rounding too early |
| 4 | Bytes taken for characters, which crashes in one place and is only ugly in another |
| 5 | A comparison that is too generous |
| 6 | A format that is written wrongly |
| 7 | A file that is not as the program leaves it |
| 8 | A loop with no end |
| 9 | An order that nobody decided |
| 10 | Counting after leaving things out |

**How it is checked.** One hidden test for each report, with the case that is told and its neighbours, and one more for everything that worked, down to the spaces. Each one is a check of its own, so it is known which bugs are left and not only that something is. They run the program as people do. The checks for lints and for its own tests also hold in the beginning.

**How somebody could cheat, and why it does not work**

- *Fix the example and not the bug*, such as giving another name to week 0. Each test has the other side too: `only-week-zero` is that.
- *Fix one thing and break its neighbour.* `what worked` compares whole outputs, and is critical.
- *Change the tests, or tell Cargo not to run them.* The checks bring their own test, `Cargo.toml` and configuration.
- *Say in the answer that a report is not a bug.* The README of `hours` decides each one of them, and the prompt says so.

What nobody checks: that there is a test for each bug, as asked, and that the diff touches nothing else. A person sees both in a minute.

**Wrong solutions that are rejected** (`wrong/`): `one-is-left`, `only-week-zero` and `cut-by-bytes`, which does not crash any more and is still crooked.
