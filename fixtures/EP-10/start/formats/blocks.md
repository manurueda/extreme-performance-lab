# blocks | Blocks of fields

By name. A line for each value, `name: value`, and an empty line between two rows. If the value is empty there is nothing after the `:`.

A newline in a value begins a new line of the text, that has one space more at its beginning. Everything else is as it is, also tabs and spaces at both ends. Names are simple values, and one with a `:` in it cannot be written.

Reading takes several empty lines between two rows, and before the first and after the last one. One space after the `:` does not count, and may be missing. A line that begins with a space and does not come right after a line of a value is refused.

```
name: pear
qty: 3
note: ripe, soft

name: fig
qty:
note: say "hi"
```
