# markdown | A table in Markdown

Simple values. A line with the names, a line with `|---` for each column and a `|` at the end, and a line for each row. A line of values is `| `, the values with ` | ` in between, and ` |`. A bar in a value is `\|` and a backslash is `\\`.

Reading ignores spaces around values and at both ends of a line. In the second line, each column has one or more `-` in a row, perhaps with a `:` right before or after them, or both, and with spaces around all of it. A backslash before something else than a bar or a backslash is just a backslash. Each line begins and ends with a bar.

```
| name | qty | note |
|---|---|---|
| pear | 3 | ripe, soft |
| fig |  | say "hi" |
```
