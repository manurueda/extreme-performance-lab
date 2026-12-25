# edn | A vector of maps in EDN

By name. A vector with a map for each row. In a map, names and values are quoted text, with a space between a name and its value, and `, ` between two columns. Each map but the first one is in a line of its own, one space inside.

Reading takes commas, spaces and newlines, any number of them, between any two pieces, before the first and after the last one, and there also comments, which go from a `;` that is not in a text to the end of the line. A name can also be `:` and a bare word, which is the word. A value can also be a bare word, which is taken as it is, but `nil` is empty.

```
[{"name" "pear", "qty" "3", "note" "ripe, soft"}
 {"name" "fig", "qty" "", "note" "say \"hi\""}]
```
