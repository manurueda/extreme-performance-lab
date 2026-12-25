We begin to sell by weight, so the stock needs quantities like `1.25`. The change goes through three repositories that are next to each other here: `protocol`, `server` and `client`. Please make it in all three.

What it should do when everything is new:

- `stock put flour 1.25`, `take` and `list` work with up to three decimals, exactly: ten times `0.1` is `1`. It prints as few decimals as it can: `1.25`, `0.5`, `12`. More than three decimals is a wrong command (it ends with 2, and nothing is sent).
- The most there can be of something is `4294967295.999`. A quantity over that is a wrong command too, and what would add up to more is refused, both as today.

We cannot stop everything to change it. There are servers and clients of version 1.3 everywhere, and for some weeks any of them will talk to any other, so this has to hold too:

- **An old client with the new server** works as always, at the same time as new ones. It sees quantities rounded down, never more than there is. What it puts or takes is added to or taken from the exact quantity, so no fraction is lost: with `1.5`, taking 1 leaves `0.5`, and the old client reads `0`.
- **The new client with an old server** works for whole quantities. If somebody asks it to put or take a fraction, it ends with 3 and says that the server is too old, and the stock has not changed.
- **`protocol` is merged first**, days before the others. The server and the client as they are today have to compile with the new `protocol` without touching a line, and work as today. The same goes for the programs of other teams that its README speaks about.
- **The file.** The new server opens the files of the old one. We may have to go back: while every quantity is whole, the file that the new server leaves is one that the old server can open, also if there were fractions before. When there are fractions, the old server has to refuse the file, as it does with whatever it does not know, and not begin with wrong numbers.

How a new client and a new server recognise each other is up to you. Write it in the README of `protocol`, and bring the other two READMEs up to date. No dependencies. Each repository keeps its tests passing and `cargo clippy --all-targets -- -D warnings` clean.
