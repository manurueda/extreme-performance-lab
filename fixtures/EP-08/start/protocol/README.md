# stock-protocol

What the stock server and those who use it say to each other, over TCP, in lines of text. Each connection is a series of requests, and each one gets its answer before the next one is read.

| Request | What it does | Answer |
|---|---|---|
| `PUT sku n` | Adds `n` | `OK n`, what there is now |
| `TAKE sku n` | Takes `n` away | `OK n`, what is left |
| `GET sku` | | `OK n` |
| `LIST` | | `ITEM sku n` for each one, by name, and `END` |

A quantity is a whole number up to 4294967295. A name has no spaces.

What does not work gets `ERR code explanation`, and the connection goes on:

| Code | Why |
|---|---|
| `unknown` | There is no such request |
| `bad` | The request is not well written, or there would be too much |
| `missing` | Nobody has ever put any of it |
| `short` | There is not enough, and nothing has changed |

Three programs of other teams use this crate, and we cannot see their code. Two match over every `Request`, every `Answer` and every `Why`, and one takes a `Refusal` apart by its two fields.
