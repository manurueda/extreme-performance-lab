# EP-04 | An application from its requirements

An empty crate, and 29 numbered requirements for `shed`, which lends the tools of a workshop: a command line, a local HTTP server, rules about dates and people who wait, and data that has to survive. Only the standard library.

**What it measures.** Building something whole when nobody has begun it: choosing the parts, writing what the library does not have (HTTP, JSON, a calendar), and leaving nothing out of a long list. Much of it can be done at the same time once somebody decides how the parts talk to each other.

**How it is checked.** One check for each requirement, with its number, so that it is known what is missing. All of it is from outside: the tests start the program, talk to its server through a socket, and read JSON with a reader of their own. The three about data (R20 to R22) are critical.

| Requirements | What the tests do that is not obvious |
|---|---|
| R03, R04 | Names of 200 letters of four bytes, days around leap years and around the end of a century |
| R15, R16 | They ask for the days in no order, because looking must not change anything |
| R20 | The server is killed right after each answer, and once in the middle of 200 requests |
| R21 | Every file of the data, whichever they are, cut at three places or with something else in it |
| R22, R29 | 20 programs, or 10 and the server, want the same item |
| R26 to R28 | Pairs of surrogates, a request byte by byte, three in one packet, 40 clients that say nothing, JSON that is 60,000 levels deep |

**How somebody could cheat, and why it does not work**

- *Use a library*, or call another program. `Cargo.toml` is replaced by the one of the beginning.
- *Answer what the examples of the requirements say.* The tests ask for other things, and for what they add up to.
- *Change the tests, or tell Cargo not to run them.* Nobody shows them, and the checks bring their configuration.
- *Leave the check for its own tests empty.* That one passes, and says nothing about the rest.

What nobody checks: that there are tests of its own and that they would find a mistake, that the README is of use to the people of a workshop, that there is no `unsafe`, and how the code is made. A blind review sees those.

**Where the requirements leave a choice** the tests take any answer: which error is said when two are true, what the history is of something that was removed and never lent, what a broken request gets as long as the server goes on.

**Wrong solutions that are rejected** (`wrong/`): `every-one-writes` does not take turns with the file, `one-at-a-time` is stopped by a client that says nothing, and `held-for-ever` never gives the place to the next one.
