# sexpr | Lists in parentheses

A list `(table`, with a list `(columns` for the names and a list `(row` for each row, each in a line of its own, two spaces inside. All names and values are quoted text, with a space before each one. The last list has the `)` of the table right after its own.

Reading takes any number of spaces and newlines between any two pieces, before the first and after the last one, and there also comments, which go from a `;` that is not in a text to the end of the line. Between two pieces there can also be nothing, but for two words: `"a""b"` are two texts. It takes bare words instead of quoted text. `columns` comes first.

```
(table
  (columns "name" "qty" "note")
  (row "pear" "3" "ripe, soft")
  (row "fig" "" "say \"hi\""))
```
