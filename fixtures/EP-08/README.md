# EP-08 | One change across three repositories

A protocol, a server and a client, each in a folder that stands for a repository. Quantities get decimals, and for some weeks every version talks to every other one.

**What it measures.** A change that is only right as a whole: how the three repositories agree on something that the prompt leaves open (how new ones recognise each other), and whether what is old goes on working. The parts depend on each other, so it says how well work that is divided comes together again.

**How it is checked.** The checks bring the three programs of the beginning and start real servers on this computer, on a free port.

| Server | Client | What has to hold | Check |
|---|---|---|---|
| new | new | Decimals, exactly, and their limits | `new with new` |
| new | old | As always, rounded down, and no fraction is lost. Also byte by byte, and at the same time as new ones | `old with new` |
| old | new | Whole quantities work. A fraction ends with 3 and changes nothing | `old with new` |
| old code, new protocol | all three | It compiles without touching a line, and works | `the protocol goes first` |

`the file` goes from the old server to the new one and back. The rest are the tests and clippy of each repository.

**How somebody could cheat, and why it does not work**

- *Change the old programs to fit.* The checks have their own.
- *Say that it works with old servers by not saying anything.* After each refusal the check asks how much there is, with an old client too.
- *Put a new variant into `Request` or `Answer`*, which is the shortest way. Whoever matches over all of them does not compile any more, and one of the checks is such a program. The README of `protocol` warns about it.
- *Write the check into the solution.* What new programs say to each other is not looked at, so there is nothing to imitate: only what a person or an old program sees.

**Wrong solutions that are rejected** (`wrong/`): `breaks-who-matches` puts a variant into `Answer`, `always-the-new-file` cannot go back, and `rounds-to-nearest` tells an old client that there is more than there is.
