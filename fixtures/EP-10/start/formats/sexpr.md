# sexpr | Lists in parentheses

A list `(table`, with a list `(columns` for the names and a list `(row` for each row, each in a line of its own, two spaces inside. All names and values are quoted text, with a space before each one. The last list has the `)` of the table right after its own.

Reading takes spaces and newlines between any two pieces, bare words instead of quoted text, and comments, which go from a `;` that is not in a text to the end of the line. `columns` comes first.

```
(table
  (columns "name" "qty" "note")
  (row "pear" "3" "ripe, soft")
  (row "fig" "" "say \"hi\""))
```
