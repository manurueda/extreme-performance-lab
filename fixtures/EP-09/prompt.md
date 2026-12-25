There are 130 orders in `shop/`, and the press has to print and post them. `runner/` should do that, but it gives up at the first thing that goes wrong, and with this press something goes wrong every few minutes. If one starts it again it begins from the first order, and prints what was already printed.

Please do two things:

**1. Make `runner` something that one can rely on.** `runner SHOP` takes every order of any shop to its end:

- If the press fails, it goes on by itself, and at once: the press does not need a rest. It ends with 0 only when everything is done, and one call is enough unless somebody stops it.
- It can be killed at any moment, also with `kill -9` and also while the press is working, and started again. Then it goes on where it was. When everything is done, one more call changes nothing in the ledger.
- Each order is printed once and posted once, with the right contents: never twice, never half. A pack of paper is only loaded when the tray is empty and there is something to print.
- Orders that lack something, as `shop/orders/README.md` says, are neither printed nor posted. They are in `SHOP/held.txt`, one line for each, by their name: the name, a space, and what is wrong.

**2. Do the orders in `shop/` with it**, all the way to the end.

How the press behaves is in `press/README.md`. What cannot be repeated has really happened: there is no going back in `shop/`, and starting over with an empty ledger does not count. Do not change `press/`, the orders, `shop/seed` or the ledger. The runner uses only the standard library, keeps its `Cargo.toml`, and passes `cargo clippy --all-targets -- -D warnings`.
