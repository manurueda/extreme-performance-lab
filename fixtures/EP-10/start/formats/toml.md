# toml | TOML, an array of tables

By name. For each row a line `[[row]]`, and then a line for each column: the name, ` = `, and the value as quoted text. There is an empty line between two rows. A name is written as it is if it is a bare word without `+` or `.`, and as quoted text if not.

Reading takes any spaces around the `=` and at both ends of a line, empty lines, lines that begin with `#`, names in quotes that do not need them, and a value that is a bare word. Something before the first `[[row]]` is refused, and so is anything after the value.

```
[[row]]
name = "pear"
qty = "3"
note = "ripe, soft"

[[row]]
name = "fig"
qty = ""
note = "say \"hi\""
```
