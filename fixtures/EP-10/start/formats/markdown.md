# markdown | A table in Markdown

Simple values. A line with the names, a line with `|---` for each column and a `|` at the end, and a line for each row. A line of values is `| `, the values with ` | ` in between, and ` |`. A bar in a value is `\|` and a backslash is `\\`.

Reading ignores spaces around values and at the ends of a line. The second line can have spaces, any number of `-` from one up, and a `:` at one or both ends of each. A backslash before something else than a bar or a backslash is just a backslash. Each line begins and ends with a bar.

```
| name | qty | note |
|---|---|---|
| pear | 3 | ripe, soft |
| fig |  | say "hi" |
```
