# org | A table of Org mode

Simple values. A line with the names, a rule, and a line for each row. A line of values is `| `, the values with ` | ` in between, and ` |`. The rule is `|`, `---` for each column with `+` in between, and `|`.

A bar in a value is `\vert{}`. A value that already has `\vert{}` in it cannot be written. Other backslashes are as they are.

Reading ignores spaces around values and at both ends of a line, and lines that begin with `|-`, wherever they are, also when there is none.

```
| name | qty | note |
|---+---+---|
| pear | 3 | ripe, soft |
| fig |  | say "hi" |
```
