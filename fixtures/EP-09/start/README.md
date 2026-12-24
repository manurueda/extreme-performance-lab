# The print shop

People order invitations. Each order is set, printed and posted.

- `press/` works the press. It comes from its maker, and nobody changes it. [How it behaves](press/README.md), and how it fails, is written there.
- `runner/` takes the orders of a shop through the press, one after the other: `runner/target/release/runner shop`. It finds the press in `press/target/release/press`, or where the variable `PRESS` says.
- `shop/` has [the orders](shop/orders/README.md), and what has been done with them.

Both are compiled with `cargo build --release --manifest-path press/Cargo.toml`, and the same for `runner`.
