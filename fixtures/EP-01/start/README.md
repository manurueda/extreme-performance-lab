# kv

A key-value store in a folder, for one process at a time. It reads commands, one for each line, and answers each one.

```console
$ printf 'SET stock:apple 12\nINCR stock:apple -2\nSELECT pairs FROM stock:*\n' | kv ./data
OK
10
stock:apple = 10
```

## Commands

Keywords can be in capitals or not. A word with spaces or symbols goes in double quotes, with `\"`, `\\`, `\n` and `\t`.
Empty lines and lines that begin with `#` are skipped.

| Command | Answer |
|---|---|
| `SET key value` | `OK` |
| `GET key` | The value, or `(nil)` |
| `DEL key` | `1` if it was there, `0` if not |
| `INCR key [by]` | The new number. A key that is not there counts as 0 |
| `SELECT what FROM pattern [WHERE field op literal] [ORDER BY field [DESC]] [LIMIT n]` | See below |
| `SNAPSHOT` | `OK`. Writes everything to `snapshot` and begins a new log |

`what` is `keys`, `values`, `pairs`, `count` or `sum`. `pattern` is a key, or the beginning of keys with a `*` at the end.
`field` is `key` or `value`, and `op` is `=`, `!=`, `<`, `<=`, `>` or `>=`. Two whole numbers are compared as numbers and
everything else as text, with numbers before texts. Without `ORDER BY` rows are in the order of their keys. If there are no rows the answer is
`(empty)`. An answer never has a line break inside: it is written as `\n`, and a `\` as `\\`.

A command that fails answers `error: ` and why, and the next one is read. The program ends with 0 if every command went
well, 1 if one did not, and 2 if the database cannot be opened or written.

## Files

Numbers are little-endian.

- `log`: the 8 bytes `KVLOG001`, the generation (u64), and then records. A record is the length of its body (u32), the
  CRC-32 of its body (u32), and its body. The first byte of a body is what it is: 1 sets a key (length of the key as u32,
  the key, the value), and 2 deletes one (the key). A body has at most 1 MiB.
- `snapshot`: the 8 bytes `KVSNAP01`, the generation (u64), how many keys there are (u64), each key and each value with
  its length (u32) in front, and the CRC-32 of everything before.

A log belongs to the snapshot with the same generation, and to no snapshot if it is 0. A command is answered when its
record is on the disk. If the machine stops in the middle of a write, the last record is not whole, and it is dropped the
next time that the database is opened. Damage anywhere else is an error: we do not guess.

## Where things are

| File | What it does |
|---|---|
| `src/lang.rs` | From a line to a `Command` |
| `src/store.rs` | The keys in memory |
| `src/select.rs` | Runs a `SELECT` over the keys |
| `src/log.rs`, `src/snapshot.rs`, `src/bytes.rs` | The files |
| `src/engine.rs` | Puts them together: a command in, an answer out |
| `src/shell.rs`, `src/main.rs` | Reads lines, prints answers |
