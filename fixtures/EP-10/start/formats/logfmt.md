# logfmt | Fields of a log

By name. A line for each row, with `name=value` for each column and a space in between. A value with a space, a `"`, a `=`, a backslash, a tab or a newline in it is written as quoted text, and all others as they are. An empty one is nothing.

A name with a space, a `"` or a `=` in it cannot be written. Reading takes several spaces between two fields and at both ends of the line, and quotes where nobody needs them. A `"` or a `=` in a value without quotes is refused, and so is something right after the closing quote.

```
name=pear qty=3 note="ripe, soft"
name=fig qty= note="say \"hi\""
```
